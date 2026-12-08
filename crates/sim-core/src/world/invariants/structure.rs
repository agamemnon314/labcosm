use super::super::World;
use super::ValidatedEntityIds;
use crate::GridPos;
use crate::ids::{StationId, StorageSlotId, TaskId, WorkerId};
use crate::material::Inventory;
use crate::task::TaskStatus;
use crate::time::MAX_SAFE_SIM_TICK;
use std::collections::HashSet;

impl World {
    pub(super) fn validate_structure_invariants(&self) -> Result<ValidatedEntityIds, String> {
        if self.room.width < 3 || self.room.height < 3 {
            return Err("room dimensions must be at least 3x3".to_owned());
        }
        if self.clock.ticks_game.0 > MAX_SAFE_SIM_TICK {
            return Err("simulation tick exceeds MAX_SAFE_SIM_TICK".to_owned());
        }
        if self.workers.is_empty() {
            return Err("world must contain at least one worker".to_owned());
        }
        if self.stations.is_empty() {
            return Err("world must contain at least one station".to_owned());
        }
        let (stations, footprints) = self.validate_stations_structure()?;
        let workers = self.validate_workers_structure(&footprints)?;
        let slots = self.validate_slots_structure()?;
        let tasks = self.validate_tasks_structure(&stations)?;
        self.validate_history_job_ids()?;
        Ok(ValidatedEntityIds {
            stations,
            workers,
            slots,
            tasks,
        })
    }

    fn validate_stations_structure(
        &self,
    ) -> Result<(HashSet<StationId>, HashSet<GridPos>), String> {
        let mut seen_stations = HashSet::new();
        let mut footprints = HashSet::new();
        for st in &self.stations {
            if !seen_stations.insert(st.id) {
                return Err(format!("duplicate station id {}", st.id));
            }
            if !self.room.contains(st.footprint_pos) || !self.room.contains(st.interaction_pos) {
                return Err(format!("station {} coordinates out of room bounds", st.id));
            }
            if st.footprint_pos == st.interaction_pos {
                return Err(format!(
                    "station {} footprint and interaction spot overlap",
                    st.id
                ));
            }
            if let Some(proc) = &st.autonomous_process
                && proc.setup_job_id.0 >= self.ids.next_job_id
            {
                return Err(format!(
                    "autonomous setup job {} exceeds next_job_id {}",
                    proc.setup_job_id, self.ids.next_job_id
                ));
            }
            footprints.insert(st.footprint_pos);
        }
        Ok((seen_stations, footprints))
    }

    fn validate_workers_structure(
        &self,
        footprints: &HashSet<GridPos>,
    ) -> Result<HashSet<WorkerId>, String> {
        let mut seen_workers = HashSet::new();
        for w in &self.workers {
            if !seen_workers.insert(w.id) {
                return Err(format!("duplicate worker id {}", w.id));
            }
            if !self.room.contains(w.pos) {
                return Err(format!("worker {} out of room bounds", w.id));
            }
            if footprints.contains(&w.pos) || self.obstacles.contains(&w.pos) {
                return Err(format!("worker {} stands on impassable cell", w.id));
            }
            if w.cur_job.is_some() != w.cur_driver.is_some() {
                return Err(format!("worker {} job/driver state mismatch", w.id));
            }
        }
        Ok(seen_workers)
    }

    fn validate_slots_structure(&self) -> Result<HashSet<StorageSlotId>, String> {
        let mut seen_slots = HashSet::new();
        for slot in &self.storage_slots {
            if !seen_slots.insert(slot.id) {
                return Err(format!("duplicate storage slot id {}", slot.id));
            }
            if !self.room.contains(slot.pos) || !self.room.contains(slot.interaction_pos) {
                return Err(format!("storage slot {} out of room bounds", slot.id));
            }
        }
        Ok(seen_slots)
    }

    fn validate_tasks_structure(
        &self,
        seen_stations: &HashSet<StationId>,
    ) -> Result<HashSet<TaskId>, String> {
        let mut seen_tasks = HashSet::new();
        for t in self.tasks.iter() {
            if !seen_tasks.insert(t.id) {
                return Err(format!("duplicate task id {}", t.id));
            }
            if t.id.0 >= self.ids.next_task_id {
                return Err(format!(
                    "task {} exceeds next_task_id {}",
                    t.id, self.ids.next_task_id
                ));
            }
            if !seen_stations.contains(&t.station_id) {
                return Err(format!(
                    "task {} references unknown station {}",
                    t.id, t.station_id
                ));
            }
            self.validate_task_status_links(t)?;
        }
        Ok(seen_tasks)
    }

    fn validate_task_status_links(&self, t: &crate::task::TaskRecord) -> Result<(), String> {
        match &t.status {
            TaskStatus::InProgress {
                worker_id, job_id, ..
            } => {
                let Some(wi) = self.worker_idx(*worker_id) else {
                    return Err(format!(
                        "task {} in progress by unknown worker {}",
                        t.id, worker_id
                    ));
                };
                if self.workers[wi].cur_job.as_ref().map(|j| j.id) != Some(*job_id) {
                    return Err(format!(
                        "task {} in progress job {} not active on worker {}",
                        t.id, job_id, worker_id
                    ));
                }
            }
            TaskStatus::AutonomousRunning { .. } => {
                let Some(si) = self.station_idx(t.station_id) else {
                    return Err(format!("task {} unknown station {}", t.id, t.station_id));
                };
                if self.stations[si]
                    .autonomous_process
                    .as_ref()
                    .map(|p| p.task_id)
                    != Some(t.id)
                {
                    return Err(format!(
                        "task {} AutonomousRunning without matching station {} process",
                        t.id, t.station_id
                    ));
                }
            }
            TaskStatus::AwaitingUnload {
                station_id,
                sample_id,
                ..
            } => {
                if self.station_idx(*station_id).is_none() {
                    return Err(format!(
                        "task {} awaiting unload on unknown station {}",
                        t.id, station_id
                    ));
                }
                if Inventory::output_sample_of(&self.samples, *station_id) != Some(*sample_id) {
                    return Err(format!(
                        "task {} awaiting unload sample {} missing from station {} output",
                        t.id, sample_id, station_id
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn validate_history_job_ids(&self) -> Result<(), String> {
        for rec in &self.completions {
            if rec.job_id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "completion job {} exceeds next_job_id {}",
                    rec.job_id, self.ids.next_job_id
                ));
            }
        }
        for rec in &self.cancellations {
            if let Some(jid) = rec.job_id
                && jid.0 >= self.ids.next_job_id
            {
                return Err(format!(
                    "cancellation job {} exceeds next_job_id {}",
                    jid, self.ids.next_job_id
                ));
            }
        }
        Ok(())
    }
}
