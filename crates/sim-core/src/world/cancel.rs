use super::{CommandOutcome, RejectReason, World};
use crate::ids::{JobDefId, JobId, SampleId, StationId, TaskId};
use crate::job::{
    JOB_DEF_SAFE_RETURN, JOB_DEF_SAMPLE_UNLOAD_RETURN, Job, JobCondition, JobDriver,
    TOIL_GOTO_HOME_SLOT, TOIL_GOTO_REAGENT, TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, Toil,
    ToilAction, ToilCompleteMode,
};
use crate::record::{CancellationRecord, SimLogEntry};
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn stranded_upstream_output(
        &self,
        t_idx: usize,
    ) -> Option<(StationId, SampleId)> {
        let TaskKind::SampleProcess {
            sample_id,
            source_station: Some(src_sid),
            ..
        } = self.tasks[t_idx].kind
        else {
            return None;
        };
        let si = self.station_idx(src_sid)?;
        if self.stations[si].output_sample == Some(sample_id) {
            Some((src_sid, sample_id))
        } else {
            None
        }
    }

    pub(in crate::world) fn cancel_task(&mut self, task_id: TaskId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(idx) = self.tasks.iter().position(|t| t.id == task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };

        let station_id = self.tasks[idx].station_id;
        let is_sample_task = matches!(self.tasks[idx].kind, TaskKind::SampleProcess { .. });
        if self.tasks[idx].cancel_requested
            || matches!(self.tasks[idx].status, TaskStatus::Cancelling { .. })
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            };
        }

        match self.tasks[idx].status.clone() {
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
                self.tasks[idx].cancel_requested = true;
                self.tasks[idx].status = TaskStatus::Cancelling {
                    stage: "等待设备完成并安全回收样品".to_owned(),
                };
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "cancel_requested".to_owned(),
                    message: format!("任务 {task_id} 已请求取消：设备将在完成本次运行后强制取样归位（已投试剂不退）"),
                });
                CommandOutcome::CancelRequested {
                    task_id,
                    current_tick: now,
                }
            }
            TaskStatus::AwaitingUnload { .. } => {
                self.tasks[idx].cancel_requested = true;
                self.tasks[idx].status = TaskStatus::Cancelling {
                    stage: "安全卸载并归位样品".to_owned(),
                };
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "cancel_requested".to_owned(),
                    message: format!("任务 {task_id} 已请求取消：等待人员安全卸载样品并归位"),
                });
                self.arbitrate_work(now);
                CommandOutcome::CancelRequested {
                    task_id,
                    current_tick: now,
                }
            }
            TaskStatus::Pending => {
                self.wait_queue.retain(|r| r.task_id != task_id);
                if let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx) {
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].owner_task = Some(task_id);
                    }
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "安全卸载上游滞留样品并归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!(
                            "下游任务 {task_id} 已请求取消：保留安全卸载并归位 {src_sid} 上的滞留样本 {sample_id}"
                        ),
                    });
                    self.arbitrate_work(now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }
                self.tasks[idx].status = TaskStatus::Cancelled {
                    cancelled_tick: now,
                };
                self.cancellations.push(CancellationRecord {
                    task_id: Some(task_id),
                    job_id: None,
                    worker_id: None,
                    station_id,
                    cancelled_tick: now,
                    was_moving: false,
                });
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "task_cancelled".to_owned(),
                    message: format!("待办任务 {task_id} 已取消（未占用物理资源）"),
                });
                self.arbitrate_work(now);
                CommandOutcome::Cancelled {
                    task_id: Some(task_id),
                    job_id: None,
                    cancelled_tick: now,
                }
            }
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

                // For physical SampleLoad/SampleUnload jobs: check if worker is already holding material
                let is_unload = self.workers[w_idx]
                    .cur_job
                    .as_ref()
                    .is_some_and(|j| j.def_id.0 == JOB_DEF_SAMPLE_UNLOAD_RETURN);
                if is_unload {
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "正在卸载/送回样品归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!("任务 {task_id} 已请求取消：完成样品送回存储位后终结"),
                    });
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }

                let carrying_any = self.workers[w_idx].carried_sample.is_some()
                    || self.workers[w_idx].carried_reagent > 0;
                if is_sample_task && carrying_any {
                    self.begin_safe_return_from_load(idx, w_idx, now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }
                if is_sample_task
                    && !carrying_any
                    && let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx)
                {
                    if let Some(old_job) = self.workers[w_idx].cur_job.take() {
                        self.workers[w_idx].pather.stop_dead();
                        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                            driver.ended = true;
                        }
                        self.workers[w_idx].cur_driver = None;
                        self.reservations.release_claimed_by(worker_id, old_job.id);
                        if old_job.reagent_reserved > 0
                            && let Some(reag) = self.reagent.as_mut()
                        {
                            reag.try_release_reservation(old_job.reagent_reserved)
                                .expect("valid reagent reservation on pre-pickup cancel");
                        }
                    }
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].owner_task = Some(task_id);
                    }
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "安全卸载上游滞留样品并归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!(
                            "下游任务 {task_id} 已于取样前取消：释放目标工位并将卸载归位 {src_sid} 上的 {sample_id}"
                        ),
                    });
                    self.arbitrate_work(now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }

                self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
                self.arbitrate_work(now);
                CommandOutcome::Cancelled {
                    task_id: Some(task_id),
                    job_id: Some(job_id),
                    cancelled_tick: now,
                }
            }
        }
    }

    pub(in crate::world) fn begin_safe_return_from_load(
        &mut self,
        t_idx: usize,
        w_idx: usize,
        now: SimTick,
    ) {
        let task_id = self.tasks[t_idx].id;
        let station_id = self.tasks[t_idx].station_id;
        let worker_id = self.workers[w_idx].id;

        if let Some(old_job) = self.workers[w_idx].cur_job.take() {
            self.workers[w_idx].pather.stop_dead();
            if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                driver.ended = true;
            }
            self.workers[w_idx].cur_driver = None;
            // Release station reservation immediately since sample wasn't loaded yet!
            self.reservations.release_claimed_by(worker_id, old_job.id);
            if old_job.reagent_reserved > 0
                && let Some(reag) = self.reagent.as_mut()
            {
                reag.try_release_reservation(old_job.reagent_reserved)
                    .expect("valid reagent reservation on safe return");
            }
        }

        self.tasks[t_idx].cancel_requested = true;
        self.tasks[t_idx].status = TaskStatus::Cancelling {
            stage: "安全退回手中样品/试剂".to_owned(),
        };

        let has_stranded_upstream = self.stranded_upstream_output(t_idx).is_some();
        if self.workers[w_idx].carried_sample.is_none() && !has_stranded_upstream {
            for smp in &mut self.samples {
                if smp.owner_task == Some(task_id) {
                    smp.owner_task = None;
                }
            }
        }

        let mut toils = Vec::new();
        if let Some(smp_id) = self.workers[w_idx].carried_sample
            && let Some(s_idx) = self.sample_idx(smp_id)
        {
            let home_slot = self.samples[s_idx].home_slot;
            if let Some(sl_idx) = self.slot_idx(home_slot) {
                let home_pos = self.storage_slots[sl_idx].interaction_pos;
                toils.push(Toil {
                    debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
                    complete_mode: ToilCompleteMode::PatherArrival,
                    default_duration: 0,
                    target_station: station_id,
                    target_pos: Some(home_pos),
                    action: ToilAction::None,
                });
                toils.push(Toil {
                    debug_name: TOIL_PLACE_SAMPLE.to_owned(),
                    complete_mode: ToilCompleteMode::Instant,
                    default_duration: 0,
                    target_station: station_id,
                    target_pos: Some(home_pos),
                    action: ToilAction::PlaceSampleHome {
                        sample_id: smp_id,
                        slot_id: home_slot,
                    },
                });
            }
        }
        let carried_reag = self.workers[w_idx].carried_reagent;
        if carried_reag > 0
            && let Some(reag) = &self.reagent
        {
            let r_pos = reag.interaction_pos;
            toils.push(Toil {
                debug_name: TOIL_GOTO_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_RETURN_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::ReturnReagent {
                    amount: carried_reag,
                },
            });
        }

        let job_id = self.ids.alloc_job_id();
        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAFE_RETURN.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: 0,
            start_tick: now,
            sample_id: self.workers[w_idx].carried_sample,
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "cancel_requested".to_owned(),
            message: format!(
                "任务 {task_id} 已请求取消：设备已释放，{worker_id} 正在安全退回携带物料"
            ),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
            self.arbitrate_work(now);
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
