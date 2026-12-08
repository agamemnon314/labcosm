use super::{CommandOutcome, RejectReason, World};
use crate::ids::{JobId, SampleId, StationId, TaskId};
use crate::job::JobCondition;
use crate::material::Inventory;
use crate::record::CancellationRecord;
use crate::task::{CancelStage, TaskKind, TaskStatus};

impl World {
    pub(in crate::world) fn stranded_upstream_output(
        &self,
        t_idx: usize,
    ) -> Option<(StationId, SampleId)> {
        let TaskKind::SampleProcess {
            sample_id,
            source_station: Some(src_sid),
            ..
        } = self.tasks.get(t_idx).kind
        else {
            return None;
        };
        let _ = self.station_idx(src_sid)?;
        if Inventory::output_sample_of(&self.samples, src_sid) == Some(sample_id) {
            Some((src_sid, sample_id))
        } else {
            None
        }
    }

    pub(in crate::world) fn cancel_task(&mut self, task_id: TaskId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(idx) = self.tasks.index_of(task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };

        let station_id = self.tasks.get(idx).station_id;
        let is_sample_task = matches!(self.tasks.get(idx).kind, TaskKind::SampleProcess { .. });
        if self.tasks.get(idx).cancel_requested
            || matches!(self.tasks.get(idx).status, TaskStatus::Cancelling { .. })
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            };
        }

        match self.tasks.get(idx).status.clone() {
            TaskStatus::Completed { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCompleted { task_id },
            },
            TaskStatus::Cancelled { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelled { task_id },
            },
            TaskStatus::Cancelling { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            },
            TaskStatus::AutonomousRunning { .. } => {
                self.cancel_autonomous_running(idx, task_id, station_id, is_sample_task, now)
            }
            TaskStatus::AwaitingUnload { .. } => {
                self.tasks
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
            TaskStatus::Pending => self.cancel_pending_task(idx, task_id, station_id, now),
            TaskStatus::InProgress {
                worker_id, job_id, ..
            } => {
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
        }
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
                .and_then(|i| self.stations[i].autonomous_process.as_ref())
                .map_or(0, |p| p.ticks_remaining);
            return CommandOutcome::Rejected {
                reason: RejectReason::AutonomousRunNotInterruptible {
                    task_id,
                    station_id,
                    ticks_remaining: rem,
                },
            };
        }
        // S8/S9 safe-return cancellation during non-interruptible device run
        self.tasks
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

    fn cancel_pending_task(
        &mut self,
        idx: usize,
        task_id: TaskId,
        station_id: StationId,
        now: crate::time::SimTick,
    ) -> CommandOutcome {
        self.wait_queue.remove_by_task(task_id);
        if let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx) {
            Inventory::bind_owner(&mut self.samples, sample_id, task_id);
            self.tasks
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
        self.tasks.mark_cancelled(idx, now);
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
        if let Some(task_id) = self.workers[w_idx].cur_job.as_ref().and_then(|j| j.task_id)
            && self
                .tasks
                .iter()
                .any(|t| t.id == task_id && matches!(t.kind, TaskKind::SampleProcess { .. }))
        {
            return self.cancel_task(task_id);
        }

        let task_id = self.workers[w_idx].cur_job.as_ref().and_then(|j| j.task_id);
        self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
        self.arbitrate_work(now);
        CommandOutcome::Cancelled {
            task_id,
            job_id: Some(job_id),
            cancelled_tick: now,
        }
    }
}
