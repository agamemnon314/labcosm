use super::super::World;
use crate::catalog::StorageCondition;
use crate::ids::{SampleId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::material::{SampleLocation, SampleState};
use crate::task::TaskStatus;
use std::collections::{HashMap, HashSet};

struct MaterialCounters {
    slot_occupants: HashMap<StorageSlotId, SampleId>,
    carried_by_worker: HashMap<WorkerId, Vec<SampleId>>,
    output_at_station: HashMap<StationId, Vec<SampleId>>,
}

impl World {
    pub(super) fn validate_material_invariants(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_slots: &HashSet<StorageSlotId>,
        _seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        let mut seen_samples = HashSet::new();
        let mut counters = MaterialCounters {
            slot_occupants: HashMap::new(),
            carried_by_worker: HashMap::new(),
            output_at_station: HashMap::new(),
        };

        for smp in &self.samples {
            if !seen_samples.insert(smp.id) {
                return Err(format!("duplicate sample id {}", smp.id));
            }
            if !seen_slots.contains(&smp.home_slot) {
                return Err(format!(
                    "sample {} references unknown home slot {}",
                    smp.id, smp.home_slot
                ));
            }
            self.validate_sample_owner(smp)?;
            self.validate_sample_thermal(smp)?;
            self.validate_sample_location(smp, seen_stations, seen_slots, &mut counters)?;
        }
        self.validate_station_internal_samples()?;
        self.validate_reagent_conservation()
    }

    fn validate_sample_owner(&self, smp: &SampleState) -> Result<(), String> {
        if let Some(tid) = smp.owner_task {
            let Some(node) = self.tasks.find_node(tid) else {
                return Err(format!(
                    "sample {} owner_task {} does not exist",
                    smp.id, tid
                ));
            };
            if node.is_terminal() {
                return Err(format!(
                    "sample {} owner_task {} is already terminal",
                    smp.id, tid
                ));
            }
            let held_by_job = self
                .workers
                .iter()
                .filter_map(|w| w.cur_job.as_ref())
                .any(|j| j.lease.samples.contains(&smp.id) && j.lease.tasks.contains(&tid));
            let held_by_auto = self
                .stations
                .iter()
                .filter_map(|s| s.autonomous_process.as_ref())
                .any(|p| p.task_id == tid && p.sample_id == Some(smp.id));
            let held_by_batch = self
                .stations
                .iter()
                .filter_map(|s| s.active_batch.as_ref())
                .any(|b| {
                    b.members
                        .iter()
                        .any(|m| !m.released && m.task_id == tid && m.sample_id == Some(smp.id))
                });
            let held_at_output = matches!(smp.location, SampleLocation::StationOutput { .. })
                && matches!(
                    node.atomic_status(),
                    Some(TaskStatus::AwaitingUnload { .. } | TaskStatus::Cancelling { .. })
                );
            if !held_by_job && !held_by_auto && !held_by_batch && !held_at_output {
                return Err(format!(
                    "sample {} owner_task {tid} has no live lease/process/output holder",
                    smp.id
                ));
            }
        }
        Ok(())
    }

    fn validate_sample_thermal(&self, smp: &SampleState) -> Result<(), String> {
        match smp.max_ambient_exposure_ticks {
            None => {
                if smp.ambient_exposure_ticks != 0 || smp.thermally_compromised {
                    return Err(format!(
                        "sample {} without max_ambient_exposure_ticks has exposure={} compromised={}",
                        smp.id, smp.ambient_exposure_ticks, smp.thermally_compromised
                    ));
                }
            }
            Some(limit) => {
                if limit == 0 || smp.storage_condition == StorageCondition::Ambient {
                    return Err(format!(
                        "sample {} invalid thermal limit {limit} on {:?}",
                        smp.id, smp.storage_condition
                    ));
                }
                if smp.thermally_compromised != (smp.ambient_exposure_ticks >= limit) {
                    return Err(format!(
                        "sample {} thermally_compromised={} inconsistent with {}/{limit}",
                        smp.id, smp.thermally_compromised, smp.ambient_exposure_ticks
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_sample_location(
        &self,
        smp: &SampleState,
        _seen_stations: &HashSet<StationId>,
        seen_slots: &HashSet<StorageSlotId>,
        counters: &mut MaterialCounters,
    ) -> Result<(), String> {
        match smp.location {
            SampleLocation::StorageSlot { slot_id } => {
                if !seen_slots.contains(&slot_id) {
                    return Err(format!("sample {} in unknown slot {}", smp.id, slot_id));
                }
                if let Some(prev) = counters.slot_occupants.insert(slot_id, smp.id) {
                    return Err(format!(
                        "storage slot {} doubly occupied by {} and {}",
                        slot_id, prev, smp.id
                    ));
                }
            }
            SampleLocation::CarriedBy { worker_id } => {
                let Some(wi) = self.worker_idx(worker_id) else {
                    return Err(format!(
                        "sample {} carried by unknown worker {}",
                        smp.id, worker_id
                    ));
                };
                let cap = self.workers[wi].tray_capacity.max(1) as usize;
                let entry = counters.carried_by_worker.entry(worker_id).or_default();
                entry.push(smp.id);
                if entry.len() > cap {
                    return Err(format!(
                        "worker {worker_id} carries {} samples exceeding tray_capacity {cap}",
                        entry.len()
                    ));
                }
            }
            SampleLocation::InsideStation { station_id } => {
                let Some(si) = self.station_idx(station_id) else {
                    return Err(format!(
                        "sample {} inside unknown station {}",
                        smp.id, station_id
                    ));
                };
                let st = &self.stations[si];
                let in_auto =
                    st.autonomous_process.as_ref().and_then(|p| p.sample_id) == Some(smp.id);
                let in_batch = st.active_batch.as_ref().is_some_and(|b| {
                    b.members
                        .iter()
                        .any(|m| !m.released && m.sample_id == Some(smp.id))
                });
                let in_staging = self
                    .reservations
                    .reserved_by(station_id)
                    .and_then(|r| self.worker_idx(r.claimant))
                    .and_then(|wi| self.workers[wi].cur_job.as_ref())
                    .is_some_and(|j| smp.owner_task.is_some_and(|t| j.lease.tasks.contains(&t)));
                if !in_auto && !in_batch && !in_staging {
                    return Err(format!(
                        "sample {} InsideStation({}) without matching process",
                        smp.id, station_id
                    ));
                }
            }
            SampleLocation::StationOutput { station_id } => {
                let Some(si) = self.station_idx(station_id) else {
                    return Err(format!(
                        "sample {} in unknown station output {}",
                        smp.id, station_id
                    ));
                };
                let cap = self.stations[si].batch_spec.capacity_units.max(1) as usize;
                let entry = counters.output_at_station.entry(station_id).or_default();
                entry.push(smp.id);
                if entry.len() > cap {
                    return Err(format!(
                        "station {station_id} output holds {} samples exceeding capacity {cap}",
                        entry.len()
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_station_internal_samples(&self) -> Result<(), String> {
        for st in &self.stations {
            if let Some(proc) = &st.autonomous_process
                && let Some(sid) = proc.sample_id
            {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!(
                        "station {} autonomous process references unknown sample {}",
                        st.id, sid
                    ));
                };
                if self.samples[si].location
                    != (SampleLocation::InsideStation { station_id: st.id })
                {
                    return Err(format!(
                        "station {} internal sample {} disagrees with sample location {:?}",
                        st.id, sid, self.samples[si].location
                    ));
                }
            }
            if let Some(batch) = &st.active_batch {
                for m in &batch.members {
                    if !m.released
                        && let Some(sid) = m.sample_id
                    {
                        let Some(si) = self.sample_idx(sid) else {
                            return Err(format!(
                                "station {} batch references unknown sample {}",
                                st.id, sid
                            ));
                        };
                        if self.samples[si].location
                            != (SampleLocation::InsideStation { station_id: st.id })
                        {
                            return Err(format!(
                                "station {} batch internal sample {} disagrees with {:?}",
                                st.id, sid, self.samples[si].location
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_reagent_conservation(&self) -> Result<(), String> {
        for w in &self.workers {
            for (&rid, &amt) in &w.carried_reagents {
                if amt > 0 && !self.reagents.contains_key(&rid) {
                    return Err(format!("worker {} carries unknown reagent {rid}", w.id));
                }
            }
            if let Some(job) = &w.cur_job {
                for item in &job.lease.reserved_reagents {
                    if item.amount == 0 {
                        return Err(format!(
                            "worker {} job {} lease contains zero reagent reservation {}",
                            w.id, job.id, item.reagent_id
                        ));
                    }
                    if !self.reagents.contains_key(&item.reagent_id) {
                        return Err(format!(
                            "worker {} job {} lease reserves unknown reagent {}",
                            w.id, job.id, item.reagent_id
                        ));
                    }
                }
            }
        }
        for (&reagent_id, reag) in &self.reagents {
            reag.check_conservation()?;
            let total_worker_reagent = self
                .workers
                .iter()
                .try_fold(0u32, |acc, w| {
                    acc.checked_add(w.carried_reagent_amount(reagent_id))
                })
                .ok_or_else(|| "worker carried reagent sum overflow".to_owned())?;
            if total_worker_reagent != reag.carried_unconsumed {
                return Err(format!(
                    "worker carried reagent {reagent_id} sum {} != ledger carried_unconsumed {}",
                    total_worker_reagent, reag.carried_unconsumed
                ));
            }
            let total_leased_reserved = self
                .workers
                .iter()
                .filter_map(|w| w.cur_job.as_ref())
                .flat_map(|j| j.lease.reserved_reagents.iter())
                .filter(|item| item.reagent_id == reagent_id)
                .try_fold(0u32, |acc, item| acc.checked_add(item.amount))
                .ok_or_else(|| "leased reagent reservation sum overflow".to_owned())?;
            if total_leased_reserved != reag.reserved_in_stock {
                return Err(format!(
                    "leased reserved reagent {reagent_id} sum {total_leased_reserved} != ledger reserved_in_stock {}",
                    reag.reserved_in_stock
                ));
            }
        }
        Ok(())
    }
}
