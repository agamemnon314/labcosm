use super::World;
use crate::ids::{StationId, TaskId};
use crate::job::mind::{UtilityEvalInput, score_task_utility};
use crate::job::{CandidatePolicyMeta, DispatchPolicy, ToilCompleteMode};
use crate::material::{Inventory, SampleLocation};
use crate::task::{
    FacilityRole, InterruptPolicy, MachineState, PrecedenceKind, SampleFlowSpec, TaskNode,
};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn set_dispatch_policy(
        &mut self,
        policy: DispatchPolicy,
    ) -> super::CommandOutcome {
        let now = self.clock.ticks_game;
        self.expect_wf_mut().dispatch_policy = policy.clone();
        self.logs.record(
            now,
            "dispatch_policy_updated",
            format!("调度策略已切换为 {policy:?}"),
        );
        self.arbitrate_work(now);
        super::CommandOutcome::DispatchPolicyUpdated { policy }
    }

    pub(in crate::world) fn task_policy_meta(
        &self,
        task_id: TaskId,
        member_tasks: Vec<TaskId>,
        now: SimTick,
    ) -> CandidatePolicyMeta {
        let batch_len = member_tasks.len().max(1);
        let created_tick = self
            .expect_wf()
            .tasks
            .find_node(task_id)
            .and_then(|n| match n {
                TaskNode::Atomic { created_tick, .. } => Some(*created_tick),
                TaskNode::Composite { .. } => None,
            })
            .unwrap_or(SimTick(0));
        let utility_score = if member_tasks.len() > 1 {
            member_tasks
                .iter()
                .map(|&tid| self.task_utility(tid, batch_len, now))
                .max()
                .unwrap_or(0)
        } else {
            self.task_utility(task_id, 1, now)
        };
        CandidatePolicyMeta {
            lead_task_id: task_id,
            member_tasks,
            created_tick,
            utility_score,
        }
    }

    pub(in crate::world) fn task_utility(
        &self,
        task_id: TaskId,
        batch_member_count: usize,
        now: SimTick,
    ) -> i64 {
        let Some(TaskNode::Atomic {
            spec,
            work_progress_ticks,
            ..
        }) = self.expect_wf().tasks.find_node(task_id)
        else {
            return 0;
        };
        let remaining_duration = spec
            .time
            .work_ticks
            .saturating_sub(*work_progress_ticks)
            .saturating_add(spec.time.auto_ticks)
            .max(1);
        let tightest_window_slack = self.tightest_window_slack(task_id, remaining_duration, now);
        let is_active_cip = spec.facility.role == FacilityRole::CleanInPlace
            && spec
                .primary_station_hint()
                .and_then(|sid| self.station_idx(sid))
                .is_some_and(|si| {
                    matches!(
                        self.stations[si].machine_state,
                        MachineState::DirtyNeedsCip { .. }
                    )
                });
        let unblocks_station_output = match &spec.material.sample_flow {
            SampleFlowSpec::Single {
                sample_id,
                source_station: Some(src),
                ..
            } => {
                Inventory::output_samples_of(&self.samples, *src).contains(sample_id)
                    && self
                        .samples
                        .iter()
                        .find(|s| s.id == *sample_id)
                        .is_some_and(|s| {
                            s.location == SampleLocation::StationOutput { station_id: *src }
                        })
            }
            _ => false,
        };
        score_task_utility(&UtilityEvalInput {
            priority: spec.cost.priority,
            now,
            remaining_duration,
            due_tick: spec.time.due_tick,
            tightest_window_slack,
            is_active_cip,
            unblocks_station_output,
            batch_member_count,
        })
    }

    fn tightest_window_slack(
        &self,
        task_id: TaskId,
        remaining_duration: u64,
        now: SimTick,
    ) -> Option<i64> {
        let tasks = &self.expect_wf().tasks;
        let already_started = tasks
            .find_node(task_id)
            .and_then(TaskNode::started_tick)
            .is_some();
        let mut min_slack: Option<i64> = None;
        for edge in tasks.incoming_edges(task_id) {
            if already_started
                && matches!(
                    edge.kind,
                    PrecedenceKind::EndToStart | PrecedenceKind::StartToStart
                )
            {
                continue;
            }
            let Some(max_lag) = edge.max_lag else {
                continue;
            };
            let Some(pred) = tasks.find_node(edge.from) else {
                continue;
            };
            let anchor = match edge.kind {
                PrecedenceKind::EndToStart | PrecedenceKind::EndToEnd => pred.completed_tick(),
                PrecedenceKind::StartToStart | PrecedenceKind::StartToEnd => pred.started_tick(),
            };
            let Some(anchor_tick) = anchor else {
                continue;
            };
            let deadline = (anchor_tick.0 as i64).saturating_add(max_lag);
            let needed = match edge.kind {
                PrecedenceKind::EndToStart | PrecedenceKind::StartToStart => 0,
                PrecedenceKind::EndToEnd | PrecedenceKind::StartToEnd => remaining_duration as i64,
            };
            let slack = deadline.saturating_sub((now.0 as i64).saturating_add(needed));
            min_slack = Some(min_slack.map_or(slack, |cur| cur.min(slack)));
        }
        min_slack
    }

    pub(in crate::world) fn station_only_reserved_by_worker(&self, station_id: StationId) -> bool {
        let Some(st_idx) = self.station_idx(station_id) else {
            return false;
        };
        let st = &self.stations[st_idx];
        st.autonomous_process.is_none()
            && st.active_batch.is_none()
            && Inventory::output_sample_of(&self.samples, station_id).is_none()
    }

    /// A worker becomes a candidate for either kind of replacement only
    /// after leaving the entire airlock and releasing material custody.
    pub(in crate::world) fn preemptible_job(
        &self,
        w_idx: usize,
        now: SimTick,
    ) -> Option<(TaskId, usize, &crate::job::Job, &crate::job::JobDriver)> {
        let w = &self.workers[w_idx];
        let job = w.cur_job.as_ref()?;
        let tid = self.wf_job_task(job.id)?;
        let driver = w.cur_driver.as_ref()?;
        if !w.is_available_for_work(now)
            || self.in_airlock(w.pos)
            || !job.kind.supports_preempt_resume()
            || self.wf_job_leased_tasks(job.id).len() > 1
            || w.total_carried_reagents() > 0
            || Inventory::carried_sample_of(&self.samples, w.id).is_some()
            || driver.ended
            || self.wf_is_job_holding_end_gate(job.id)
        {
            return None;
        }
        let t_idx = self.expect_wf().tasks.index_of(tid)?;
        let TaskNode::Atomic { spec, .. } = self.expect_wf().tasks.get(t_idx) else {
            return None;
        };
        (spec.personnel.worker_count <= 1
            && spec.time.interrupt_policy == InterruptPolicy::PreemptResume)
            .then_some((tid, t_idx, job, driver))
    }

    /// Finds the lowest-ranked `PreemptResume` worker that would qualify once freed,
    /// without releasing the worker until the caller atomically launches the replacement job.
    pub(in crate::world) fn find_preempt_target<F>(
        &self,
        cand_meta: &CandidatePolicyMeta,
        qualifies_fn: F,
        now: SimTick,
    ) -> Option<(usize, TaskId, usize, u64)>
    where
        F: Fn(&Self, usize, u16, Option<StationId>) -> bool,
    {
        let mut best: Option<(
            crate::job::policy::IncumbentEvictKey,
            usize,
            TaskId,
            usize,
            u64,
        )> = None;
        for (w_idx, w) in self.workers.iter().enumerate() {
            let Some((cur_tid, cur_t_idx, job, driver)) = self.preemptible_job(w_idx, now) else {
                continue;
            };
            let cur_meta = self.task_policy_meta(cur_tid, vec![cur_tid], now);
            if !self
                .expect_wf()
                .dispatch_policy
                .should_preempt(cand_meta, &cur_meta)
            {
                continue;
            }
            let freed_avail_att = 1000u16.saturating_sub(w.supervision_attention_permille());
            let freed_station = job
                .lease
                .station
                .filter(|&sid| self.station_only_reserved_by_worker(sid));
            if !qualifies_fn(self, w_idx, freed_avail_att, freed_station) {
                continue;
            }
            let delta = driver.settled_delay().map_or(0, |v| v.0);
            let evict_key = self
                .expect_wf()
                .dispatch_policy
                .incumbent_evict_key(w.id, &cur_meta);
            if best.as_ref().is_none_or(|(bk, ..)| evict_key < *bk) {
                best = Some((evict_key, w_idx, cur_tid, cur_t_idx, delta));
            }
        }
        best.map(|(_, w_idx, cur_tid, cur_t_idx, delta)| (w_idx, cur_tid, cur_t_idx, delta))
    }

    pub(super) fn restore_work_credit(&mut self, w: usize, now: SimTick) {
        let Some(t) = self.workers[w]
            .cur_job
            .as_ref()
            .and_then(|j| self.wf_job_task(j.id))
        else {
            return;
        };
        if self.workers[w].cur_driver.as_ref().is_some_and(|d| {
            d.toil_started_tick < now
                && d.ticks_spent_this_toil == 0
                && d.cur_toil()
                    .is_some_and(|t| t.complete_mode == ToilCompleteMode::Delay)
        }) {
            let c = self.expect_wf_mut().tasks.take_resume_credit(t);
            if c > 0 {
                self.workers[w]
                    .cur_driver
                    .as_mut()
                    .unwrap()
                    .work_credit_permille = c;
            }
        }
    }

    pub(in crate::world) fn suspend_worker_for_preemption(
        &mut self,
        w_idx: usize,
        cur_tid: TaskId,
        cur_t_idx: usize,
        delta: u64,
        now: SimTick,
    ) {
        let w_id = self.workers[w_idx].id;
        let w_name = self.workers[w_idx].name.clone();
        let credit = self.workers[w_idx]
            .cur_driver
            .as_ref()
            .and_then(|d| d.settled_delay())
            .map(|v| v.1);
        self.expect_wf_mut()
            .tasks
            .save_resume_credit(cur_t_idx, credit);
        self.expect_wf_mut()
            .tasks
            .suspend_for_preemption(cur_t_idx, w_id, delta, now);
        self.cleanup_current_job(w_idx, crate::job::JobCondition::Preempted, now);
        self.logs.record(
            now,
            "job_preempted",
            format!(
                "[{cur_tid}] {w_name}({w_id}) 响应高优先级任务并无损挂起（已保留工时 {delta}t）"
            ),
        );
    }
}
