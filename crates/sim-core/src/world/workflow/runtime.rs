use super::super::World;
use super::super::physical_step::PhysicalStepOutcome;
use super::WorkflowAdapter;
use crate::ids::{JobId, ProcessId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{DispatchPolicy, JobCondition};
use crate::material::Inventory;
use crate::record::PhysicalEventKind as E;
use crate::reservation::WaitQueue;
use crate::scenario::GridPos;
use crate::task::{BatchOrderRecord, SopDef, TaskGraph};
use crate::time::SimTick;
use crate::world::UnattendedUnboundRun;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::world) struct ProcessTaskBinding {
    pub task_id: TaskId,
    pub station_id: StationId,
    pub worker_id: WorkerId,
    pub setup_job_id: JobId,
    pub task_start_tick: SimTick,
    #[serde(alias = "auto_start_tick")]
    pub started_auto_tick: SimTick,
    pub walk_ticks: u64,
    pub load_ticks: u64,
    pub auto_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_id: Option<SampleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_tick: Option<SimTick>,
    #[serde(default)]
    pub settled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::world) struct BatchMemberBinding {
    pub task_id: TaskId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_id: Option<SampleId>,
    pub total_auto_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_tick: Option<SimTick>,
    #[serde(default)]
    pub settled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::world) struct BatchTaskBinding {
    pub station_id: StationId,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub batch_start_tick: SimTick,
    #[serde(default, alias = "auto_start_tick")]
    pub started_auto_tick: SimTick,
    pub walk_ticks: u64,
    pub setup_ticks: u64,
    pub members: BTreeMap<usize, BatchMemberBinding>,
}

/// Optional workflow runtime mounted outside physical 5M1E entities (`S20.5+`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::world) struct WorkflowRuntime {
    pub(in crate::world) tasks: TaskGraph,
    pub(in crate::world) adapter: WorkflowAdapter,
    pub(in crate::world) dispatch_policy: DispatchPolicy,
    #[serde(default, skip_serializing_if = "WaitQueue::is_empty")]
    pub(in crate::world) wait_queue: WaitQueue,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::world) unattended_unbound: Vec<UnattendedUnboundRun>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::world) sops: Vec<SopDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::world) batch_orders: Vec<BatchOrderRecord>,
    #[serde(default)]
    pub(in crate::world) event_cursor: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::world) job_tasks: BTreeMap<JobId, Vec<TaskId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::world) sample_tasks: BTreeMap<SampleId, TaskId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::world) process_bindings: BTreeMap<ProcessId, ProcessTaskBinding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::world) batch_bindings: BTreeMap<ProcessId, BatchTaskBinding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::world) work_receipts: BTreeMap<TaskId, crate::CompletionRecord>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(in crate::world) holding_end_gate_jobs: BTreeSet<JobId>,
}

impl WorkflowRuntime {
    pub(in crate::world) fn new(
        tasks: TaskGraph,
        dispatch_policy: DispatchPolicy,
        sops: Vec<SopDef>,
        batch_orders: Vec<BatchOrderRecord>,
    ) -> Self {
        Self {
            tasks,
            adapter: WorkflowAdapter::default(),
            dispatch_policy,
            wait_queue: WaitQueue::default(),
            unattended_unbound: Vec::new(),
            sops,
            batch_orders,
            event_cursor: 0,
            job_tasks: BTreeMap::new(),
            sample_tasks: BTreeMap::new(),
            process_bindings: BTreeMap::new(),
            batch_bindings: BTreeMap::new(),
            work_receipts: Default::default(),
            holding_end_gate_jobs: BTreeSet::new(),
        }
    }
}

pub(in crate::world) struct PreTickInfo {
    pub extra_shedding: Vec<GridPos>,
}

impl World {
    pub(in crate::world) fn wf(&self) -> Option<&WorkflowRuntime> {
        self.workflow_runtime.as_deref()
    }

    pub(in crate::world) fn wf_mut(&mut self) -> Option<&mut WorkflowRuntime> {
        self.workflow_runtime.as_deref_mut()
    }

    pub(in crate::world) fn expect_wf(&self) -> &WorkflowRuntime {
        self.workflow_runtime
            .as_deref()
            .expect("workflow runtime mounted")
    }

    pub(in crate::world) fn expect_wf_mut(&mut self) -> &mut WorkflowRuntime {
        self.workflow_runtime
            .as_deref_mut()
            .expect("workflow runtime mounted")
    }

    pub(in crate::world) fn wf_job_task(&self, job_id: JobId) -> Option<TaskId> {
        self.wf()?
            .job_tasks
            .get(&job_id)
            .and_then(|v| v.first().copied())
    }

    pub(in crate::world) fn wf_job_leased_tasks(&self, job_id: JobId) -> &[TaskId] {
        self.wf()
            .and_then(|wf| wf.job_tasks.get(&job_id))
            .map_or(&[], Vec::as_slice)
    }

    pub(in crate::world) fn wf_bind_job_tasks(&mut self, job_id: JobId, tasks: Vec<TaskId>) {
        if let Some(wf) = self.wf_mut() {
            if tasks.is_empty() {
                wf.job_tasks.remove(&job_id);
            } else {
                wf.job_tasks.insert(job_id, tasks);
            }
        }
    }

    pub(in crate::world) fn wf_unbind_job(&mut self, job_id: JobId) {
        if let Some(wf) = self.wf_mut() {
            wf.job_tasks.remove(&job_id);
            wf.holding_end_gate_jobs.remove(&job_id);
        }
    }

    pub(in crate::world) fn wf_sample_task(&self, sample_id: SampleId) -> Option<TaskId> {
        self.wf()?.sample_tasks.get(&sample_id).copied()
    }

    pub(in crate::world) fn wf_bind_sample_task(
        &mut self,
        sample_id: SampleId,
        task: Option<TaskId>,
    ) {
        if let Some(wf) = self.wf_mut() {
            if let Some(tid) = task {
                wf.sample_tasks.insert(sample_id, tid);
            } else {
                wf.sample_tasks.remove(&sample_id);
            }
        }
    }

    pub(in crate::world) fn wf_clear_sample_task_matching(
        &mut self,
        sample_id: SampleId,
        expected: Option<TaskId>,
    ) {
        if let Some(wf) = self.wf_mut()
            && wf.sample_tasks.get(&sample_id).copied() == expected
        {
            wf.sample_tasks.remove(&sample_id);
        }
    }

    pub(in crate::world) fn wf_clear_samples_for_task(&mut self, task_id: TaskId) {
        let samples_to_clear: Vec<SampleId> = self
            .wf()
            .map(|wf| {
                wf.sample_tasks
                    .iter()
                    .filter_map(|(&s, &t)| (t == task_id).then_some(s))
                    .collect()
            })
            .unwrap_or_default();
        for sid in samples_to_clear {
            if let Some(si) = self.sample_idx(sid) {
                Inventory::release_claim(&mut self.samples[si]);
            }
            self.expect_wf_mut().sample_tasks.remove(&sid);
        }
    }

    pub(in crate::world) fn wf_process_task(&self, pid: ProcessId) -> Option<TaskId> {
        self.wf()?.process_bindings.get(&pid).map(|b| b.task_id)
    }

    pub(in crate::world) fn wf_batch_member_task(
        &self,
        pid: ProcessId,
        ordinal: usize,
    ) -> Option<TaskId> {
        self.wf()?
            .batch_bindings
            .get(&pid)?
            .members
            .get(&ordinal)
            .map(|m| m.task_id)
    }

    pub(in crate::world) fn wf_is_job_holding_end_gate(&self, job_id: JobId) -> bool {
        self.wf()
            .is_some_and(|wf| wf.holding_end_gate_jobs.contains(&job_id))
    }

    pub(in crate::world) fn wf_set_job_holding_end_gate(&mut self, job_id: JobId, holding: bool) {
        if let Some(wf) = self.wf_mut() {
            if holding {
                wf.holding_end_gate_jobs.insert(job_id);
            } else {
                wf.holding_end_gate_jobs.remove(&job_id);
            }
        }
    }

    pub(in crate::world) fn step_workflow_pre_tick(&mut self) -> PreTickInfo {
        for i in 0..self.workers.len() {
            self.account_route_interval(i);
        }
        let extra_shedding: Vec<GridPos> = self
            .expect_wf()
            .unattended_unbound
            .iter()
            .filter(|r| r.environment_impact == crate::EnvironmentImpact::ShedsParticles)
            .filter_map(|r| r.work_pos)
            .collect();
        PreTickInfo { extra_shedding }
    }

    pub(in crate::world) fn wf_paused_jobs(&self) -> BTreeSet<JobId> {
        self.wf()
            .map_or_else(BTreeSet::new, |wf| wf.holding_end_gate_jobs.clone())
    }

    pub(in crate::world) fn wf_managed_jobs(&self) -> BTreeSet<JobId> {
        self.wf()
            .map_or_else(BTreeSet::new, |wf| wf.job_tasks.keys().copied().collect())
    }

    pub(in crate::world) fn workflow_tick_sets(&self) -> (BTreeSet<JobId>, BTreeSet<JobId>) {
        (self.wf_paused_jobs(), self.wf_managed_jobs())
    }

    pub(in crate::world) fn finish_or_hold_worker_job(
        &mut self,
        w_idx: usize,
        cond: JobCondition,
        now: SimTick,
    ) -> bool {
        let managed = self.wf_managed_jobs();
        if self.finish_direct_group(w_idx, cond, now, &managed) {
            return true;
        }
        if let Some(coop_tid) = self.worker_active_coop_task(w_idx) {
            return self.handle_coop_worker_job_end(w_idx, coop_tid, cond, now);
        }
        if cond == JobCondition::Succeeded {
            if let Some(penalty) = self.try_complete_worker_job(w_idx, now) {
                self.cleanup_current_job_with_penalty(w_idx, JobCondition::Succeeded, penalty, now);
                return true;
            }
            return self.workers[w_idx].cur_job.is_none();
        }
        self.cleanup_current_job(w_idx, cond, now);
        true
    }

    pub(in crate::world) fn apply_worker_physical_outcome(
        &mut self,
        outcome: &mut PhysicalStepOutcome,
        now: SimTick,
    ) -> bool {
        let mut freed = outcome.state_freed;
        outcome.state_freed = false;
        let drained = std::mem::take(outcome);
        self.sync_workflow_events(&drained, now);
        for (w_idx, job_id) in drained.interrupted_jobs {
            if self.workers[w_idx]
                .cur_job
                .as_ref()
                .is_some_and(|j| j.id == job_id)
            {
                self.interrupt_workflow_job(w_idx, job_id, now);
                freed = true;
            }
        }
        for (w_idx, cond) in drained.finished_workers {
            if self.workers[w_idx].cur_job.is_some() {
                freed |= self.finish_or_hold_worker_job(w_idx, cond, now);
            }
        }
        freed
    }

    pub(in crate::world) fn sync_workflow_events(
        &mut self,
        outcome: &PhysicalStepOutcome,
        now: SimTick,
    ) {
        if !self.has_workflow() {
            return;
        }
        for &wid in &outcome.started_rest {
            self.expect_wf_mut().wait_queue.remove_by_worker(wid);
        }
        self.consume_physical_event_cursor();
        let active_pids: std::collections::BTreeSet<ProcessId> = self
            .stations
            .iter()
            .filter_map(|s| s.autonomous_process.as_ref().map(|p| p.id))
            .collect();
        self.expect_wf_mut()
            .process_bindings
            .retain(|pid, b| !b.settled || active_pids.contains(pid));
        for &sample in &outcome.loaded_samples {
            self.observe_new_load(sample, now);
        }
        for &(job_id, reagent_id, amount) in &outcome.consumed_reagents {
            if let Some(tid) = self.wf_job_task(job_id) {
                let unit_cost = self
                    .reagents
                    .get(&reagent_id)
                    .map_or(0, |r| r.unit_cost_milli);
                self.expect_wf_mut()
                    .tasks
                    .record_material_cost(tid, i64::from(amount).saturating_mul(unit_cost));
            }
        }
        for &(sample, station, worker, job) in &outcome.unloads {
            if self.wf_job_task(job).is_none() {
                self.observe_manual_unload(sample, station, worker, job);
            }
        }
        for &(sample, worker, job) in &outcome.placements {
            if self.wf_job_task(job).is_none() {
                self.observe_manual_placement(sample, worker, job, now);
            }
        }
    }

    fn consume_physical_event_cursor(&mut self) {
        let total = self.physical_events.entries().len();
        let cursor = self.expect_wf().event_cursor;
        if cursor >= total {
            return;
        }
        let events: Vec<_> = self.physical_events.entries()[cursor..total].to_vec();
        self.expect_wf_mut().event_cursor = total;
        for ev in events {
            match ev.kind {
                E::ProcessStarted { process, .. } => {
                    if let Some(b) = self.expect_wf_mut().process_bindings.get_mut(&process) {
                        b.started_auto_tick = ev.tick;
                    }
                }
                E::BatchStarted { process, .. } => {
                    if let Some(b) = self.expect_wf_mut().batch_bindings.get_mut(&process) {
                        b.started_auto_tick = ev.tick;
                    }
                }
                E::ProcessPhysicallyCompleted { station, process } => {
                    let no_sample =
                        if let Some(b) = self.expect_wf_mut().process_bindings.get_mut(&process) {
                            b.completed_tick = Some(ev.tick);
                            b.sample_id.is_none()
                        } else {
                            false
                        };
                    if no_sample {
                        self.observe_process_by_binding(station, process, ev.tick);
                    }
                }
                E::BatchMemberCompleted {
                    station,
                    process,
                    member,
                    sample,
                } => {
                    let no_sample = if let Some(b) =
                        self.expect_wf_mut().batch_bindings.get_mut(&process)
                        && let Some(m) = b.members.get_mut(&member)
                    {
                        m.completed_tick = Some(ev.tick);
                        if sample.is_none() {
                            m.settled = true;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if no_sample {
                        self.observe_batch_member_by_binding(station, process, member, ev.tick);
                    }
                }
                E::OutputAvailable { station, sample } => {
                    self.handle_output_available_event(station, sample, ev.tick);
                }
                _ => {}
            }
        }
    }

    fn handle_output_available_event(
        &mut self,
        station: StationId,
        sample: SampleId,
        tick: SimTick,
    ) {
        let proc_match = self
            .expect_wf()
            .process_bindings
            .iter()
            .find_map(|(&pid, b)| {
                (b.station_id == station
                    && b.sample_id == Some(sample)
                    && b.completed_tick.is_some()
                    && !b.settled)
                    .then_some(pid)
            });
        if let Some(pid) = proc_match {
            self.observe_process_by_binding(station, pid, tick);
            return;
        }
        let batch_match = self
            .expect_wf()
            .batch_bindings
            .iter()
            .find_map(|(&bid, b)| {
                (b.station_id == station).then_some(())?;
                b.members.iter().find_map(|(&ord, m)| {
                    (m.sample_id == Some(sample) && m.completed_tick.is_some() && !m.settled)
                        .then_some((bid, ord))
                })
            });
        if let Some((bid, ord)) = batch_match {
            if let Some(m) = self
                .expect_wf_mut()
                .batch_bindings
                .get_mut(&bid)
                .and_then(|b| b.members.get_mut(&ord))
            {
                m.settled = true;
            }
            self.observe_batch_member_by_binding(station, bid, ord, tick);
        }
    }

    pub(in crate::world) fn step_workflow_post_tick(
        &mut self,
        now: SimTick,
        mut state_freed: bool,
        outcome: PhysicalStepOutcome,
    ) {
        self.sync_workflow_events(&outcome, now);
        state_freed |= outcome.state_freed;

        for (w_idx, job_id) in outcome.interrupted_jobs {
            if self.workers[w_idx]
                .cur_job
                .as_ref()
                .is_some_and(|j| j.id == job_id)
            {
                self.interrupt_workflow_job(w_idx, job_id, now);
                state_freed = true;
            }
        }
        for (w_idx, cond) in outcome.finished_workers {
            if self.workers[w_idx].cur_job.is_some() {
                state_freed |= self.finish_or_hold_worker_job(w_idx, cond, now);
            }
        }
        for w_idx in outcome.moved_from_airlock {
            state_freed |= self.preemptible_job(w_idx, now).is_some();
        }
        if self.settle_holding_end_gates(now) {
            state_freed = true;
        }
        if self.suspend_off_shift_preemptible_tasks(now) {
            state_freed = true;
        }
        self.handoff_off_duty(now);
        let shift_entered = self.any_worker_entered_shift(now);
        if state_freed || shift_entered || self.any_time_gated_task_ready(now) {
            self.arbitrate_work(now);
            if self.settle_holding_end_gates(now) {
                self.arbitrate_work(now);
            }
        } else {
            self.sweep_expired_pending_tasks(now);
        }
    }

    pub(in crate::world) fn interrupt_workflow_job(
        &mut self,
        w_idx: usize,
        job_id: JobId,
        now: SimTick,
    ) {
        let managed: BTreeSet<JobId> = self.expect_wf().job_tasks.keys().copied().collect();
        if self.finish_direct_group(w_idx, JobCondition::InterruptForced, now, &managed) {
            return;
        }
        let worker_id = self.workers[w_idx].id;
        if let Some(task) = self.wf_job_task(job_id)
            && let Some(t_idx) = self.expect_wf().tasks.index_of(task)
        {
            if self.interrupt_unlicensed_unload(w_idx, t_idx, task) {
                return;
            }
            if self.worker_active_coop_task(w_idx).is_some() {
                self.cancel_task(task);
            } else {
                let _ = self.cancel_in_progress_job(t_idx, w_idx, worker_id, task, job_id, now);
            }
        } else {
            self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
        }
    }
}
