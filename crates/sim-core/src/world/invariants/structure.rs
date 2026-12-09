use super::super::World;
use super::ValidatedEntityIds;
use crate::GridPos;
use crate::ids::{BatchOrderId, DoorId, RoomId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::spatial::IMPASSABLE_COST;
use crate::task::{TaskNode, TaskStatus, validate_sop_catalog};
use crate::time::MAX_SAFE_SIM_TICK;
use crate::time::SimTick;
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
        let tasks = if self.has_workflow() {
            let tasks = self.validate_tasks_structure(&stations)?;
            self.validate_sops_and_orders_structure(&tasks)?;
            tasks
        } else {
            HashSet::new()
        };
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
                    proc.started_by.0 != 0
                        || proc.task_ref.is_none()
                        || proc.mode.load_ticks != 0
                        || proc.sample_id.is_some()
                } else {
                    self.worker_idx(proc.started_by).is_none()
                }
                || proc.mode.auto_ticks == 0
                || proc.auto_start_tick > self.now_tick()
                || (proc.task_ref.is_none()
                    && proc.stage != crate::ProcessStage::CompletedInChamber
                    && st.physical_mode != Some(proc.mode)))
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
                || batch.members.iter().any(|m| {
                    m.units == 0
                        || m.ticks_remaining > m.total_auto_ticks
                        || m.task_ref.is_none() && m.sample_id.is_none()
                        || m.task_ref.is_some_and(|t| {
                            self.tasks
                                .installed_ref()
                                .and_then(|g| g.find_node(t))
                                .is_none()
                        })
                })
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

    fn validate_tasks_structure(
        &self,
        seen_stations: &HashSet<StationId>,
    ) -> Result<HashSet<TaskId>, String> {
        let mut seen_tasks = HashSet::new();
        let graph = self.tasks.installed_ref().ok_or("task graph missing")?;
        for n in graph.iter_nodes() {
            if matches!(n,crate::TaskNode::Atomic{resume_credit_permille,..} if *resume_credit_permille>=1000)
            {
                return Err("invalid resumed work credit".into());
            }
            let tid = n.id();
            if !seen_tasks.insert(tid) {
                return Err(format!("duplicate task id {tid}"));
            }
            if tid.0 >= self.ids.next_task_id {
                return Err(format!(
                    "task {tid} exceeds next_task_id {}",
                    self.ids.next_task_id
                ));
            }
            if let Some(sid) = n.effective_station()
                && !seen_stations.contains(&sid)
            {
                return Err(format!("task {tid} references unknown station {sid}"));
            }
            if let TaskNode::Atomic {
                spec,
                started_tick,
                status,
                ..
            } = n
            {
                self.validate_task_status_links(
                    tid,
                    n.effective_station(),
                    *started_tick,
                    spec.time.work_ticks,
                    status,
                )?;
            }
        }
        graph.validate_stn().map_err(|e| e.to_string())?;
        Ok(seen_tasks)
    }

    fn validate_task_status_links(
        &self,
        task_id: TaskId,
        bound_station: Option<StationId>,
        started_tick: Option<SimTick>,
        max_work_ticks: u64,
        status: &TaskStatus,
    ) -> Result<(), String> {
        match status {
            TaskStatus::Suspended {
                last_worker_id,
                work_progress_ticks,
                ..
            } => {
                self.validate_suspended_task_link(
                    task_id,
                    started_tick,
                    max_work_ticks,
                    *last_worker_id,
                    *work_progress_ticks,
                )?;
            }
            TaskStatus::InProgress {
                worker_id,
                job_id,
                co_workers,
                ..
            } => {
                self.validate_active_participant(task_id, *worker_id, *job_id, "in progress")?;
                let mut seen_cw = HashSet::from([*worker_id]);
                for &(cw_id, cw_jid) in co_workers {
                    if !seen_cw.insert(cw_id) {
                        return Err(format!("task {task_id} duplicate co-worker {cw_id}"));
                    }
                    self.validate_active_participant(task_id, cw_id, cw_jid, "co-worker")?;
                }
            }
            TaskStatus::AutonomousRunning { .. } => {
                if let Some(sid) = bound_station {
                    let Some(si) = self.station_idx(sid) else {
                        return Err(format!("task {task_id} unknown station {sid}"));
                    };
                    let in_auto = self.stations[si]
                        .autonomous_process
                        .as_ref()
                        .and_then(|p| p.task_ref)
                        == Some(task_id);
                    let in_batch = self.stations[si].active_batch.as_ref().is_some_and(|b| {
                        b.members
                            .iter()
                            .any(|m| !m.released && m.task_ref == Some(task_id))
                    });
                    if !in_auto && !in_batch {
                        return Err(format!(
                            "task {task_id} AutonomousRunning without matching station {sid} process"
                        ));
                    }
                } else if !self.unattended_unbound.iter().any(|r| r.task_id == task_id) {
                    return Err(format!(
                        "task {task_id} unbound AutonomousRunning without timer"
                    ));
                }
            }
            TaskStatus::HoldingForEndGate {
                station_id,
                worker_id,
                job_id,
                co_workers,
                ..
            } => {
                self.validate_holding_task_link(
                    task_id,
                    *station_id,
                    *worker_id,
                    *job_id,
                    co_workers,
                )?;
            }
            TaskStatus::AwaitingUnload {
                station_id,
                sample_id,
                ..
            } => {
                if self.station_idx(*station_id).is_none() {
                    return Err(format!(
                        "task {task_id} awaiting unload on unknown station {station_id}"
                    ));
                }
                if !self.sample_available_to_unload(*station_id, *sample_id)
                    && !self.manually_carried(task_id, *sample_id)
                {
                    return Err(format!(
                        "task {task_id} awaiting unload sample {sample_id} missing from station {station_id} output"
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn validate_suspended_task_link(
        &self,
        task_id: TaskId,
        started_tick: Option<SimTick>,
        max_work_ticks: u64,
        last_worker_id: WorkerId,
        work_progress_ticks: u64,
    ) -> Result<(), String> {
        if self.worker_idx(last_worker_id).is_none() {
            return Err(format!(
                "suspended task {task_id} references unknown worker {last_worker_id}"
            ));
        }
        if started_tick.is_none() {
            return Err(format!("suspended task {task_id} missing started_tick"));
        }
        if work_progress_ticks > max_work_ticks {
            return Err(format!(
                "suspended task {task_id} work_progress_ticks {work_progress_ticks} > {max_work_ticks}"
            ));
        }
        if self.workers.iter().any(|w| {
            w.cur_job
                .as_ref()
                .is_some_and(|j| j.lease.tasks.contains(&task_id))
        }) {
            return Err(format!(
                "suspended task {task_id} still leased by active job"
            ));
        }
        Ok(())
    }

    fn validate_active_participant(
        &self,
        task_id: TaskId,
        worker_id: WorkerId,
        job_id: crate::ids::JobId,
        role: &str,
    ) -> Result<(), String> {
        let Some(wi) = self.worker_idx(worker_id) else {
            return Err(format!("task {task_id} {role} unknown worker {worker_id}"));
        };
        if self.workers[wi].cur_job.as_ref().map(|j| j.id) != Some(job_id) {
            return Err(format!(
                "task {task_id} {role} job {job_id} not active on worker {worker_id}"
            ));
        }
        Ok(())
    }

    fn validate_holding_task_link(
        &self,
        task_id: TaskId,
        station_id: Option<StationId>,
        worker_id: Option<crate::ids::WorkerId>,
        job_id: Option<crate::ids::JobId>,
        co_workers: &[(crate::ids::WorkerId, crate::ids::JobId)],
    ) -> Result<(), String> {
        if let (Some(wid), Some(jid)) = (worker_id, job_id) {
            self.validate_active_participant(task_id, wid, jid, "holding")?;
            for &(cw_id, cw_jid) in co_workers {
                self.validate_active_participant(task_id, cw_id, cw_jid, "holding co-worker")?;
            }
        } else if let Some(sid) = station_id {
            let Some(si) = self.station_idx(sid) else {
                return Err(format!("holding task {task_id} unknown station {sid}"));
            };
            if !self.has_delivered(task_id, self.stations[si].id) {
                return Err(format!("holding task {task_id} missing receipt for {sid}"));
            }
        }
        Ok(())
    }

    fn validate_sops_and_orders_structure(&self, tasks: &HashSet<TaskId>) -> Result<(), String> {
        validate_sop_catalog(&self.sops)?;
        let mut seen_orders: HashSet<BatchOrderId> = HashSet::new();
        for ord in &self.batch_orders {
            if !seen_orders.insert(ord.id) {
                return Err(format!("duplicate batch order {}", ord.id));
            }
            if !self.sops.iter().any(|s| s.id == ord.sop_id) {
                return Err(format!(
                    "order {} references unknown {}",
                    ord.id, ord.sop_id
                ));
            }
            if !tasks.contains(&ord.root_task_id) {
                return Err(format!(
                    "order {} references unknown root task {}",
                    ord.id, ord.root_task_id
                ));
            }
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
