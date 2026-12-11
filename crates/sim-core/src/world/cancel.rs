use super::{CommandOutcome, RejectReason, World};
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::job::JobCondition;
use crate::material::Inventory;
use crate::record::CancellationRecord;
use crate::task::{CancelStage, SampleFlowSpec, TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn stranded_upstream_output(
        &self,
        t_idx: usize,
    ) -> Option<(StationId, SampleId)> {
        let TaskNode::Atomic { spec, .. } = self.expect_wf().tasks.get(t_idx) else {
            return None;
        };
        let SampleFlowSpec::Single {
            sample_id,
            source_station: Some(src_sid),
            ..
        } = spec.material.sample_flow
        else {
            return None;
        };
        let _ = self.station_idx(src_sid)?;
        if Inventory::output_samples_of(&self.samples, src_sid).contains(&sample_id) {
            Some((src_sid, sample_id))
        } else {
            None
        }
    }

    pub(in crate::world) fn cancel_task(&mut self, task_id: TaskId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(idx) = self.expect_wf().tasks.index_of(task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };

        let TaskNode::Atomic {
            spec,
            status,
            cancel_requested,
            ..
        } = self.expect_wf().tasks.get(idx)
        else {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidTaskGraph {
                    reason: format!("composite task {task_id} must be cancelled via child leaves"),
                },
            };
        };
        let station_opt = self.expect_wf().tasks.get(idx).effective_station();
        let is_sample_task = !matches!(spec.material.sample_flow, SampleFlowSpec::None);
        if *cancel_requested || matches!(status, TaskStatus::Cancelling { .. }) {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            };
        }

        match status.clone() {
            TaskStatus::Completed { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCompleted { task_id },
            },
            TaskStatus::Cancelled { .. } | TaskStatus::Expired { .. } | TaskStatus::Skipped => {
                CommandOutcome::Rejected {
                    reason: RejectReason::TaskAlreadyCancelled { task_id },
                }
            }
            TaskStatus::Cancelling { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            },
            TaskStatus::AutonomousRunning { .. } => self.cancel_autonomous_running(
                idx,
                task_id,
                station_opt.unwrap_or(StationId(0)),
                is_sample_task,
                now,
            ),
            TaskStatus::HoldingForEndGate {
                worker_id: Some(wid),
                job_id: Some(jid),
                co_workers,
                ..
            } => self.cancel_holding_with_worker(idx, task_id, wid, jid, &co_workers, now),
            TaskStatus::HoldingForEndGate { station_id, .. } => {
                self.cancel_holding_end_gate(idx, task_id, station_id, now)
            }
            TaskStatus::AwaitingUnload { .. } => {
                self.expect_wf_mut()
                    .tasks
                    .request_cancel(idx, CancelStage::SafeUnloadAndReturn);
                self.logs.record(
                    now,
                    "cancel_requested",
                    format!("任务 {task_id} 已请求取消：等待人员安全卸载样品并归位"),
                );
                self.arbitrate_work(now);
                CommandOutcome::CancelRequested {
                    task_id,
                    current_tick: now,
                }
            }
            TaskStatus::Pending | TaskStatus::Suspended { .. } => {
                self.cancel_pending_task(idx, task_id, station_opt, now)
            }
            TaskStatus::InProgress {
                worker_id,
                job_id,
                co_workers,
                ..
            } => {
                self.cancel_in_progress_dispatch(idx, task_id, worker_id, job_id, &co_workers, now)
            }
        }
    }

    fn cancel_holding_with_worker(
        &mut self,
        idx: usize,
        task_id: TaskId,
        wid: WorkerId,
        jid: JobId,
        co_workers: &[(WorkerId, JobId)],
        now: SimTick,
    ) -> CommandOutcome {
        if !co_workers.is_empty() {
            return self.cancel_coop_in_progress(idx, task_id, wid, jid, co_workers, now);
        }
        if let Some(w_idx) = self.worker_idx(wid) {
            self.cancel_in_progress_job(idx, w_idx, wid, task_id, jid, now)
        } else {
            CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id: jid },
            }
        }
    }

    fn cancel_in_progress_dispatch(
        &mut self,
        idx: usize,
        task_id: TaskId,
        worker_id: WorkerId,
        job_id: JobId,
        co_workers: &[(WorkerId, JobId)],
        now: SimTick,
    ) -> CommandOutcome {
        if !co_workers.is_empty() {
            return self.cancel_coop_in_progress(idx, task_id, worker_id, job_id, co_workers, now);
        }
        let Some(w_idx) = self.worker_idx(worker_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        };
        if !self.workers[w_idx]
            .cur_job
            .as_ref()
            .is_some_and(|j| j.id == job_id)
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        }
        self.cancel_in_progress_job(idx, w_idx, worker_id, task_id, job_id, now)
    }

    fn cancel_autonomous_running(
        &mut self,
        idx: usize,
        task_id: TaskId,
        station_id: StationId,
        is_sample_task: bool,
        now: crate::time::SimTick,
    ) -> CommandOutcome {
        if !is_sample_task {
            let rem = self
                .station_idx(station_id)
                .and_then(|i| {
                    self.stations[i]
                        .autonomous_process
                        .as_ref()
                        .map(|p| p.ticks_remaining)
                        .or_else(|| {
                            self.stations[i]
                                .active_batch
                                .as_ref()
                                .map(|b| b.ticks_remaining)
                        })
                })
                .unwrap_or(0);
            return CommandOutcome::Rejected {
                reason: RejectReason::AutonomousRunNotInterruptible {
                    task_id,
                    station_id,
                    ticks_remaining: rem,
                },
            };
        }
        self.expect_wf_mut()
            .tasks
            .request_cancel(idx, CancelStage::WaitingAutoFinishForRecovery);
        self.logs.record(
            now,
            "cancel_requested",
            format!(
                "任务 {task_id} 已请求取消：设备将在完成本次运行后强制取样归位（已投试剂不退）"
            ),
        );
        CommandOutcome::CancelRequested {
            task_id,
            current_tick: now,
        }
    }

    fn cancel_holding_end_gate(
        &mut self,
        idx: usize,
        task_id: TaskId,
        station_id: Option<StationId>,
        now: crate::time::SimTick,
    ) -> CommandOutcome {
        self.discard_work_receipt(task_id);
        if station_id.is_some() {
            self.discard_settlement(task_id);
        } else {
            self.expect_wf_mut()
                .unattended_unbound
                .retain(|r| r.task_id != task_id);
        }
        self.expect_wf_mut().tasks.mark_cancelled(idx, now);
        self.cancellations.push(CancellationRecord {
            task_id: Some(task_id),
            job_id: None,
            worker_id: None,
            station_id,
            cancelled_tick: now,
            was_moving: false,
        });
        self.arbitrate_work(now);
        CommandOutcome::Cancelled {
            task_id: Some(task_id),
            job_id: None,
            cancelled_tick: now,
        }
    }

    fn cancel_pending_task(
        &mut self,
        idx: usize,
        task_id: TaskId,
        station_id: Option<StationId>,
        now: crate::time::SimTick,
    ) -> CommandOutcome {
        self.expect_wf_mut().wait_queue.remove_by_task(task_id);
        if let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx) {
            self.wf_bind_sample_task(sample_id, Some(task_id));
            self.expect_wf_mut()
                .tasks
                .request_cancel(idx, CancelStage::SafeUnloadStrandedUpstream);
            self.logs.record(
                now,
                "cancel_requested",
                format!(
                    "下游任务 {task_id} 已请求取消：保留安全卸载并归位 {src_sid} 上的滞留样本 {sample_id}"
                ),
            );
            self.arbitrate_work(now);
            return CommandOutcome::CancelRequested {
                task_id,
                current_tick: now,
            };
        }
        self.expect_wf_mut().tasks.mark_cancelled(idx, now);
        self.cancellations.push(CancellationRecord {
            task_id: Some(task_id),
            job_id: None,
            worker_id: None,
            station_id,
            cancelled_tick: now,
            was_moving: false,
        });
        self.logs.record(
            now,
            "task_cancelled",
            format!("待办任务 {task_id} 已取消（未占用物理资源）"),
        );
        self.arbitrate_work(now);
        CommandOutcome::Cancelled {
            task_id: Some(task_id),
            job_id: None,
            cancelled_tick: now,
        }
    }

    pub(in crate::world) fn cancel_job(&mut self, job_id: JobId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(w_idx) = self
            .workers
            .iter()
            .position(|w| w.cur_job.as_ref().is_some_and(|j| j.id == job_id))
        else {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        };
        let task_id = self.wf_job_task(job_id);
        if let Some(tid) = task_id {
            let has_batch = self.wf_job_leased_tasks(job_id).len() > 1;
            let is_coop = matches!(
                self.expect_wf().tasks.find_node(tid),
                Some(TaskNode::Atomic {
                    status: TaskStatus::InProgress { co_workers, .. }
                        | TaskStatus::HoldingForEndGate { co_workers, .. },
                    ..
                }) if !co_workers.is_empty()
            );
            if has_batch
                || is_coop
                || matches!(
                    self.expect_wf().tasks.find_node(tid),
                    Some(TaskNode::Atomic { spec, .. })
                        if !matches!(spec.material.sample_flow, SampleFlowSpec::None)
                )
            {
                return self.cancel_task(tid);
            }
        }

        let direct = task_id.is_none()
            && self.workers[w_idx]
                .cur_job
                .as_ref()
                .is_some_and(|j| j.kind.is_physical_action() || j.kind.is_batch_load());
        let managed = self
            .wf()
            .map(|wf| wf.job_tasks.keys().copied().collect())
            .unwrap_or_default();
        if !self.finish_direct_group(w_idx, JobCondition::InterruptForced, now, &managed) {
            self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
        }
        if direct {
            self.hold_blocked_direct_return(w_idx);
        }
        if self.has_workflow() {
            self.arbitrate_work(now);
        }
        CommandOutcome::Cancelled {
            task_id,
            job_id: Some(job_id),
            cancelled_tick: now,
        }
    }
}
