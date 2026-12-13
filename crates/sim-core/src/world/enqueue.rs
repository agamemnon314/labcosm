use super::{CommandOutcome, RejectReason, World};
use crate::ids::{ReagentId, RequestId, SampleId, StationId, TaskId, WorkerId};
use crate::material::{FollowupStep, Inventory};
use crate::reservation::WaitRequest;
use crate::station::StationOccupancy;
use crate::task::{TaskKind, TaskNode, TaskStatus, lower_legacy_runtime_task};
use crate::time::SimTick;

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
        if self.stations[st_idx].equipment.operation.is_some() {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked {
                    reason: crate::ActionBlock::ModeUnavailable,
                },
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
        self.expect_wf_mut()
            .tasks
            .push_node(lower_legacy_runtime_task(
                task_id,
                station_id,
                TaskKind::ManualCheck {
                    duration_ticks: duration,
                },
                assigned_worker,
                auto_dispatch,
                now,
                None,
            ));
        let assign_tag = assigned_worker.map_or_else(String::new, |w| format!(" · 指派 {w}"));
        self.logs.record(
            now,
            "task_enqueued",
            format!("新增待办 {task_id}（人工检查 {st_name}，时长 {duration} ticks{assign_tag}）"),
        );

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
        let st = &self.stations[st_idx];
        if st.equipment.operation.is_some()
            || st.equipment.named_start
            || st.equipment.joint_witness
            || st.equipment.remote_console.is_some()
            || st
                .physical_mode
                .is_some_and(|m| m.start_trigger == crate::StartTrigger::ExplicitStart)
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked {
                    reason: crate::ActionBlock::ModeUnavailable,
                },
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
        self.expect_wf_mut()
            .tasks
            .push_node(lower_legacy_runtime_task(
                task_id,
                station_id,
                TaskKind::AutonomousSelfCheck {
                    setup_ticks: setup,
                    auto_ticks: auto,
                },
                assigned_worker,
                true,
                now,
                None,
            ));
        self.logs.record(
            now,
            "task_enqueued",
            format!("新增待办 {task_id}（设备自动自检：人工 {setup}t + 自动 {auto}t）"),
        );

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
        if reagent_cost > 0 && !self.reagents.contains_key(&ReagentId(1)) {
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
        self.expect_wf_mut()
            .tasks
            .push_node(lower_legacy_runtime_task(
                task_id,
                station_id,
                TaskKind::SampleProcess {
                    sample_id,
                    load_ticks: load,
                    auto_ticks: auto,
                    unload_ticks: unload,
                    reagent_cost,
                    source_station: None,
                    followup,
                },
                assigned_worker,
                true,
                now,
                None,
            ));
        let reag_desc = if reagent_cost > 0 {
            format!(" · 耗试剂 {reagent_cost}")
        } else {
            String::new()
        };
        self.logs.record(
            now,
            "task_enqueued",
            format!("新增样本任务 {task_id}（{sample_id} -> {station_id}：上机 {load}t + 自动 {auto}t + 卸载 {unload}t{reag_desc}）"),
        );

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
        let Some(reag) = self.reagents.get_mut(&ReagentId(1)) else {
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
        self.logs.record(
            now,
            "reagent_restock",
            format!("试剂补货 +{amount} 份 {name}（在库 {in_stock}，可预约 {reservable}）"),
        );
        if self.has_workflow() {
            self.arbitrate_work(now);
        }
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
        let station_id = match self.validate_request_task(worker_id, task_id) {
            Ok(sid) => sid,
            Err(reason) => return CommandOutcome::Rejected { reason },
        };
        let now = self.clock.ticks_game;
        let request_id = self.ids.alloc_request_id();
        self.expect_wf_mut().wait_queue.submit(WaitRequest {
            id: request_id,
            worker_id,
            task_id,
            station_id,
            submitted_tick: now,
        });
        self.logs.record(
            now,
            "request_submitted",
            format!("{worker_id} 提交任务申请 {request_id} -> {task_id}"),
        );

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

    fn validate_request_task(
        &self,
        worker_id: WorkerId,
        task_id: TaskId,
    ) -> Result<StationId, RejectReason> {
        let w_idx = self
            .worker_idx(worker_id)
            .ok_or(RejectReason::UnknownWorker { worker_id })?;
        if let Some(active) = &self.workers[w_idx].cur_job {
            return Err(RejectReason::WorkerBusy {
                worker_id,
                active_job_id: active.id,
            });
        }
        if let Some(existing) = self.expect_wf().wait_queue.find_by_worker(worker_id) {
            return Err(RejectReason::WorkerAlreadyWaiting {
                worker_id,
                existing_request_id: existing.id,
            });
        }
        let tasks = &self.expect_wf().tasks;
        let t_idx = tasks
            .index_of(task_id)
            .ok_or(RejectReason::UnknownTask { task_id })?;
        let (assigned_worker, worker_count, station_opt) = match tasks.get(t_idx) {
            TaskNode::Atomic {
                spec,
                assigned_worker,
                status: TaskStatus::Pending | TaskStatus::Suspended { .. },
                ..
            } => (
                *assigned_worker,
                spec.personnel.worker_count,
                tasks.get(t_idx).effective_station(),
            ),
            _ => return Err(RejectReason::TaskNotPending { task_id }),
        };
        if worker_count > 1 {
            return Err(RejectReason::InvalidTaskGraph {
                reason: format!(
                    "cooperative task {task_id} (worker_count={worker_count}) requires automatic gang dispatch"
                ),
            });
        }
        let now = self.clock.ticks_game;
        self.check_worker_available_for_command(w_idx, now)?;
        if let Some(assigned) = assigned_worker
            && assigned != worker_id
        {
            return Err(RejectReason::TaskAssignedToOtherWorker {
                task_id,
                assigned_worker: assigned,
            });
        }
        let station_id = station_opt.ok_or(RejectReason::StationReservationRequired { task_id })?;
        self.credential_gate(worker_id, station_id, super::ActionPhase::Start)
            .map_err(|reason| RejectReason::ActionBlocked { reason })?;
        let st_idx = self
            .station_idx(station_id)
            .ok_or(RejectReason::UnknownStation { station_id })?;
        let worker_pos = self.workers[w_idx].pos;
        let st_inter = self.stations[st_idx].interaction_pos;
        if !self.nav.can_reach(worker_pos, st_inter) {
            return Err(RejectReason::UnreachableInteractionPos {
                worker_pos,
                interaction_pos: st_inter,
            });
        }
        Ok(station_id)
    }

    pub(in crate::world) fn cancel_wait_request(
        &mut self,
        request_id: RequestId,
    ) -> CommandOutcome {
        let Some(pos) = self.expect_wf().wait_queue.index_of(request_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownRequest { request_id },
            };
        };
        let req = self.expect_wf_mut().wait_queue.remove(pos);
        let now = self.clock.ticks_game;
        self.logs.record(
            now,
            "request_cancelled",
            format!(
                "撤销等待请求 {request_id}（{} -> {}）",
                req.worker_id, req.task_id
            ),
        );
        CommandOutcome::WaitRequestCancelled { request_id }
    }

    fn manual_station_block(
        &self,
        w_idx: usize,
        st_idx: usize,
        station_id: StationId,
    ) -> Option<CommandOutcome> {
        if let Some(res) = self.reservations.reserved_by(station_id) {
            return Some(CommandOutcome::Rejected {
                reason: RejectReason::StationOccupied {
                    station_id,
                    occupied_by: StationOccupancy {
                        worker_id: res.claimant,
                        job_id: res.job_id,
                    },
                },
            });
        }
        if let Some(proc) = &self.stations[st_idx].autonomous_process {
            return Some(CommandOutcome::Rejected {
                reason: match self.wf_process_task(proc.id) {
                    Some(task_id) => RejectReason::StationRunningAutonomous {
                        station_id,
                        task_id,
                    },
                    None => RejectReason::ActionBlocked {
                        reason: super::ActionBlock::StationBusy,
                    },
                },
            });
        }
        if let Some(smp_id) = Inventory::output_sample_of(&self.samples, station_id) {
            return Some(CommandOutcome::Rejected {
                reason: RejectReason::StationOutputOccupied {
                    station_id,
                    sample_id: smp_id,
                },
            });
        }

        if let Err(reason) = self.check_station_action(
            Some(w_idx),
            station_id,
            crate::FacilityRole::Process,
            None,
            super::ActionPhase::Start,
        ) {
            return Some(CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked { reason },
            });
        }
        None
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
        let now = self.clock.ticks_game;
        if let Err(reason) = self.check_worker_available_for_command(w_idx, now) {
            return CommandOutcome::Rejected { reason };
        }
        if self.stations[st_idx].equipment.operation.is_some()
            || self.stations[st_idx].equipment.joint_witness
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked {
                    reason: crate::ActionBlock::ModeUnavailable,
                },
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
        if let Some(active) = &self.workers[w_idx].cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(rejection) = self.manual_station_block(w_idx, st_idx, station_id) {
            return rejection;
        }
        self.launch_admitted_manual_check(worker_id, station_id, duration)
    }

    /// The legacy command always enforces shifts. SubmitAction has already rechecked
    /// the physical action against the world's explicit schedule policy.
    pub(in crate::world) fn launch_admitted_manual_check(
        &mut self,
        worker_id: WorkerId,
        station_id: StationId,
        duration: u64,
    ) -> CommandOutcome {
        let w_idx = self.worker_idx(worker_id).expect("admitted operator");
        let st_idx = self.station_idx(station_id).expect("admitted station");
        let now = self.now_tick();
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

        let (job_id, expected_end_tick) = self
            .launch_task_job(
                w_idx,
                station_id,
                None,
                TaskKind::ManualCheck {
                    duration_ticks: duration,
                },
                steps,
                now,
            )
            .expect("validated manual job");
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    pub(super) fn check_worker_available_for_command(
        &self,
        w_idx: usize,
        now: SimTick,
    ) -> Result<(), RejectReason> {
        let w = &self.workers[w_idx];
        if w.cur_job.is_none()
            && w.pather.moving
            && (self.in_airlock(w.pos) || w.gown_transition.is_some())
        {
            return Err(RejectReason::ActionBlocked {
                reason: super::ActionBlock::InAirlockPassage,
            });
        }
        if !w.is_on_duty(now) {
            return Err(RejectReason::WorkerOffShift {
                worker_id: w.id,
                next_on_duty_tick: w.next_on_duty_tick(now),
            });
        }
        if w.recovering_fatigue {
            return Err(RejectReason::WorkerFatigued {
                worker_id: w.id,
                fatigue_permille: w.fatigue_permille,
                resume_threshold_permille: w.resume_threshold_permille(),
            });
        }
        Ok(())
    }
}
