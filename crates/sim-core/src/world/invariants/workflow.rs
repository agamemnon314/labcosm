use super::super::World;
use super::ValidatedEntityIds;
use crate::ids::{BatchOrderId, StationId, TaskId, WorkerId};
use crate::task::{TaskNode, TaskStatus, validate_sop_catalog};
use crate::time::SimTick;
use std::collections::HashSet;

impl World {
    pub(super) fn validate_workflow_invariants(
        &self,
        ids: &ValidatedEntityIds,
    ) -> Result<(), String> {
        self.validate_routes()?;
        self.validate_settlements()?;
        let tasks = self.validate_tasks_structure(&ids.stations)?;
        self.validate_sops_and_orders_structure(&tasks)?;
        self.validate_wait_requests(&ids.stations, &ids.workers, &tasks)?;
        self.validate_workflow_bindings(ids, &tasks)
    }

    fn validate_tasks_structure(
        &self,
        seen_stations: &HashSet<StationId>,
    ) -> Result<HashSet<TaskId>, String> {
        let mut seen_tasks = HashSet::new();
        let graph = &self.expect_wf().tasks;
        for n in graph.iter_nodes() {
            if matches!(
                n,
                crate::TaskNode::Atomic {
                    resume_credit_permille,
                    ..
                } if *resume_credit_permille >= 1000
            ) {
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
                self.validate_autonomous_running_link(task_id, bound_station)?;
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

    fn validate_autonomous_running_link(
        &self,
        task_id: TaskId,
        bound_station: Option<StationId>,
    ) -> Result<(), String> {
        let wf = self.expect_wf();
        if let Some(sid) = bound_station {
            let Some(si) = self.station_idx(sid) else {
                return Err(format!("task {task_id} unknown station {sid}"));
            };
            let in_auto = self.stations[si]
                .autonomous_process
                .as_ref()
                .is_some_and(|p| {
                    wf.process_bindings
                        .get(&p.id)
                        .is_some_and(|b| b.task_id == task_id)
                });
            let in_batch = self.stations[si].active_batch.as_ref().is_some_and(|b| {
                wf.batch_bindings.get(&b.id).is_some_and(|bb| {
                    b.members.iter().enumerate().any(|(idx, m)| {
                        !m.released && bb.members.get(&idx).is_some_and(|bm| bm.task_id == task_id)
                    })
                })
            });
            if !in_auto && !in_batch {
                return Err(format!(
                    "task {task_id} AutonomousRunning without matching station {sid} process"
                ));
            }
        } else if !wf.unattended_unbound.iter().any(|r| r.task_id == task_id) {
            return Err(format!(
                "task {task_id} unbound AutonomousRunning without timer"
            ));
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
                .is_some_and(|j| self.wf_job_leased_tasks(j.id).contains(&task_id))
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
        worker_id: Option<WorkerId>,
        job_id: Option<crate::ids::JobId>,
        co_workers: &[(WorkerId, crate::ids::JobId)],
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
            if !self.has_delivered(task_id, self.stations[si].id)
                && !self
                    .expect_wf()
                    .work_receipts
                    .get(&task_id)
                    .is_some_and(|r| r.station_id == Some(sid))
            {
                return Err(format!("holding task {task_id} missing receipt for {sid}"));
            }
        } else if !self.expect_wf().work_receipts.contains_key(&task_id)
            && !self
                .expect_wf()
                .unattended_unbound
                .iter()
                .any(|r| r.task_id == task_id && r.ticks_remaining == 0)
        {
            return Err(format!(
                "holding task {task_id} has no finished work or timer"
            ));
        }
        Ok(())
    }

    fn validate_sops_and_orders_structure(&self, tasks: &HashSet<TaskId>) -> Result<(), String> {
        let wf = self.expect_wf();
        validate_sop_catalog(&wf.sops)?;
        let mut seen_orders: HashSet<BatchOrderId> = HashSet::new();
        for ord in &wf.batch_orders {
            if !seen_orders.insert(ord.id) {
                return Err(format!("duplicate batch order {}", ord.id));
            }
            if !wf.sops.iter().any(|s| s.id == ord.sop_id) {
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

    fn validate_wait_requests(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_workers: &HashSet<WorkerId>,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        let mut seen_requests = HashSet::new();
        for req in self.expect_wf().wait_queue.iter() {
            if !seen_requests.insert(req.id) {
                return Err(format!("duplicate wait request id {}", req.id));
            }
            if req.id.0 >= self.ids.next_request_id {
                return Err(format!(
                    "wait request {} exceeds next_request_id {}",
                    req.id, self.ids.next_request_id
                ));
            }
            if !seen_workers.contains(&req.worker_id) {
                return Err(format!(
                    "wait request {} references unknown worker {}",
                    req.id, req.worker_id
                ));
            }
            if !seen_stations.contains(&req.station_id) {
                return Err(format!(
                    "wait request {} references unknown station {}",
                    req.id, req.station_id
                ));
            }
            if !seen_tasks.contains(&req.task_id) {
                return Err(format!(
                    "wait request {} references unknown task {}",
                    req.id, req.task_id
                ));
            }
        }
        Ok(())
    }

    fn validate_workflow_bindings(
        &self,
        ids: &ValidatedEntityIds,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        let wf = self.expect_wf();
        if wf.event_cursor > self.physical_events.len() {
            return Err("workflow event_cursor exceeds physical_events length".into());
        }
        for (&job_id, tids) in &wf.job_tasks {
            if job_id.0 == 0 || job_id.0 >= self.ids.next_job_id || tids.is_empty() {
                return Err(format!("invalid workflow job binding {job_id}"));
            }
            for tid in tids {
                if !seen_tasks.contains(tid) {
                    return Err(format!("job {job_id} binds unknown task {tid}"));
                }
            }
        }
        for (&smp_id, &tid) in &wf.sample_tasks {
            if self.sample_idx(smp_id).is_none() || !seen_tasks.contains(&tid) {
                return Err(format!("invalid sample task binding ({smp_id}, {tid})"));
            }
        }
        for (&pid, b) in &wf.process_bindings {
            if pid.0 == 0
                || pid.0 >= self.ids.next_process_id
                || !seen_tasks.contains(&b.task_id)
                || !ids.stations.contains(&b.station_id)
                || b.setup_job_id.0 >= self.ids.next_job_id
            {
                return Err(format!("invalid process binding {pid}"));
            }
        }
        for (&pid, b) in &wf.batch_bindings {
            if pid.0 == 0
                || pid.0 >= self.ids.next_process_id
                || !ids.stations.contains(&b.station_id)
                || b.setup_job_id.0 >= self.ids.next_job_id
                || b.members.values().any(|m| !seen_tasks.contains(&m.task_id))
            {
                return Err(format!("invalid batch binding {pid}"));
            }
        }
        self.validate_workflow_station_consistency(wf)?;
        self.validate_workflow_job_consistency(wf)
    }

    fn validate_workflow_station_consistency(
        &self,
        wf: &crate::world::workflow::WorkflowRuntime,
    ) -> Result<(), String> {
        for st in &self.stations {
            if let Some(proc) = &st.autonomous_process {
                let binding = wf.process_bindings.get(&proc.id);
                // Sample-free, unbound self-checks are validated in both world modes.
                if binding.is_none()
                    && proc.sample_id.is_some()
                    && (proc.setup_job_id.0 == 0
                        || (proc.stage != crate::ProcessStage::CompletedInChamber
                            && st.physical_mode != Some(proc.mode)))
                {
                    return Err(format!("unbound invalid process on {}", st.id));
                }
            }
            if let Some(batch) = &st.active_batch {
                let binding = wf.batch_bindings.get(&batch.id);
                if binding.is_none() && batch.members.iter().any(|m| m.sample_id.is_none()) {
                    return Err(format!("unbound batch member without sample on {}", st.id));
                }
            }
        }
        Ok(())
    }

    fn validate_workflow_job_consistency(
        &self,
        wf: &crate::world::workflow::WorkflowRuntime,
    ) -> Result<(), String> {
        for &jid in &wf.holding_end_gate_jobs {
            if !self
                .workers
                .iter()
                .any(|w| w.cur_job.as_ref().is_some_and(|j| j.id == jid))
            {
                return Err(format!("holding_end_gate job {jid} is not active"));
            }
        }
        for w in &self.workers {
            let Some(job) = &w.cur_job else {
                continue;
            };
            let leased = self.wf_job_leased_tasks(job.id);
            for &smp_id in &job.lease.samples {
                if let Some(&tid) = wf.sample_tasks.get(&smp_id)
                    && !leased.contains(&tid)
                {
                    return Err(format!("job {} sample {smp_id} task mismatch", job.id));
                }
            }
            if job.kind.is_batch_load()
                && !leased.is_empty()
                && job.lease.batch_members.len() != leased.len()
            {
                return Err(format!("job {} batch lease size mismatch", job.id));
            }
        }
        Ok(())
    }
}
