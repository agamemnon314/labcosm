use super::super::World;
use crate::ids::{SampleId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::material::{SampleLocation, SampleState};
use std::collections::{HashMap, HashSet};

struct MaterialCounters {
    slot_occupants: HashMap<StorageSlotId, SampleId>,
    carried_by_worker: HashMap<WorkerId, SampleId>,
    output_at_station: HashMap<StationId, SampleId>,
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
        }
        Ok(())
    }

    fn validate_sample_location(
        &self,
        smp: &SampleState,
        seen_stations: &HashSet<StationId>,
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
                if self.worker_idx(worker_id).is_none() {
                    return Err(format!(
                        "sample {} carried by unknown worker {}",
                        smp.id, worker_id
                    ));
                }
                if let Some(prev) = counters.carried_by_worker.insert(worker_id, smp.id) {
                    return Err(format!(
                        "worker {worker_id} carries multiple samples: {prev} and {}",
                        smp.id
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
                if self.stations[si]
                    .autonomous_process
                    .as_ref()
                    .and_then(|p| p.sample_id)
                    != Some(smp.id)
                {
                    return Err(format!(
                        "sample {} InsideStation({}) without matching autonomous process",
                        smp.id, station_id
                    ));
                }
            }
            SampleLocation::StationOutput { station_id } => {
                if !seen_stations.contains(&station_id) {
                    return Err(format!(
                        "sample {} in unknown station output {}",
                        smp.id, station_id
                    ));
                }
                if let Some(prev) = counters.output_at_station.insert(station_id, smp.id) {
                    return Err(format!(
                        "station {station_id} output holds multiple samples: {prev} and {}",
                        smp.id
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
        }
        Ok(())
    }
}
