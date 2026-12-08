pub(super) mod claim;
pub(super) mod grant;
pub(super) mod refresh;
pub(super) mod unload;

use super::{UnattendedUnboundRun, World};
use crate::ids::{JobId, SkillMask, TaskId, WorkerId};
use crate::station::AutonomousProcess;
use crate::task::precedence::{GateOutcome, eval_start_gates};
use crate::task::{FacilityTarget, TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        self.sweep_expired_pending_tasks(now);
        self.tasks.refresh_ready_set(now);
        let mut granted = self.grant_station_requests(now);
        self.dispatch_awaiting_unloads(now);
        self.preempt_for_urgent_work(now);
        self.tasks.refresh_ready_set(now);
        granted.extend(self.dispatch_batch_stations(now));
        self.dispatch_unattended_tasks(now);
        let added = self.refresh_worker_requests(now);
        if added {
            granted.extend(self.grant_station_requests(now));
        }
        granted.extend(self.dispatch_unbound_tasks(now));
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
                    status: TaskStatus::Pending,
                    ..
                } => match eval_start_gates(&self.tasks, *id, now) {
                    GateOutcome::HardExpired { predecessor, kind } => {
                        Some((idx, *id, predecessor, kind))
                    }
                    _ => None,
                },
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

    fn dispatch_unbound_tasks(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut launched = Vec::new();
        let mut candidates: Vec<(i64, TaskId, usize)> = self
            .tasks
            .ready_set()
            .iter()
            .filter_map(|&id| {
                let idx = self.tasks.index_of(id)?;
                match self.tasks.get(idx) {
                    TaskNode::Atomic {
                        spec,
                        auto_claim: true,
                        status: TaskStatus::Pending,
                        ..
                    } if spec.personnel.worker_count > 0
                        && matches!(spec.facility.target, FacilityTarget::Unbound { .. }) =>
                    {
                        Some((self.task_utility(id, 1, now), id, idx))
                    }
                    _ => None,
                }
            })
            .collect();
        candidates.sort_by_key(|(util, tid, _)| (std::cmp::Reverse(*util), *tid));

        for (_, task_id, t_idx) in candidates {
            let (spec, legacy_kind, assigned_worker, work_progress_ticks) =
                match self.tasks.get(t_idx) {
                    TaskNode::Atomic {
                        spec,
                        legacy_kind,
                        assigned_worker,
                        work_progress_ticks,
                        ..
                    } => (
                        spec.clone(),
                        legacy_kind.clone(),
                        *assigned_worker,
                        *work_progress_ticks,
                    ),
                    TaskNode::Composite { .. } => continue,
                };
            let work_pos = match spec.facility.target {
                FacilityTarget::Unbound { work_pos } => work_pos,
                _ => continue,
            };
            let Some((drafted, w_id, w_idx, soft_penalty)) = self.pick_unbound_worker(
                task_id,
                &spec,
                legacy_kind.as_ref(),
                assigned_worker,
                work_pos,
                now,
            ) else {
                continue;
            };
            if drafted {
                self.wait_queue.remove_by_worker(w_id);
            }
            let remaining_ticks = spec
                .time
                .work_ticks
                .saturating_sub(work_progress_ticks)
                .max(1);
            let (job_id, _) = super::jobs::unbound_work::launch(
                self,
                w_idx,
                task_id,
                work_pos,
                remaining_ticks,
                now,
            );
            self.tasks
                .mark_in_progress(t_idx, w_id, job_id, None, soft_penalty, now);
            launched.push((task_id, job_id));
        }
        launched
    }

    fn pick_unbound_worker(
        &mut self,
        task_id: TaskId,
        spec: &crate::task::AtomicTaskSpec,
        legacy_kind: Option<&crate::task::TaskKind>,
        assigned_worker: Option<WorkerId>,
        work_pos: Option<crate::GridPos>,
        now: SimTick,
    ) -> Option<(bool, WorkerId, usize, i64)> {
        let mut eligible: Vec<(bool, u64, WorkerId, usize, i64)> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some() {
                continue;
            }
            if let Some(aw) = assigned_worker
                && aw != w.id
            {
                continue;
            }
            let wait_req = self.wait_queue.iter().find(|r| r.worker_id == w.id);
            if let Some(req) = wait_req
                && !self.station_is_busy(req.station_id)
            {
                continue;
            }
            let Ok((_, soft_penalty)) = self.check_task_preconditions(
                w.pos,
                w.skills,
                w.available_attention_permille(),
                false,
                task_id,
                spec,
                legacy_kind,
                now,
            ) else {
                continue;
            };
            let dist = work_pos.map_or(0, |dest| {
                self.nav
                    .find_path(&mut self.path_ws.0, w.pos, dest)
                    .map_or(u64::MAX, |p| p.len() as u64)
            });
            if dist == u64::MAX {
                continue;
            }
            eligible.push((wait_req.is_some(), dist, w.id, w_idx, soft_penalty));
        }
        eligible.sort_by_key(|(in_wait, dist, wid, _, _)| (*in_wait, *dist, *wid));
        eligible
            .first()
            .map(|&(in_wait, _, wid, w_idx, soft_penalty)| (in_wait, wid, w_idx, soft_penalty))
    }
}
