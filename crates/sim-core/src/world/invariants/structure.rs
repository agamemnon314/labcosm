use super::super::World;
use super::ValidatedEntityIds;
use crate::GridPos;
use crate::ids::{DoorId, RoomId, StationId, StorageSlotId, WorkerId};
use crate::spatial::IMPASSABLE_COST;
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
        self.validate_environment_structure(&footprints)?;
        self.validate_history_job_ids()?;
        Ok(ValidatedEntityIds {
            stations,
            workers,
            slots,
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
            if !st.footprint_size.is_valid() {
                return Err(format!(
                    "station {} footprint_size {}x{} must be >= 1x1",
                    st.id, st.footprint_size.width, st.footprint_size.height
                ));
            }
            for fp in st.footprint_cells() {
                if !self.room.contains(fp) {
                    return Err(format!("station {} footprint out of room bounds", st.id));
                }
                if self.obstacles.contains(&fp) {
                    return Err(format!("station {} footprint overlaps obstacle", st.id));
                }
                if !footprints.insert(fp) {
                    return Err(format!(
                        "station {} footprint overlaps another station at ({},{})",
                        st.id, fp.x, fp.y
                    ));
                }
            }
            self.validate_station_processes(st)?;
        }
        self.validate_station_spots(&footprints)?;
        Ok((seen_stations, footprints))
    }

    fn validate_station_processes(&self, st: &crate::station::StationState) -> Result<(), String> {
        if let Some(proc) = &st.autonomous_process
            && (proc.setup_job_id.0 >= self.ids.next_job_id
                || if proc.setup_job_id.0 == 0 {
                    proc.started_by.0 != 0 || proc.mode.load_ticks != 0 || proc.sample_id.is_some()
                } else {
                    self.worker_idx(proc.started_by).is_none()
                }
                || proc.mode.auto_ticks == 0
                || proc.auto_start_tick > self.now_tick())
        {
            return Err(format!(
                "invalid process or setup job {} (next_job_id {})",
                proc.setup_job_id, self.ids.next_job_id
            ));
        }
        if let Some(batch) = &st.active_batch {
            if st.autonomous_process.is_some() {
                return Err(format!(
                    "station {} cannot hold both autonomous_process and active_batch",
                    st.id
                ));
            }
            if batch.members.is_empty()
                || batch.mode != st.batch_spec.mode
                || batch.auto_start_tick > self.now_tick()
                || batch.ticks_remaining > batch.total_auto_ticks
                || batch.cur_member_idx >= batch.members.len()
                || (batch.awaiting_start
                    && (st.physical_mode.is_none()
                        || batch.ticks_remaining != batch.total_auto_ticks))
                || batch
                    .members
                    .iter()
                    .any(|m| m.units == 0 || m.ticks_remaining > m.total_auto_ticks)
            {
                return Err(format!("invalid batch on {}", st.id));
            }
            if batch.setup_job_id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "active batch setup job {} exceeds next_job_id {}",
                    batch.setup_job_id, self.ids.next_job_id
                ));
            }
            let used_units: u64 = batch
                .members
                .iter()
                .filter(|m| !m.released)
                .map(|m| u64::from(m.units))
                .sum();
            if used_units > u64::from(st.batch_spec.capacity_units.max(1)) {
                return Err(format!(
                    "station {} active batch units {used_units} exceeds capacity {}",
                    st.id, st.batch_spec.capacity_units
                ));
            }
        }
        Ok(())
    }

    fn validate_station_spots(&self, footprints: &HashSet<GridPos>) -> Result<(), String> {
        for st in &self.stations {
            let mut seen_spots = HashSet::new();
            for spot in st.all_interaction_spots() {
                if !seen_spots.insert(spot) {
                    return Err(format!("station {} duplicate interaction spot", st.id));
                }
                if !self.room.contains(spot) {
                    return Err(format!("station {} interaction spot out of bounds", st.id));
                }
                if footprints.contains(&spot) || self.obstacles.contains(&spot) {
                    return Err(format!(
                        "station {} footprint and interaction spot overlap",
                        st.id
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_environment_structure(&self, footprints: &HashSet<GridPos>) -> Result<(), String> {
        let mut seen_doors: HashSet<DoorId> = HashSet::new();
        let mut door_positions: HashSet<GridPos> = HashSet::new();
        for d in &self.environment.doors {
            if !seen_doors.insert(d.id) {
                return Err(format!("duplicate door id {}", d.id));
            }
            if !self.room.contains(d.pos)
                || self.obstacles.contains(&d.pos)
                || footprints.contains(&d.pos)
                || !door_positions.insert(d.pos)
            {
                return Err(format!(
                    "door {} invalid or overlapping pos ({},{})",
                    d.id, d.pos.x, d.pos.y
                ));
            }
            if d.traversal_ticks == 0 || d.traversal_ticks == IMPASSABLE_COST {
                return Err(format!(
                    "door {} invalid traversal_ticks {}",
                    d.id, d.traversal_ticks
                ));
            }
        }
        let mut seen_rooms: HashSet<RoomId> = HashSet::new();
        for rm in &self.environment.rooms {
            if !seen_rooms.insert(rm.id) {
                return Err(format!("duplicate room id {}", rm.id));
            }
            if rm.cleanliness_permille > 1000 || rm.min_cleanliness_permille > 1000 {
                return Err(format!(
                    "room {} invalid cleanliness {}/min {}",
                    rm.id, rm.cleanliness_permille, rm.min_cleanliness_permille
                ));
            }
            for &cell in &rm.cells {
                if !self.room.contains(cell) {
                    return Err(format!(
                        "room {} cell ({},{}) out of bounds",
                        rm.id, cell.x, cell.y
                    ));
                }
            }
        }
        Ok(())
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
            if w.tray_capacity == 0 {
                return Err(format!("worker {} tray_capacity must be >= 1", w.id));
            }
            if w.active_attention_permille() > 1000 {
                return Err(format!(
                    "worker {} active attention {} exceeds 1000‰",
                    w.id,
                    w.active_attention_permille()
                ));
            }
            if w.cur_job.is_some() != w.cur_driver.is_some() {
                return Err(format!("worker {} job/driver state mismatch", w.id));
            }
            if w.fatigue_permille > 1000 {
                return Err(format!(
                    "worker {} fatigue_permille {} exceeds 1000",
                    w.id, w.fatigue_permille
                ));
            }
            if let Some(ergo) = &w.ergonomics {
                ergo.validate_bounds()
                    .map_err(|reason| format!("worker {} ergonomics invalid: {reason}", w.id))?;
            } else if w.fatigue_permille != 0
                || w.recovering_fatigue
                || w.gown != crate::catalog::CleanroomGown::LabCoat
                || w.gowning_ticks_left() != 0
            {
                return Err(format!(
                    "worker {} holds non-default gown/fatigue state without ergonomics config",
                    w.id
                ));
            }
        }
        Ok(seen_workers)
    }

    fn validate_slots_structure(&self) -> Result<HashSet<StorageSlotId>, String> {
        let mut seen_slots = HashSet::new();
        for slot in &self.storage_slots {
            if slot.transfer_ticks == 0 {
                return Err("zero slot duration".into());
            }
            if !seen_slots.insert(slot.id) {
                return Err(format!("duplicate storage slot id {}", slot.id));
            }
            if !self.room.contains(slot.pos) || !self.room.contains(slot.interaction_pos) {
                return Err(format!("storage slot {} out of room bounds", slot.id));
            }
        }
        Ok(seen_slots)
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
