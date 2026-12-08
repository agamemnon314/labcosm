use super::World;
use crate::ids::{JobDefId, JobId, SampleId, StationId, TaskId};
use crate::job::{
    JOB_DEF_AUTONOMOUS_SETUP, JOB_DEF_MANUAL_CHECK, JOB_DEF_SAFE_RETURN, JOB_DEF_SAMPLE_LOAD,
    JOB_DEF_SAMPLE_UNLOAD_RETURN, Job, JobCondition, JobDriver, TOIL_AUTONOMOUS_SETUP,
    TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE,
    TOIL_LOAD_SAMPLE, TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE,
    TOIL_PLACE_SAMPLE, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::scenario::GridPos;
use crate::station::AutonomousProcess;
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn launch_task_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: Option<TaskId>,
        kind: TaskKind,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_name = self.stations[st_idx].name.clone();
        let st_inter = self.stations[st_idx].interaction_pos;

        if let TaskKind::SampleProcess {
            sample_id,
            load_ticks,
            auto_ticks,
            unload_ticks,
            reagent_cost,
            ..
        } = kind
        {
            return self.launch_sample_load_job(
                w_idx,
                station_id,
                task_id.expect("sample process always has task_id"),
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                now,
            );
        }

        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let walk_ticks = steps.len() as u64;
        let job_id = self.ids.alloc_job_id();

        let (def_id, work_toil_name, work_ticks, extra_auto) = match kind {
            TaskKind::ManualCheck { duration_ticks } => (
                JobDefId(JOB_DEF_MANUAL_CHECK.to_owned()),
                TOIL_MANUAL_CHECK.to_owned(),
                duration_ticks,
                0,
            ),
            TaskKind::AutonomousSelfCheck {
                setup_ticks,
                auto_ticks,
            } => (
                JobDefId(JOB_DEF_AUTONOMOUS_SETUP.to_owned()),
                TOIL_AUTONOMOUS_SETUP.to_owned(),
                setup_ticks,
                auto_ticks,
            ),
            TaskKind::SampleProcess { .. } => unreachable!(),
        };

        let job = Job {
            id: job_id,
            def_id,
            task_id,
            target_station: station_id,
            walk_ticks,
            duration_ticks: work_ticks,
            start_tick: now,
            sample_id: None,
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: walk_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
            Toil {
                debug_name: work_toil_name,
                complete_mode: ToilCompleteMode::Delay,
                default_duration: work_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
        ];
        let mut driver = JobDriver::start(&job, toils);
        if steps.is_empty() {
            self.workers[w_idx].pather.stop_dead();
            let _ = driver.advance_to_next_toil(now);
        } else {
            self.workers[w_idx].pather.start_path(st_inter, steps);
        }

        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, task_id, now);
        debug_assert!(reserved, "launch_task_job called while station reserved");

        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);

        let expected_end_tick = SimTick(
            now.0
                .saturating_add(walk_ticks)
                .saturating_add(work_ticks)
                .saturating_add(extra_auto),
        );
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        let phase_desc = if extra_auto > 0 {
            format!("启动 {work_ticks} + 自动 {extra_auto}")
        } else {
            format!("检查 {work_ticks}")
        };
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: if walk_ticks == 0 {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 就地开始操作 {st_name}（{job_id}, {phase_desc} ticks，预计 t={expected_end_tick} 完成）"
                )
            } else {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 预约并出发前往 {st_name} 操作位 ({},{})（{job_id}, 步行 {walk_ticks} + {phase_desc} ticks，预计 t={expected_end_tick} 完成）",
                    st_inter.x, st_inter.y
                )
            },
        });
        (job_id, expected_end_tick)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn launch_sample_load_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: TaskId,
        sample_id: SampleId,
        load_ticks: u64,
        auto_ticks: u64,
        unload_ticks: u64,
        reagent_cost: u32,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_inter = self.stations[st_idx].interaction_pos;
        let st_name = self.stations[st_idx].name.clone();
        let (pickup_pos, from_station_out) = self
            .sample_pickup_pos(sample_id)
            .expect("verified sample pickup pos");

        if let Some(s_idx) = self.sample_idx(sample_id) {
            self.samples[s_idx].owner_task = Some(task_id);
        }
        if reagent_cost > 0
            && let Some(reag) = self.reagent.as_mut()
        {
            reag.try_reserve(reagent_cost)
                .expect("verified reservable reagent");
        }

        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, Some(task_id), now);
        debug_assert!(reserved, "launch_sample_load_job called while station busy");

        let mut toils = Vec::new();
        if reagent_cost > 0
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
                debug_name: TOIL_PICKUP_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::PickupReagent {
                    amount: reagent_cost,
                },
            });
        }
        toils.push(Toil {
            debug_name: TOIL_GOTO_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(pickup_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(pickup_pos),
            action: ToilAction::PickupSample {
                sample_id,
                from_station_output: from_station_out,
            },
        });
        toils.push(Toil {
            debug_name: TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_LOAD_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: load_ticks,
            target_station: station_id,
            target_pos: Some(st_inter),
            action: ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                consume_reagent: reagent_cost,
            },
        });

        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAMPLE_LOAD.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: load_ticks,
            start_tick: now,
            sample_id: Some(sample_id),
            reagent_reserved: reagent_cost,
            reagent_cost,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "sample_job_start".to_owned(),
            message: format!(
                "[{task_id}] {worker_name}({worker_id}) 出发取样 {sample_id} -> {st_name}（{job_id}, 上机 {load_ticks}t + 自动 {auto_ticks}t + 卸载 {unload_ticks}t）"
            ),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
        }
        (
            job_id,
            SimTick(now.0.saturating_add(load_ticks).saturating_add(auto_ticks)),
        )
    }

    pub(in crate::world) fn launch_sample_unload_job(
        &mut self,
        w_idx: usize,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        unload_ticks: u64,
        now: SimTick,
    ) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_inter = self.stations[st_idx].interaction_pos;
        let st_name = self.stations[st_idx].name.clone();
        let s_idx = self.sample_idx(sample_id).expect("valid sample");
        let home_slot = self.samples[s_idx].home_slot;
        let home_pos =
            self.storage_slots[self.slot_idx(home_slot).expect("valid slot")].interaction_pos;

        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, Some(task_id), now);
        debug_assert!(
            reserved,
            "launch_sample_unload_job called while station reserved"
        );

        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
            Toil {
                debug_name: TOIL_UNLOAD_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Delay,
                default_duration: unload_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::UnloadSampleFromOutput {
                    sample_id,
                    station_id,
                },
            },
            Toil {
                debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::None,
            },
            Toil {
                debug_name: TOIL_PLACE_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::PlaceSampleHome {
                    sample_id,
                    slot_id: home_slot,
                },
            },
        ];

        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAMPLE_UNLOAD_RETURN.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: unload_ticks,
            start_tick: now,
            sample_id: Some(sample_id),
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "unload_start".to_owned(),
            message: format!("[{task_id}] {worker_name}({worker_id}) 前往 {st_name} 卸载 {sample_id} 并送回 {home_slot}"),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
        }
    }

    pub(in crate::world) fn cleanup_current_job(
        &mut self,
        w_idx: usize,
        condition: JobCondition,
        now: SimTick,
    ) {
        let was_moving = self.workers[w_idx].pather.moving;
        self.workers[w_idx].pather.stop_dead();
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();

        let Some(job) = self.workers[w_idx].cur_job.take() else {
            return;
        };
        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
            driver.ended = true;
        }
        self.workers[w_idx].cur_driver = None;

        // Release only the reservation owned by `(worker_id, job.id)`.
        self.reservations.release_claimed_by(worker_id, job.id);

        if condition == JobCondition::Succeeded {
            // S10/S8/S9 safe-return completion after cancel request
            if job.def_id.0 == JOB_DEF_SAFE_RETURN {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                {
                    if let Some((src_sid, sample_id)) = self.stranded_upstream_output(t_idx) {
                        if let Some(s_idx) = self.sample_idx(sample_id) {
                            self.samples[s_idx].owner_task = Some(task_id);
                        }
                        self.tasks[t_idx].status = TaskStatus::Cancelling {
                            stage: "安全卸载上游滞留样品并归位".to_owned(),
                        };
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "cancel_requested".to_owned(),
                            message: format!(
                                "[{task_id}] {worker_name}({worker_id}) 已退回试剂，继续卸载 {src_sid} 上的 {sample_id}"
                            ),
                        });
                        return;
                    }
                    if let Some(smp_id) = job.sample_id
                        && let Some(s_idx) = self.sample_idx(smp_id)
                    {
                        self.samples[s_idx].owner_task = None;
                    } else {
                        for smp in &mut self.samples {
                            if smp.owner_task == Some(task_id) {
                                smp.owner_task = None;
                            }
                        }
                    }
                    self.tasks[t_idx].status = TaskStatus::Cancelled {
                        cancelled_tick: now,
                    };
                    self.cancellations.push(CancellationRecord {
                        task_id: Some(task_id),
                        job_id: Some(job.id),
                        worker_id: Some(worker_id),
                        station_id: job.target_station,
                        cancelled_tick: now,
                        was_moving: false,
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "job_cancelled".to_owned(),
                        message: format!(
                            "[{task_id}] {worker_name}({worker_id}) 已安全退回携带物料并终结任务"
                        ),
                    });
                }
                return;
            }

            // S8/S9/S10 unload-and-return finished
            if job.def_id.0 == JOB_DEF_SAMPLE_UNLOAD_RETURN {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                {
                    if let Some(smp_id) = job.sample_id
                        && let Some(s_idx) = self.sample_idx(smp_id)
                    {
                        self.samples[s_idx].owner_task = None;
                        if !self.tasks[t_idx].cancel_requested {
                            self.samples[s_idx]
                                .completed_stations
                                .push(job.target_station);
                        }
                    }
                    if self.tasks[t_idx].cancel_requested {
                        self.tasks[t_idx].status = TaskStatus::Cancelled {
                            cancelled_tick: now,
                        };
                        self.cancellations.push(CancellationRecord {
                            task_id: Some(task_id),
                            job_id: Some(job.id),
                            worker_id: Some(worker_id),
                            station_id: job.target_station,
                            cancelled_tick: now,
                            was_moving: false,
                        });
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "job_cancelled".to_owned(),
                            message: format!("[{task_id}] {worker_name}({worker_id}) 已完成样品归位收尾并取消任务"),
                        });
                    } else {
                        let (auto_ticks, setup_ticks) = match self.tasks[t_idx].kind {
                            TaskKind::SampleProcess {
                                load_ticks,
                                auto_ticks,
                                ..
                            } => (auto_ticks, load_ticks),
                            _ => (0, job.duration_ticks),
                        };
                        let started = self.tasks[t_idx].created_tick;
                        self.tasks[t_idx].status = TaskStatus::Completed {
                            worker_id,
                            job_id: job.id,
                            completed_tick: now,
                        };
                        self.completions.push(CompletionRecord {
                            job_id: job.id,
                            task_id: Some(task_id),
                            worker_id,
                            station_id: job.target_station,
                            start_tick: started,
                            completed_tick: now,
                            walk_ticks: 0,
                            duration_ticks: setup_ticks,
                            auto_ticks,
                        });
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "sample_complete".to_owned(),
                            message: format!(
                                "[{task_id}] {worker_name}({worker_id}) 已将样本送回样本架，任务完成（t={now}）"
                            ),
                        });
                    }
                }
                return;
            }

            // S8/S9/S10 physical sample load finished -> start unattended autonomous process
            if job.def_id.0 == JOB_DEF_SAMPLE_LOAD {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                    && let TaskKind::SampleProcess {
                        sample_id,
                        load_ticks,
                        auto_ticks,
                        ..
                    } = self.tasks[t_idx].kind
                {
                    if !self.tasks[t_idx].cancel_requested {
                        self.tasks[t_idx].status = TaskStatus::AutonomousRunning {
                            started_by: worker_id,
                            setup_job_id: job.id,
                            auto_started_tick: now,
                        };
                    }
                    let st_idx = self
                        .station_idx(job.target_station)
                        .expect("valid target station");
                    let st_name = self.stations[st_idx].name.clone();
                    self.stations[st_idx].autonomous_process = Some(AutonomousProcess {
                        task_id,
                        started_by: worker_id,
                        setup_job_id: job.id,
                        task_start_tick: job.start_tick,
                        auto_start_tick: now,
                        walk_ticks: job.walk_ticks,
                        setup_ticks: load_ticks,
                        ticks_spent: 0,
                        ticks_remaining: auto_ticks,
                        total_auto_ticks: auto_ticks,
                        sample_id: Some(sample_id),
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "auto_start".to_owned(),
                        message: format!(
                            "[{task_id}] {worker_name}({worker_id}) 将 {sample_id} 装入 {st_name} 并释放空闲，设备独立推进 {auto_ticks}t"
                        ),
                    });
                }
                return;
            }

            // S6 sampleless autonomous setup finished -> start autonomous run
            if job.def_id.0 == JOB_DEF_AUTONOMOUS_SETUP
                && let Some(task_id) = job.task_id
                && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                && let TaskKind::AutonomousSelfCheck {
                    setup_ticks,
                    auto_ticks,
                } = self.tasks[t_idx].kind
            {
                let st_idx = self
                    .station_idx(job.target_station)
                    .expect("valid target station");
                let st_name = self.stations[st_idx].name.clone();
                self.tasks[t_idx].status = TaskStatus::AutonomousRunning {
                    started_by: worker_id,
                    setup_job_id: job.id,
                    auto_started_tick: now,
                };
                self.stations[st_idx].autonomous_process = Some(AutonomousProcess {
                    task_id,
                    started_by: worker_id,
                    setup_job_id: job.id,
                    task_start_tick: job.start_tick,
                    auto_start_tick: now,
                    walk_ticks: job.walk_ticks,
                    setup_ticks,
                    ticks_spent: 0,
                    ticks_remaining: auto_ticks,
                    total_auto_ticks: auto_ticks,
                    sample_id: None,
                });
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "auto_start".to_owned(),
                    message: format!(
                        "[{task_id}] {worker_name}({worker_id}) 已完成启动并释放；{st_name} 进入独立自动运行（{auto_ticks} ticks，预计 t={} 完工）",
                        SimTick(now.0.saturating_add(auto_ticks))
                    ),
                });
                return;
            }

            // Standard manual check finished
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Completed {
                    worker_id,
                    job_id: job.id,
                    completed_tick: now,
                };
            }
            let st_name = self.stations
                [self.station_idx(job.target_station).expect("valid station")]
            .name
            .clone();
            self.completions.push(CompletionRecord {
                job_id: job.id,
                task_id: job.task_id,
                worker_id,
                station_id: job.target_station,
                start_tick: job.start_tick,
                completed_tick: now,
                walk_ticks: job.walk_ticks,
                duration_ticks: job.duration_ticks,
                auto_ticks: 0,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_complete".to_owned(),
                message: format!(
                    "{worker_name}({worker_id}) 完成检查 {st_name}（{}, {}->{} tick），人员与设备已释放",
                    job.id, job.start_tick, now
                ),
            });
        } else {
            // Interrupted before pickup (clean immediate abort)
            if job.reagent_reserved > 0
                && let Some(reag) = self.reagent.as_mut()
            {
                reag.try_release_reservation(job.reagent_reserved)
                    .expect("valid reagent reservation on job abort");
            }
            if let Some(smp_id) = job.sample_id
                && let Some(s_idx) = self.sample_idx(smp_id)
                && self.samples[s_idx].owner_task == job.task_id
            {
                self.samples[s_idx].owner_task = None;
            }
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Cancelled {
                    cancelled_tick: now,
                };
            }
            self.cancellations.push(CancellationRecord {
                task_id: job.task_id,
                job_id: Some(job.id),
                worker_id: Some(worker_id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_cancelled".to_owned(),
                message: format!(
                    "{worker_name}({worker_id}) 取消任务 {}（原因 {:?}），已释放人员与设备",
                    job.id, condition
                ),
            });
        }
    }
}
