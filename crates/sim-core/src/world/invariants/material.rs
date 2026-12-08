use super::super::World;
use crate::ids::{SampleId, StationId, StorageSlotId, TaskId};
use crate::material::SampleLocation;
use crate::task::TaskStatus;
use std::collections::{HashMap, HashSet};

impl World {
    pub(super) fn validate_material_invariants(
        &self,
        _seen_stations: &HashSet<StationId>,
        seen_slots: &HashSet<StorageSlotId>,
        _seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        let mut seen_samples = HashSet::new();
        let mut slot_occupants: HashMap<StorageSlotId, SampleId> = HashMap::new();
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
            if let Some(tid) = smp.owner_task {
                let Some(t) = self.tasks.iter().find(|t| t.id == tid) else {
                    return Err(format!(
                        "sample {} owner_task {} does not exist",
                        smp.id, tid
                    ));
                };
                if matches!(
                    t.status,
                    TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                ) {
                    return Err(format!(
                        "sample {} owner_task {} is already terminal",
                        smp.id, tid
                    ));
                }
            }
            match smp.location {
                SampleLocation::StorageSlot { slot_id } => {
                    if !seen_slots.contains(&slot_id) {
                        return Err(format!("sample {} in unknown slot {}", smp.id, slot_id));
                    }
                    if let Some(prev) = slot_occupants.insert(slot_id, smp.id) {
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
                    if self.workers[wi].carried_sample != Some(smp.id) {
                        return Err(format!(
                            "sample {} carry mismatch with worker {}",
                            smp.id, worker_id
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
                    let Some(si) = self.station_idx(station_id) else {
                        return Err(format!(
                            "sample {} in unknown station output {}",
                            smp.id, station_id
                        ));
                    };
                    if self.stations[si].output_sample != Some(smp.id) {
                        return Err(format!(
                            "sample {} output mismatch with station {}",
                            smp.id, station_id
                        ));
                    }
                }
            }
        }
        for w in &self.workers {
            if let Some(sid) = w.carried_sample {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!("worker {} carries unknown sample {}", w.id, sid));
                };
                if self.samples[si].location != (SampleLocation::CarriedBy { worker_id: w.id }) {
                    return Err(format!(
                        "worker {} carried_sample {} disagrees with sample location {:?}",
                        w.id, sid, self.samples[si].location
                    ));
                }
            }
        }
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
            if let Some(sid) = st.output_sample {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!(
                        "station {} output references unknown sample {}",
                        st.id, sid
                    ));
                };
                if self.samples[si].location
                    != (SampleLocation::StationOutput { station_id: st.id })
                {
                    return Err(format!(
                        "station {} output_sample {} disagrees with sample location {:?}",
                        st.id, sid, self.samples[si].location
                    ));
                }
            }
        }
        if let Some(reag) = &self.reagent {
            reag.check_conservation()?;
            let total_worker_reagent = self
                .workers
                .iter()
                .try_fold(0u32, |acc, w| acc.checked_add(w.carried_reagent))
                .ok_or_else(|| "worker carried reagent sum overflow".to_owned())?;
            if total_worker_reagent != reag.carried_unconsumed {
                return Err(format!(
                    "worker carried reagent sum {} != ledger carried_unconsumed {}",
                    total_worker_reagent, reag.carried_unconsumed
                ));
            }
        }
        Ok(())
    }
}
