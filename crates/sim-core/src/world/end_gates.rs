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
        if !job.kind.completes_task_on_job_end()
            || job.kind.is_unload_return()
            || self.is_return_commit(job.id)
        {
            return Some(0);
        }
        let manual = job.kind.supports_preempt_resume();
        let job_id = job.id;
        let station_id = job.target_station;
        let Some(task_id) = self.wf_job_task(job_id) else {
            return Some(0);
        };
        let Some(t_idx) = self.expect_wf().tasks.index_of(task_id) else {
            return Some(0);
        };
        let cancel_req = match self.expect_wf().tasks.get(t_idx) {
            TaskNode::Atomic {
                cancel_requested, ..
            } => *cancel_requested,
            TaskNode::Composite { .. } => false,
        };
        if cancel_req {
            return Some(0);
        }
        if manual {
            self.finish_worker_effect(w_idx, now);
        }
        match eval_end_gates(&self.expect_wf().tasks, task_id, now) {
            GateOutcome::Open { soft_penalty_milli } => Some(soft_penalty_milli),
            GateOutcome::Wait(_) if manual && !self.needs_end_watch(task_id) => {
                self.release_to_confirmation(t_idx, task_id, w_idx, now);
                None
            }
            GateOutcome::Wait(_) => {
                let worker_id = self.workers[w_idx].id;
                self.wf_set_job_holding_end_gate(job_id, true);
                self.expect_wf_mut().tasks.mark_holding_end_gate(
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
        }
        self.workers[w_idx].cur_driver = None;
        if let Some(mut job) = self.workers[w_idx].cur_job.take() {
            self.discard_route(job.id);
            self.reservations.release_claimed_by(worker_id, job.id);
            self.release_job_reagent_reservations(&mut job);
            for &smp_id in &job.lease.samples {
                if let Some(si) = self.sample_idx(smp_id)
                    && self.samples[si].claim == Some(crate::MaterialClaim::Job(job.id))
                {
                    Inventory::release_claim(&mut self.samples[si]);
                }
                self.wf_clear_sample_task_matching(smp_id, Some(task_id));
            }
            self.wf_unbind_job(job.id);
            self.cancellations.push(CancellationRecord {
                task_id: Some(task_id),
                job_id: Some(job.id),
                worker_id: Some(worker_id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving: false,
            });
        }
        self.expect_wf_mut()
            .tasks
            .mark_expired(t_idx, predecessor, kind, now);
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
        let max_iters = self.expect_wf().tasks.len().saturating_add(1);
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
                .expect_wf()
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
                    self.expect_wf().tasks.get(t_idx).atomic_status(),
                    Some(TaskStatus::HoldingForEndGate { .. })
                ) {
                    continue;
                }
                match eval_end_gates(&self.expect_wf().tasks, task_id, now) {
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
        self.discard_work_receipt(task_id);
        if let Some(wid) = worker_id
            && let Some(w_idx) = self.worker_idx(wid)
        {
            self.expire_active_worker_job(w_idx, t_idx, task_id, predecessor, kind, now);
        } else if station_id.is_some() {
            self.discard_settlement(task_id);
            self.expect_wf_mut()
                .tasks
                .mark_expired(t_idx, predecessor, kind, now);
        } else {
            self.expect_wf_mut()
                .unattended_unbound
                .retain(|r| r.task_id != task_id);
            self.expect_wf_mut()
                .tasks
                .mark_expired(t_idx, predecessor, kind, now);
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
        if self.confirm_finished_work(t_idx, task_id, soft_penalty_milli, now) {
            return;
        }
        if let Some(wid) = worker_id
            && let Some(w_idx) = self.worker_idx(wid)
        {
            self.cleanup_current_job_with_penalty(
                w_idx,
                JobCondition::Succeeded,
                soft_penalty_milli,
                now,
            );
        } else if station_id.is_some() {
            self.close_settlement(task_id, soft_penalty_milli, now);
        } else if let Some(pos) = self
            .expect_wf()
            .unattended_unbound
            .iter()
            .position(|r| r.task_id == task_id)
        {
            let run = self.expect_wf_mut().unattended_unbound.remove(pos);

            self.expect_wf_mut().tasks.mark_completed(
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
                && let Some(tid) = self.wf_job_task(job.id)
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
                facility_tasks.extend(self.wf_process_task(proc.id));
            } else if let Some(batch) = &st.active_batch {
                for (idx, m) in batch.members.iter().enumerate() {
                    if !m.released {
                        facility_tasks
                            .extend(self.wf_batch_member_task(batch.id, batch.member_ordinal(idx)));
                    }
                }
            } else {
                for smp_id in Inventory::output_samples_of(&self.samples, st.id) {
                    if let Some(tid) = self.wf_sample_task(smp_id) {
                        facility_tasks.push(tid);
                    }
                }
            }
        }

        let tasks = &mut self.expect_wf_mut().tasks;
        for tid in facility_tasks {
            tasks.accrue_tick_costs(tid, true, false);
        }
        for tid in labor_tasks {
            tasks.accrue_tick_costs(tid, false, true);
        }
    }
}
