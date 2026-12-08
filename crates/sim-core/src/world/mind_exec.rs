use super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::job::mind::{PREEMPT_HYSTERESIS, UNLOAD_UTILITY, UtilityEvalInput, score_task_utility};
use crate::job::{JobCondition, ToilCompleteMode};
use crate::material::{Inventory, SampleLocation};
use crate::task::{
    FacilityRole, InterruptPolicy, MachineState, PrecedenceKind, SampleFlowSpec, TaskNode,
    TaskStatus,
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
        let mut min_slack: Option<i64> = None;
        for edge in self.tasks.incoming_edges(task_id) {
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

    /// Suspends the lowest-utility `PreemptResume` worker when urgent unload or high-utility ready work cannot find an idle worker.
    pub(in crate::world) fn preempt_for_urgent_work(&mut self, now: SimTick) {
        if let Some((unload_pos, unload_st)) = self.find_waiting_unload_needing_worker()
            && self.try_preempt_worker_for(UNLOAD_UTILITY, None, Some(unload_pos), unload_st, now)
        {
            self.dispatch_awaiting_unloads(now);
            return;
        }
        let mut ready_ranked: Vec<(i64, TaskId)> = self
            .tasks
            .ready_set()
            .iter()
            .filter_map(|&tid| {
                let util = self.task_utility(tid, 1, now);
                if util <= PREEMPT_HYSTERESIS {
                    return None;
                }
                Some((util, tid))
            })
            .collect();
        ready_ranked.sort_by_key(|(u, tid)| (std::cmp::Reverse(*u), *tid));

        for (cand_util, cand_tid) in ready_ranked {
            if self.has_idle_qualified_worker_for(cand_tid, now) {
                continue;
            }
            if self.try_preempt_worker_for(cand_util, Some(cand_tid), None, None, now) {
                break;
            }
        }
    }

    fn find_waiting_unload_needing_worker(&self) -> Option<(crate::GridPos, Option<StationId>)> {
        for node in self.tasks.iter_nodes() {
            let TaskNode::Atomic {
                id,
                spec,
                status,
                cancel_requested,
                ..
            } = node
            else {
                continue;
            };
            let SampleFlowSpec::Single {
                sample_id,
                source_station,
                ..
            } = spec.material.sample_flow
            else {
                continue;
            };
            let Some(bound_st) = node.effective_station() else {
                continue;
            };
            if self
                .workers
                .iter()
                .any(|w| w.cur_job.as_ref().and_then(|j| j.task_id) == Some(*id))
            {
                continue;
            }
            let st_id = if matches!(status, TaskStatus::AwaitingUnload { .. }) {
                bound_st
            } else if *cancel_requested && matches!(status, TaskStatus::Cancelling { .. }) {
                if Inventory::output_samples_of(&self.samples, bound_st).contains(&sample_id) {
                    bound_st
                } else if let Some(src) = source_station
                    && Inventory::output_samples_of(&self.samples, src).contains(&sample_id)
                {
                    src
                } else {
                    continue;
                }
            } else {
                continue;
            };
            if Inventory::output_samples_of(&self.samples, st_id).contains(&sample_id)
                && !self.reservations.is_reserved(st_id)
                && let Some(st_idx) = self.station_idx(st_id)
            {
                return Some((self.stations[st_idx].interaction_pos, Some(st_id)));
            }
        }
        None
    }

    fn has_idle_qualified_worker_for(&self, task_id: TaskId, now: SimTick) -> bool {
        let Some(TaskNode::Atomic {
            spec,
            legacy_kind,
            assigned_worker,
            ..
        }) = self.tasks.find_node(task_id)
        else {
            return false;
        };
        if spec.personnel.worker_count == 0 {
            return true;
        }
        self.workers.iter().any(|w| {
            w.cur_job.is_none()
                && assigned_worker.is_none_or(|aw| aw == w.id)
                && self
                    .check_task_preconditions(
                        w.pos,
                        w.skills,
                        w.available_attention_permille(),
                        false,
                        task_id,
                        spec,
                        legacy_kind.as_ref(),
                        now,
                    )
                    .is_ok()
        })
    }

    fn try_preempt_worker_for(
        &mut self,
        cand_util: i64,
        cand_task: Option<TaskId>,
        unload_pos: Option<crate::GridPos>,
        unload_st: Option<StationId>,
        now: SimTick,
    ) -> bool {
        let mut best: Option<(i64, WorkerId, usize, TaskId, usize, u64)> = None;
        for (w_idx, w) in self.workers.iter().enumerate() {
            let Some(job) = &w.cur_job else {
                continue;
            };
            if !job.kind.supports_preempt_resume()
                || !job.batch_tasks.is_empty()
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
            let qualifies = if let Some(pos) = unload_pos {
                let _ = unload_st;
                self.nav.can_reach(w.pos, pos)
            } else if let Some(tid) = cand_task
                && let Some(TaskNode::Atomic {
                    spec: cspec,
                    legacy_kind: cleg,
                    assigned_worker: caw,
                    ..
                }) = self.tasks.find_node(tid)
            {
                caw.is_none_or(|aw| aw == w.id)
                    && self
                        .check_task_preconditions(
                            w.pos,
                            w.skills,
                            freed_avail_att,
                            job.target_station.is_some()
                                && job.target_station == cspec.primary_station_hint(),
                            tid,
                            cspec,
                            cleg.as_ref(),
                            now,
                        )
                        .is_ok()
            } else {
                false
            };
            if !qualifies {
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
        let Some((_, w_id, w_idx, cur_tid, cur_t_idx, delta)) = best else {
            return false;
        };
        let w_name = self.workers[w_idx].name.clone();
        self.tasks.suspend_for_preemption(cur_t_idx, delta);
        self.cleanup_current_job(w_idx, JobCondition::Preempted, now);
        self.logs.record(
            now,
            "job_preempted",
            format!(
                "[{cur_tid}] {w_name}({w_id}) 响应高优先级任务并无损挂起（已保留工时 {delta}t）"
            ),
        );
        true
    }
}
