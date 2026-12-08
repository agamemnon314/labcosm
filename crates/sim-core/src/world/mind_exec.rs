use super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::job::ToilCompleteMode;
use crate::job::mind::{PREEMPT_HYSTERESIS, UtilityEvalInput, score_task_utility};
use crate::material::{Inventory, SampleLocation};
use crate::task::{
    FacilityRole, InterruptPolicy, MachineState, PrecedenceKind, SampleFlowSpec, TaskNode,
};
use crate::time::SimTick;

impl World {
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
        }) = self.tasks.find_node(task_id)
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
        let already_started = self
            .tasks
            .find_node(task_id)
            .and_then(TaskNode::started_tick)
            .is_some();
        let mut min_slack: Option<i64> = None;
        for edge in self.tasks.incoming_edges(task_id) {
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
            let Some(pred) = self.tasks.find_node(edge.from) else {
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

    /// Finds the lowest-utility `PreemptResume` worker that would qualify once freed,
    /// without releasing the worker until the caller atomically launches the replacement job.
    pub(in crate::world) fn find_preempt_target<F>(
        &self,
        cand_util: i64,
        qualifies_fn: F,
        now: SimTick,
    ) -> Option<(usize, TaskId, usize, u64)>
    where
        F: Fn(&Self, usize, u16, Option<StationId>) -> bool,
    {
        let mut best: Option<(i64, WorkerId, usize, TaskId, usize, u64)> = None;
        for (w_idx, w) in self.workers.iter().enumerate() {
            let Some(job) = &w.cur_job else {
                continue;
            };
            if !job.kind.supports_preempt_resume()
                || job.lease.tasks.len() > 1
                || w.total_carried_reagents() > 0
                || Inventory::carried_sample_of(&self.samples, w.id).is_some()
            {
                continue;
            }
            let Some(driver) = &w.cur_driver else {
                continue;
            };
            if driver.ended || driver.holding_end_gate {
                continue;
            }
            let Some(cur_tid) = job.task_id else {
                continue;
            };
            let Some(cur_t_idx) = self.tasks.index_of(cur_tid) else {
                continue;
            };
            let TaskNode::Atomic { spec, .. } = self.tasks.get(cur_t_idx) else {
                continue;
            };
            if spec.time.interrupt_policy != InterruptPolicy::PreemptResume {
                continue;
            }
            let cur_util = self.task_utility(cur_tid, 1, now);
            if cand_util <= cur_util.saturating_add(PREEMPT_HYSTERESIS) {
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
            let delta = if driver
                .cur_toil()
                .is_some_and(|t| t.complete_mode == ToilCompleteMode::Delay)
            {
                driver.ticks_spent_this_toil
            } else {
                0
            };
            if best.is_none_or(|(bu, bwid, ..)| (cur_util, w.id) < (bu, bwid)) {
                best = Some((cur_util, w.id, w_idx, cur_tid, cur_t_idx, delta));
            }
        }
        best.map(|(_, _, w_idx, cur_tid, cur_t_idx, delta)| (w_idx, cur_tid, cur_t_idx, delta))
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
        self.tasks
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
