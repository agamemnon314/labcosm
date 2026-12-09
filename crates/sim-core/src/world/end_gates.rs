use super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::job::JobCondition;
use crate::material::Inventory;
use crate::record::{CancellationRecord, CompletionRecord};
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    /// Checks whether a finishing worker job must hold in `HoldingForEndGate` or can finish/expire now.
    /// Returns `Some(penalty_milli)` if the job may finish immediately via `cleanup_current_job_with_penalty`.
    pub(in crate::world) fn try_complete_worker_job(
        &mut self,
        w_idx: usize,
        now: SimTick,
    ) -> Option<i64> {
        let Some(job) = self.workers[w_idx].cur_job.as_ref() else {
            return Some(0);
        };
        if !job.kind.completes_task_on_job_end() && !self.is_return_commit(job.id) {
            return Some(0);
        }
        let Some(task_id) = job.task_id else {
            return Some(0);
        };
        let Some(t_idx) = self.tasks.index_of(task_id) else {
            return Some(0);
        };
        let cancel_req = match self.tasks.get(t_idx) {
            TaskNode::Atomic {
                cancel_requested, ..
            } => *cancel_requested,
            TaskNode::Composite { .. } => false,
        };
        if cancel_req {
            return Some(0);
        }
        match eval_end_gates(&self.tasks, task_id, now) {
            GateOutcome::Open { soft_penalty_milli } => Some(soft_penalty_milli),
            GateOutcome::Wait(_) => {
                let worker_id = self.workers[w_idx].id;
                let job_id = job.id;
                let station_id = job.target_station;
                if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                    driver.holding_end_gate = true;
                }
                self.tasks.mark_holding_end_gate(
                    t_idx,
                    station_id,
                    Some(worker_id),
                    Some(job_id),
                    now,
                );
                self.logs.record(
                    now,
                    "holding_end_gate",
                    format!("[{task_id}] 到达终点但等待 EE/SE 终点门控放行"),
                );
                None
            }
            GateOutcome::HardExpired { predecessor, kind } => {
                self.expire_active_worker_job(w_idx, t_idx, task_id, predecessor, kind, now);
                None
            }
        }
    }

    pub(in crate::world) fn expire_active_worker_job(
        &mut self,
        w_idx: usize,
        t_idx: usize,
        task_id: TaskId,
        predecessor: TaskId,
        kind: crate::task::PrecedenceKind,
        now: SimTick,
    ) {
        self.stop_or_exit(w_idx);
        let worker_id = self.workers[w_idx].id;
        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
            driver.ended = true;
            driver.holding_end_gate = false;
        }
        self.workers[w_idx].cur_driver = None;
        if let Some(mut job) = self.workers[w_idx].cur_job.take() {
            self.discard_route(job.id);
            self.reservations.release_claimed_by(worker_id, job.id);
            self.release_job_reagent_reservations(&mut job);
            for &smp_id in &job.lease.samples {
                Inventory::clear_owner_matching_task(&mut self.samples, smp_id, Some(task_id));
            }
            self.cancellations.push(CancellationRecord {
                task_id: Some(task_id),
                job_id: Some(job.id),
                worker_id: Some(worker_id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving: false,
            });
        }
        self.tasks.mark_expired(t_idx, predecessor, kind, now);
        self.logs.record(
            now,
            "task_expired",
            format!(
                "[{task_id}] 超过 {predecessor} ({}) 时间窗上限而失效",
                kind.short_code()
            ),
        );
    }

    /// Bounded fixed-point sweep so tasks holding for `EE`/`SE` settle on the exact tick
    /// their predecessor starts or completes regardless of entity iteration order.
    pub(in crate::world) fn settle_holding_end_gates(&mut self, now: SimTick) -> bool {
        let mut any_settled = false;
        let max_iters = self.tasks.len().saturating_add(1);
        for _ in 0..max_iters {
            let mut progressed = false;
            struct EndGateCandidate {
                t_idx: usize,
                task_id: TaskId,
                station_id: Option<StationId>,
                worker_id: Option<WorkerId>,
                is_coop: bool,
            }
            let candidates: Vec<EndGateCandidate> = self
                .tasks
                .iter_nodes()
                .enumerate()
                .filter_map(|(idx, node)| match node {
                    TaskNode::Atomic {
                        id,
                        status:
                            TaskStatus::HoldingForEndGate {
                                station_id,
                                worker_id,
                                co_workers,
                                ..
                            },
                        ..
                    } => Some(EndGateCandidate {
                        t_idx: idx,
                        task_id: *id,
                        station_id: *station_id,
                        worker_id: *worker_id,
                        is_coop: !co_workers.is_empty(),
                    }),
                    _ => None,
                })
                .collect();

            for c in candidates {
                let (t_idx, task_id, station_id, worker_id, is_coop) =
                    (c.t_idx, c.task_id, c.station_id, c.worker_id, c.is_coop);
                // Releasing one chamber can settle more than one member of this snapshot.
                if !matches!(
                    self.tasks.get(t_idx).atomic_status(),
                    Some(TaskStatus::HoldingForEndGate { .. })
                ) {
                    continue;
                }
                match eval_end_gates(&self.tasks, task_id, now) {
                    GateOutcome::Wait(_) => {}
                    GateOutcome::HardExpired { predecessor, kind } => {
                        if is_coop {
                            self.expire_coop_gang(t_idx, task_id, predecessor, kind, now);
                        } else {
                            self.expire_holding_candidate(
                                t_idx,
                                task_id,
                                station_id,
                                worker_id,
                                predecessor,
                                kind,
                                now,
                            );
                        }
                        progressed = true;
                        any_settled = true;
                    }
                    GateOutcome::Open { soft_penalty_milli } => {
                        if is_coop {
                            self.complete_coop_gang(t_idx, task_id, soft_penalty_milli, now);
                        } else {
                            self.complete_holding_candidate(
                                t_idx,
                                task_id,
                                station_id,
                                worker_id,
                                soft_penalty_milli,
                                now,
                            );
                        }
                        progressed = true;
                        any_settled = true;
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        any_settled
    }

    #[allow(clippy::too_many_arguments)]
    fn expire_holding_candidate(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        station_id: Option<StationId>,
        worker_id: Option<WorkerId>,
        predecessor: TaskId,
        kind: crate::task::PrecedenceKind,
        now: SimTick,
    ) {
        if let Some(wid) = worker_id
            && let Some(w_idx) = self.worker_idx(wid)
        {
            self.expire_active_worker_job(w_idx, t_idx, task_id, predecessor, kind, now);
        } else if let Some(sid) = station_id
            && let Some(st_idx) = self.station_idx(sid)
        {
            if !self.settle_batch_hold(st_idx, task_id, true, now) {
                self.release_finished_process(st_idx, true);
            }
            self.tasks.mark_expired(t_idx, predecessor, kind, now);
        } else {
            self.unattended_unbound.retain(|r| r.task_id != task_id);
            self.tasks.mark_expired(t_idx, predecessor, kind, now);
        }
    }

    fn complete_holding_candidate(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        station_id: Option<StationId>,
        worker_id: Option<WorkerId>,
        soft_penalty_milli: i64,
        now: SimTick,
    ) {
        if let Some(wid) = worker_id
            && let Some(w_idx) = self.worker_idx(wid)
        {
            self.cleanup_current_job_with_penalty(
                w_idx,
                JobCondition::Succeeded,
                soft_penalty_milli,
                now,
            );
        } else if let Some(sid) = station_id
            && let Some(st_idx) = self.station_idx(sid)
        {
            if !self.settle_batch_hold(st_idx, task_id, false, now) {
                self.accept_finished_process(st_idx, soft_penalty_milli, now);
            }
        } else if let Some(pos) = self
            .unattended_unbound
            .iter()
            .position(|r| r.task_id == task_id)
        {
            let run = self.unattended_unbound.remove(pos);
            self.commit_task_produces(Some(task_id), now);
            self.tasks.mark_completed(
                t_idx,
                WorkerId(0),
                crate::ids::JobId(0),
                soft_penalty_milli,
                now,
            );
            self.completions.push(CompletionRecord {
                job_id: crate::ids::JobId(0),
                task_id: Some(task_id),
                worker_id: WorkerId(0),
                station_id: None,
                start_tick: run.started_tick,
                completed_tick: now,
                walk_ticks: 0,
                duration_ticks: run.total_ticks,
                auto_ticks: run.total_ticks,
            });
        }
    }

    pub(in crate::world) fn accrue_step_tick_costs(&mut self) {
        let mut facility_tasks: Vec<TaskId> = Vec::new();
        let mut labor_tasks: Vec<TaskId> = Vec::new();

        for w in &self.workers {
            if let Some(job) = &w.cur_job
                && let Some(tid) = job.task_id
                && !job.kind.is_safe_return()
            {
                labor_tasks.push(tid);
            }
        }
        for st in &self.stations {
            if let Some(res) = self.reservations.reserved_by(st.id) {
                if let Some(tid) = self.reservation_order(res.claimant) {
                    facility_tasks.push(tid);
                }
            } else if let Some(proc) = &st.autonomous_process {
                facility_tasks.extend(proc.task_ref);
            } else if let Some(batch) = &st.active_batch {
                for m in &batch.members {
                    if !m.released {
                        facility_tasks.extend(m.task_ref);
                    }
                }
            } else {
                for smp_id in Inventory::output_samples_of(&self.samples, st.id) {
                    if let Some(si) = self.sample_idx(smp_id)
                        && let Some(tid) = self.samples[si].task_ref
                    {
                        facility_tasks.push(tid);
                    }
                }
            }
        }

        for tid in facility_tasks {
            self.tasks.accrue_tick_costs(tid, true, false);
        }
        for tid in labor_tasks {
            self.tasks.accrue_tick_costs(tid, false, true);
        }
    }
}
