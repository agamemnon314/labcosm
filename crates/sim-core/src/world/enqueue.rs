use super::{CommandOutcome, RejectReason, World};
use crate::ids::{RequestId, SampleId, StationId, TaskId, WorkerId};
use crate::material::FollowupStep;
use crate::record::SimLogEntry;
use crate::reservation::WaitRequest;
use crate::station::StationOccupancy;
use crate::task::{TaskKind, TaskRecord, TaskStatus};

impl World {
    pub(in crate::world) fn enqueue_assigned_manual_check(
        &mut self,
        station_id: StationId,
        assigned_worker: Option<WorkerId>,
        duration_ticks: Option<u64>,
        auto_dispatch: bool,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let duration = duration_ticks.unwrap_or(self.stations[st_idx].default_check_duration_ticks);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        let st_name = self.stations[st_idx].name.clone();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::ManualCheck {
                duration_ticks: duration,
            },
            assigned_worker,
            auto_claim: auto_dispatch,
            status: TaskStatus::Pending,
            created_tick: now,
            cancel_requested: false,
            parent_task_id: None,
        });
        let assign_tag = assigned_worker.map_or_else(String::new, |w| format!(" · 指派 {w}"));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增待办 {task_id}（人工检查 {st_name}，时长 {duration} ticks{assign_tag}）"
            ),
        });

        let started_job_id = if auto_dispatch {
            self.arbitrate_work(now)
                .into_iter()
                .find(|(tid, _)| *tid == task_id)
                .map(|(_, jid)| jid)
        } else {
            None
        };
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    pub(in crate::world) fn enqueue_autonomous_self_check(
        &mut self,
        station_id: StationId,
        setup_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        assigned_worker: Option<WorkerId>,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let setup = setup_ticks.unwrap_or(self.stations[st_idx].default_auto_setup_ticks);
        if setup == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: setup,
                },
            };
        }
        let auto = auto_ticks.unwrap_or(self.stations[st_idx].default_auto_run_ticks);
        if auto == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: auto,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::AutonomousSelfCheck {
                setup_ticks: setup,
                auto_ticks: auto,
            },
            assigned_worker,
            auto_claim: true,
            status: TaskStatus::Pending,
            created_tick: now,
            cancel_requested: false,
            parent_task_id: None,
        });
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!("新增待办 {task_id}（设备自动自检：人工 {setup}t + 自动 {auto}t）"),
        });

        let started_job_id = self
            .arbitrate_work(now)
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn enqueue_sample_process(
        &mut self,
        station_id: StationId,
        sample_id: SampleId,
        load_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        unload_ticks: Option<u64>,
        reagent_cost: u32,
        assigned_worker: Option<WorkerId>,
        followup: Option<FollowupStep>,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if self.sample_idx(sample_id).is_none() {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownSample { sample_id },
            };
        }
        if reagent_cost > 0 && self.reagent.is_none() {
            return CommandOutcome::Rejected {
                reason: RejectReason::NoReagentLedger,
            };
        }
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let load = load_ticks.unwrap_or(self.stations[st_idx].default_auto_setup_ticks);
        let auto = auto_ticks.unwrap_or(self.stations[st_idx].default_auto_run_ticks);
        let unload = unload_ticks.unwrap_or(1);
        if load == 0 || auto == 0 || unload == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration { duration_ticks: 0 },
            };
        }
        if let Some(f) = &followup {
            if self.station_idx(f.station_id).is_none() {
                return CommandOutcome::Rejected {
                    reason: RejectReason::UnknownStation {
                        station_id: f.station_id,
                    },
                };
            }
            if f.load_ticks == 0 || f.auto_ticks == 0 || f.unload_ticks == 0 {
                return CommandOutcome::Rejected {
                    reason: RejectReason::InvalidDuration { duration_ticks: 0 },
                };
            }
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::SampleProcess {
                sample_id,
                load_ticks: load,
                auto_ticks: auto,
                unload_ticks: unload,
                reagent_cost,
                source_station: None,
                followup,
            },
            assigned_worker,
            auto_claim: true,
            status: TaskStatus::Pending,
            created_tick: now,
            cancel_requested: false,
            parent_task_id: None,
        });
        let reag_desc = if reagent_cost > 0 {
            format!(" · 耗试剂 {reagent_cost}")
        } else {
            String::new()
        };
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增样本任务 {task_id}（{sample_id} -> {station_id}：上机 {load}t + 自动 {auto}t + 卸载 {unload}t{reag_desc}）"
            ),
        });

        let started_job_id = self
            .arbitrate_work(now)
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    pub(in crate::world) fn restock_reagent(&mut self, amount: u32) -> CommandOutcome {
        if amount == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let Some(reag) = self.reagent.as_mut() else {
            return CommandOutcome::Rejected {
                reason: RejectReason::NoReagentLedger,
            };
        };
        if let Err(err) = reag.try_restock(amount) {
            let _ = err;
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let in_stock = reag.in_stock;
        let reservable = reag.reservable();
        let name = reag.name.clone();
        let now = self.clock.ticks_game;
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "reagent_restock".to_owned(),
            message: format!(
                "试剂补货 +{amount} 份 {name}（在库 {in_stock}，可预约 {reservable}）"
            ),
        });
        self.arbitrate_work(now);
        CommandOutcome::ReagentRestocked {
            amount,
            in_stock,
            reservable,
        }
    }

    pub(in crate::world) fn request_task(
        &mut self,
        worker_id: WorkerId,
        task_id: TaskId,
    ) -> CommandOutcome {
        let Some(w_idx) = self.worker_idx(worker_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id },
            };
        };
        if let Some(active) = &self.workers[w_idx].cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(existing) = self.wait_queue.iter().find(|r| r.worker_id == worker_id) {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerAlreadyWaiting {
                    worker_id,
                    existing_request_id: existing.id,
                },
            };
        }
        let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };
        if !matches!(self.tasks[t_idx].status, TaskStatus::Pending) {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskNotPending { task_id },
            };
        }
        if let Some(assigned) = self.tasks[t_idx].assigned_worker
            && assigned != worker_id
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAssignedToOtherWorker {
                    task_id,
                    assigned_worker: assigned,
                },
            };
        }

        let station_id = self.tasks[t_idx].station_id;
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        let worker_pos = self.workers[w_idx].pos;
        let st_inter = self.stations[st_idx].interaction_pos;
        if !self.nav.can_reach(worker_pos, st_inter) {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos: st_inter,
                },
            };
        }

        let now = self.clock.ticks_game;
        let request_id = self.ids.alloc_request_id();
        self.wait_queue.push(WaitRequest {
            id: request_id,
            worker_id,
            task_id,
            station_id,
            submitted_tick: now,
        });
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "request_submitted".to_owned(),
            message: format!("{worker_id} 提交任务申请 {request_id} -> {task_id}"),
        });

        let granted = self.grant_station_requests(now);
        let granted_job_id = granted
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::RequestSubmitted {
            request_id,
            granted_job_id,
        }
    }

    pub(in crate::world) fn cancel_wait_request(
        &mut self,
        request_id: RequestId,
    ) -> CommandOutcome {
        let Some(pos) = self.wait_queue.iter().position(|r| r.id == request_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownRequest { request_id },
            };
        };
        let req = self.wait_queue.remove(pos);
        let now = self.clock.ticks_game;
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "request_cancelled".to_owned(),
            message: format!(
                "撤销等待请求 {request_id}（{} -> {}）",
                req.worker_id, req.task_id
            ),
        });
        CommandOutcome::WaitRequestCancelled { request_id }
    }

    pub(in crate::world) fn start_manual_check(
        &mut self,
        worker_id: WorkerId,
        station_id: StationId,
        duration_ticks: Option<u64>,
    ) -> CommandOutcome {
        let Some(w_idx) = self.worker_idx(worker_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id },
            };
        };
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        let duration = duration_ticks.unwrap_or(self.stations[st_idx].default_check_duration_ticks);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }
        if let Some(active) = &self.workers[w_idx].cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(res) = self.reservations.reserved_by(station_id) {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationOccupied {
                    station_id,
                    occupied_by: StationOccupancy {
                        worker_id: res.claimant,
                        job_id: res.job_id,
                    },
                },
            };
        }
        if let Some(proc) = &self.stations[st_idx].autonomous_process {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationRunningAutonomous {
                    station_id,
                    task_id: proc.task_id,
                },
            };
        }
        if let Some(smp_id) = self.stations[st_idx].output_sample {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationOutputOccupied {
                    station_id,
                    sample_id: smp_id,
                },
            };
        }

        let worker_pos = self.workers[w_idx].pos;
        let interaction_pos = self.stations[st_idx].interaction_pos;
        let Some(steps) = self
            .nav
            .find_path(&mut self.path_ws.0, worker_pos, interaction_pos)
        else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos,
                },
            };
        };

        let now = self.clock.ticks_game;
        let (job_id, expected_end_tick) = self.launch_task_job(
            w_idx,
            station_id,
            None,
            TaskKind::ManualCheck {
                duration_ticks: duration,
            },
            steps,
            now,
        );
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }
}
