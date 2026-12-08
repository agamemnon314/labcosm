pub(super) mod claim;
pub(super) mod grant;
pub(super) mod refresh;
mod unified;
mod unified_collect;
pub(super) mod unload;

use super::{UnattendedUnboundRun, World};
use crate::ids::{JobId, SkillMask, TaskId, WorkerId};
use crate::station::AutonomousProcess;
use crate::task::precedence::{GateOutcome, eval_resume_gates, eval_start_gates};
use crate::task::{TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        self.sweep_expired_pending_tasks(now);
        self.tasks.refresh_ready_set(now);
        let mut granted = self.grant_station_requests(now);
        self.dispatch_cancelling_unloads(now);
        self.dispatch_unattended_tasks(now);
        granted.extend(self.dispatch_unified_candidates(now));
        let added = self.refresh_worker_requests(now);
        if added {
            granted.extend(self.grant_station_requests(now));
        }
        self.tasks.refresh_ready_set(now);
        granted
    }

    pub(in crate::world) fn sweep_expired_pending_tasks(&mut self, now: SimTick) {
        let expired: Vec<(usize, TaskId, TaskId, crate::task::PrecedenceKind)> = self
            .tasks
            .iter_nodes()
            .enumerate()
            .filter_map(|(idx, node)| match node {
                TaskNode::Atomic {
                    id,
                    spec,
                    status: TaskStatus::Pending,
                    ..
                } => {
                    let _ = spec;
                    match eval_start_gates(&self.tasks, *id, now) {
                        GateOutcome::HardExpired { predecessor, kind } => {
                            Some((idx, *id, predecessor, kind))
                        }
                        _ => None,
                    }
                }
                TaskNode::Atomic {
                    id,
                    spec,
                    status: TaskStatus::Suspended { .. },
                    work_progress_ticks,
                    ..
                } => {
                    let rem = spec
                        .time
                        .work_ticks
                        .saturating_sub(*work_progress_ticks)
                        .saturating_add(spec.time.auto_ticks)
                        .max(1);
                    match eval_resume_gates(&self.tasks, *id, rem, now) {
                        GateOutcome::HardExpired { predecessor, kind } => {
                            Some((idx, *id, predecessor, kind))
                        }
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        for (idx, task_id, predecessor, kind) in expired {
            self.wait_queue.remove_by_task(task_id);
            self.tasks.mark_expired(idx, predecessor, kind, now);
            self.logs.record(
                now,
                "task_expired",
                format!(
                    "[{task_id}] 超过 {predecessor} ({}) 时间窗上限而失效",
                    kind.short_code()
                ),
            );
        }
    }

    fn dispatch_unattended_tasks(&mut self, now: SimTick) {
        let candidates: Vec<(usize, TaskId)> = self
            .tasks
            .iter_nodes()
            .enumerate()
            .filter_map(|(idx, node)| match node {
                TaskNode::Atomic {
                    id,
                    spec,
                    auto_claim: true,
                    status: TaskStatus::Pending,
                    ..
                } if spec.personnel.worker_count == 0
                    && !spec
                        .primary_station_hint()
                        .is_some_and(|sid| self.is_batch_station(sid)) =>
                {
                    Some((idx, *id))
                }
                _ => None,
            })
            .collect();

        for (t_idx, task_id) in candidates {
            self.start_unattended_candidate(t_idx, task_id, now);
        }
    }

    fn start_unattended_candidate(&mut self, t_idx: usize, task_id: TaskId, now: SimTick) {
        let (spec, legacy_kind) = match self.tasks.get(t_idx) {
            TaskNode::Atomic {
                spec, legacy_kind, ..
            } => (spec.clone(), legacy_kind.clone()),
            TaskNode::Composite { .. } => return,
        };
        let probe_pos = self.workers[0].pos;
        let Ok((resolved_station, _)) = self.check_task_preconditions(
            probe_pos,
            SkillMask::NONE,
            1000,
            false,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            now,
        ) else {
            return;
        };
        for item in &spec.material.consumes {
            if item.amount == 0 {
                continue;
            }
            let ledger = self
                .reagents
                .get_mut(&item.reagent_id)
                .expect("verified unattended reagent");
            let unit_cost = ledger.unit_cost_milli;
            ledger
                .try_consume_direct(item.amount)
                .expect("verified direct consume");
            self.tasks
                .record_material_cost(task_id, i64::from(item.amount).saturating_mul(unit_cost));
        }
        let total_ticks = spec.nominal_min_duration();
        let expected_end = SimTick(now.0.saturating_add(total_ticks));
        self.tasks.mark_autonomous(
            t_idx,
            WorkerId(0),
            JobId(0),
            resolved_station,
            now,
            expected_end,
        );
        if let Some(sid) = resolved_station
            && let Some(st_idx) = self.station_idx(sid)
        {
            let st_name = self.stations[st_idx].name.clone();
            self.stations[st_idx].autonomous_process = Some(AutonomousProcess {
                task_id,
                started_by: WorkerId(0),
                setup_job_id: JobId(0),
                task_start_tick: now,
                auto_start_tick: now,
                walk_ticks: 0,
                setup_ticks: 0,
                ticks_spent: 0,
                ticks_remaining: total_ticks,
                total_auto_ticks: total_ticks,
                sample_id: None,
                holding_end_gate: false,
            });
            self.logs.record(
                now,
                "unattended_start",
                format!("[{task_id}] 无人值守任务于 {st_name} 自动启动（{total_ticks}t）"),
            );
        } else {
            self.unattended_unbound.push(UnattendedUnboundRun {
                task_id,
                started_tick: now,
                ticks_remaining: total_ticks,
                total_ticks,
            });
            self.logs.record(
                now,
                "unattended_start",
                format!("[{task_id}] 独立计时任务启动（{total_ticks}t）"),
            );
        }
    }
}
