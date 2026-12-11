use super::World;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::JobCondition;
use crate::material::Inventory;
use crate::record::{CancellationRecord, CompletionRecord};
use crate::station::{ProcessRun, ProcessStage};
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{InterruptPolicy, PrecedenceKind, TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn worker_active_coop_task(&self, w: usize) -> Option<TaskId> {
        self.group_for(w)?;
        let jid = self.workers[w].cur_job.as_ref()?.id;
        self.wf_job_task(jid)
    }

    pub(in crate::world) fn any_worker_entered_shift(&self, now: SimTick) -> bool {
        if now.0 == 0 {
            return false;
        }
        let prev = SimTick(now.0 - 1);
        self.workers
            .iter()
            .any(|w| w.is_on_duty(now) && !w.is_on_duty(prev))
    }

    pub(in crate::world) fn handle_coop_worker_job_end(
        &mut self,
        w_idx: usize,
        task_id: TaskId,
        cond: JobCondition,
        now: SimTick,
    ) -> bool {
        if cond != JobCondition::Succeeded {
            self.abort_coop_gang(task_id, cond, now);
            return true;
        }
        let Some(t_idx) = self.expect_wf().tasks.index_of(task_id) else {
            return true;
        };
        let (lead_w, lead_j, co_workers, station_id, cancel_req) =
            match self.expect_wf().tasks.get(t_idx) {
                TaskNode::Atomic {
                    status:
                        TaskStatus::InProgress {
                            worker_id,
                            job_id,
                            co_workers,
                            ..
                        },
                    cancel_requested,
                    ..
                } => (
                    *worker_id,
                    *job_id,
                    co_workers.clone(),
                    self.expect_wf().tasks.get(t_idx).effective_station(),
                    *cancel_requested,
                ),
                _ => return false,
            };
        if !cancel_req {
            let lead = self.worker_idx(lead_w).expect("group leader");
            let immediate = self.workers[lead]
                .cur_job
                .as_ref()
                .is_some_and(|j| j.equipment_mode.is_none());
            if !immediate {
                self.complete_coop_gang(t_idx, task_id, 0, now);
                return true;
            }
            self.finish_worker_effect(lead, now);
            match eval_end_gates(&self.expect_wf().tasks, task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    self.complete_coop_gang(t_idx, task_id, soft_penalty_milli, now);
                    return true;
                }
                GateOutcome::Wait(_) if !self.needs_end_watch(task_id) => {
                    for (wid, _) in &co_workers {
                        if let Some(w) = self.worker_idx(*wid) {
                            self.release_worker_job_without_task_mutation(w);
                        }
                    }
                    self.release_to_confirmation(t_idx, task_id, lead, now);
                    return true;
                }
                GateOutcome::Wait(_) => {
                    for (wid, jid) in
                        std::iter::once((lead_w, lead_j)).chain(co_workers.iter().copied())
                    {
                        self.wf_set_job_holding_end_gate(jid, true);
                        let _ = wid;
                    }
                    self.expect_wf_mut().tasks.mark_holding_end_gate_coop(
                        t_idx,
                        station_id,
                        Some(lead_w),
                        Some(lead_j),
                        co_workers,
                        now,
                    );
                    self.logs.record(
                        now,
                        "holding_end_gate",
                        format!("[{task_id}] 协同班组到达终点并等待 EE/SE 终点门控放行"),
                    );
                    return false;
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    self.expire_coop_gang(t_idx, task_id, predecessor, kind, now);
                    return true;
                }
            }
        }
        let _ = w_idx;
        self.abort_coop_gang(task_id, JobCondition::InterruptForced, now);
        true
    }

    pub(in crate::world) fn complete_coop_gang(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        let (lead_w, lead_j, participants, station_id, work_ticks, att_permille) =
            match self.expect_wf().tasks.get(t_idx) {
                TaskNode::Atomic {
                    spec,
                    status:
                        TaskStatus::InProgress {
                            worker_id,
                            job_id,
                            co_workers,
                            ..
                        }
                        | TaskStatus::HoldingForEndGate {
                            worker_id: Some(worker_id),
                            job_id: Some(job_id),
                            co_workers,
                            ..
                        },
                    ..
                } => {
                    let mut p = vec![(*worker_id, *job_id)];
                    p.extend_from_slice(co_workers);
                    (
                        *worker_id,
                        *job_id,
                        p,
                        self.expect_wf().tasks.get(t_idx).effective_station(),
                        spec.time.work_ticks,
                        spec.personnel.attention_permille,
                    )
                }
                _ => return,
            };

        if self.abort_invalid_coop_commit(station_id, &participants, task_id, now) {
            return;
        }
        let mut admitted = None;
        let mut finish = crate::job::FinishEffect::default();
        let mut impact = crate::EnvironmentImpact::Neutral;
        let mut lead_walk = 0u64;
        let mut lead_dur = work_ticks;
        let mut lead_start = now;
        for (wid, _) in &participants {
            if let Some(wi) = self.worker_idx(*wid)
                && let Some(job) = self.release_worker_job_without_task_mutation(wi)
                && *wid == lead_w
            {
                admitted = job.equipment_mode;
                finish = job.finish;
                impact = job.environment_impact;
                lead_walk = job.walk_ticks;
                lead_dur = job.duration_ticks;
                lead_start = job.start_tick;
            }
        }

        if let Some(mode) = admitted
            && let Some(sid) = station_id
        {
            self.start_coop_autonomous_phase(
                t_idx,
                task_id,
                lead_w,
                lead_j,
                sid,
                lead_start,
                lead_walk,
                mode,
                finish.products,
                impact,
                att_permille,
                participants.len(),
                now,
            );
        } else {
            self.finish_coop_immediate_phase(
                t_idx,
                task_id,
                lead_w,
                lead_j,
                station_id,
                lead_start,
                lead_walk,
                lead_dur,
                end_penalty_milli,
                participants.len(),
                now,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_coop_immediate_phase(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        lead_w: WorkerId,
        lead_j: JobId,
        station_id: Option<StationId>,
        lead_start: SimTick,
        lead_walk: u64,
        lead_dur: u64,
        end_penalty_milli: i64,
        participant_count: usize,
        now: SimTick,
    ) {
        self.expect_wf_mut()
            .tasks
            .mark_completed(t_idx, lead_w, lead_j, end_penalty_milli, now);
        self.completions.push(CompletionRecord {
            job_id: lead_j,
            task_id: Some(task_id),
            worker_id: lead_w,
            station_id,
            start_tick: lead_start,
            completed_tick: now,
            walk_ticks: lead_walk,
            duration_ticks: lead_dur,
            auto_ticks: 0,
        });
        self.logs.record(
            now,
            "coop_complete",
            format!(
                "[{task_id}] {participant_count} 人协同作业完工（主责 {lead_w}/{lead_j}，t={now}），人员与工位已释放"
            ),
        );
    }

    pub(in crate::world) fn expire_coop_gang(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        predecessor: TaskId,
        kind: PrecedenceKind,
        now: SimTick,
    ) {
        self.clear_coop_gang_jobs_and_log(t_idx, task_id, now);
        self.expect_wf_mut()
            .tasks
            .mark_expired(t_idx, predecessor, kind, now);
        self.logs.record(
            now,
            "task_expired",
            format!(
                "[{task_id}] 协同任务超过 {predecessor} ({}) 时间窗上限而失效",
                kind.short_code()
            ),
        );
    }

    pub(in crate::world) fn abort_coop_gang(
        &mut self,
        task_id: TaskId,
        _cond: JobCondition,
        now: SimTick,
    ) {
        let Some(t_idx) = self.expect_wf().tasks.index_of(task_id) else {
            return;
        };
        self.clear_coop_gang_jobs_and_log(t_idx, task_id, now);
        self.expect_wf_mut().tasks.mark_cancelled(t_idx, now);
        self.logs.record(
            now,
            "coop_cancelled",
            format!("[{task_id}] 协同任务已原子取消并释放全组人员与预约"),
        );
    }

    fn clear_coop_gang_jobs_and_log(&mut self, t_idx: usize, task_id: TaskId, now: SimTick) {
        let participants: Vec<(WorkerId, JobId)> = match self.expect_wf().tasks.get(t_idx) {
            TaskNode::Atomic {
                status:
                    TaskStatus::InProgress {
                        worker_id,
                        job_id,
                        co_workers,
                        ..
                    }
                    | TaskStatus::HoldingForEndGate {
                        worker_id: Some(worker_id),
                        job_id: Some(job_id),
                        co_workers,
                        ..
                    },
                ..
            } => std::iter::once((*worker_id, *job_id))
                .chain(co_workers.iter().copied())
                .collect(),
            _ => Vec::new(),
        };
        for (wid, _) in participants {
            if let Some(wi) = self.worker_idx(wid)
                && let Some(job) = self.release_worker_job_without_task_mutation(wi)
            {
                self.cancellations.push(CancellationRecord {
                    task_id: Some(task_id),
                    job_id: Some(job.id),
                    worker_id: Some(wid),
                    station_id: job.target_station,
                    cancelled_tick: now,
                    was_moving: false,
                });
            }
        }
    }

    pub(in crate::world) fn cancel_coop_in_progress(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        lead_w: WorkerId,
        lead_j: JobId,
        co_workers: &[(WorkerId, JobId)],
        now: SimTick,
    ) -> super::CommandOutcome {
        for &(cw_id, _) in co_workers {
            if let Some(cwi) = self.worker_idx(cw_id)
                && let Some(job) = self.release_worker_job_without_task_mutation(cwi)
            {
                self.cancellations.push(CancellationRecord {
                    task_id: Some(task_id),
                    job_id: Some(job.id),
                    worker_id: Some(cw_id),
                    station_id: job.target_station,
                    cancelled_tick: now,
                    was_moving: false,
                });
            }
        }
        let Some(lead_idx) = self.worker_idx(lead_w) else {
            return super::CommandOutcome::Rejected {
                reason: super::RejectReason::JobNotActive { job_id: lead_j },
            };
        };
        self.cancel_in_progress_job(t_idx, lead_idx, lead_w, task_id, lead_j, now)
    }

    pub(in crate::world) fn suspend_off_shift_preemptible_tasks(&mut self, now: SimTick) -> bool {
        struct PendingShiftSuspend {
            t_idx: usize,
            task_id: TaskId,
            participants: Vec<(WorkerId, JobId)>,
            progress: Option<(u64, u16)>,
        }
        let mut to_suspend: Vec<PendingShiftSuspend> = Vec::new();
        for (t_idx, node) in self.expect_wf().tasks.iter_nodes().enumerate() {
            let TaskNode::Atomic {
                id,
                spec,
                status:
                    TaskStatus::InProgress {
                        worker_id,
                        job_id,
                        co_workers,
                        ..
                    },
                ..
            } = node
            else {
                continue;
            };
            if spec.time.interrupt_policy != InterruptPolicy::PreemptResume {
                continue;
            }
            let participants: Vec<(WorkerId, JobId)> = std::iter::once((*worker_id, *job_id))
                .chain(co_workers.iter().copied())
                .collect();
            let any_off_shift = participants.iter().any(|(wid, _)| {
                self.worker_idx(*wid)
                    .is_some_and(|wi| !self.workers[wi].is_on_duty(now))
            });
            if !any_off_shift {
                continue;
            }
            let can_suspend_all = participants.iter().all(|(wid, jid)| {
                self.worker_idx(*wid).is_some_and(|wi| {
                    let w = &self.workers[wi];
                    w.cur_job
                        .as_ref()
                        .is_some_and(|j| j.id == *jid && j.kind.supports_preempt_resume())
                        && !self.wf_is_job_holding_end_gate(*jid)
                        && w.cur_driver.as_ref().is_some_and(|d| !d.ended)
                        && w.total_carried_reagents() == 0
                        && Inventory::carried_sample_of(&self.samples, w.id).is_none()
                })
            });
            if !can_suspend_all {
                continue;
            }
            let progress = participants
                .iter()
                .map(|(wid, _)| {
                    self.worker_idx(*wid)
                        .and_then(|i| self.workers[i].cur_driver.as_ref()?.settled_delay())
                })
                .min()
                .flatten();
            to_suspend.push(PendingShiftSuspend {
                t_idx,
                task_id: *id,
                participants,
                progress,
            });
        }

        let changed = !to_suspend.is_empty();
        for s in to_suspend {
            let lead_w = s.participants[0].0;
            self.expect_wf_mut()
                .tasks
                .save_resume_credit(s.t_idx, s.progress.map(|v| v.1));
            self.expect_wf_mut().tasks.suspend_for_preemption(
                s.t_idx,
                lead_w,
                s.progress.map_or(0, |v| v.0),
                now,
            );
            for (wid, _) in s.participants {
                if let Some(wi) = self.worker_idx(wid) {
                    let _ = self.release_worker_job_without_task_mutation(wi);
                }
            }
            self.logs.record(
                now,
                "shift_handoff_suspended",
                format!(
                    "[{}] 班次交接休班挂起（保留工时 {}t，交由下一班续做）",
                    s.task_id,
                    s.progress.map_or(0, |v| v.0)
                ),
            );
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    fn start_coop_autonomous_phase(
        &mut self,
        t_idx: usize,
        task_id: TaskId,
        lead_w: WorkerId,
        lead_j: JobId,
        station_id: StationId,
        lead_start: SimTick,
        lead_walk: u64,
        mode: crate::EquipmentModeSpec,
        products: crate::material::DeclaredYield,
        impact: crate::EnvironmentImpact,
        att_permille: u16,
        participant_count: usize,
        now: SimTick,
    ) {
        let Some(st_idx) = self.station_idx(station_id) else {
            return;
        };
        let st_name = self.stations[st_idx].name.clone();
        let auto_ticks = mode.auto_ticks;
        let expected_end = SimTick(now.0.saturating_add(auto_ticks));
        self.expect_wf_mut().tasks.mark_autonomous(
            t_idx,
            lead_w,
            lead_j,
            Some(station_id),
            now,
            expected_end,
        );
        let process_id = self.ids.alloc_process_id();
        if att_permille > 0
            && att_permille < 1000
            && let Some(wi) = self.worker_idx(lead_w)
        {
            self.workers[wi].supervise(process_id, att_permille);
        }
        self.expect_wf_mut().process_bindings.insert(
            process_id,
            crate::world::workflow::ProcessTaskBinding {
                task_id,
                station_id,
                worker_id: lead_w,
                setup_job_id: lead_j,
                task_start_tick: lead_start,
                started_auto_tick: now,
                walk_ticks: lead_walk,
                load_ticks: mode.load_ticks,
                auto_ticks,
                sample_id: None,
                completed_tick: None,
                settled: false,
            },
        );
        self.stations[st_idx].stage_load(
            ProcessRun {
                thermal: None,
                products,
                operation: None,
                environment_impact: impact,
                id: process_id,
                stage: ProcessStage::Loaded,
                mode,
                ticks_remaining: auto_ticks,
                started_by: lead_w,
                setup_job_id: lead_j,
                auto_start_tick: now,
                walk_ticks: lead_walk,
                sample_id: None,
            },
            now,
        );
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::ProcessStarted {
                station: station_id,
                process: process_id,
            },
        );
        self.logs.record(
            now,
            "coop_auto_start",
            format!(
                "[{task_id}] {participant_count} 人协同启动完成；{st_name} 进入自动运行（{auto_ticks}t）"
            ),
        );
    }
}

impl World {
    fn abort_invalid_coop_commit(
        &mut self,
        station_id: Option<crate::StationId>,
        participants: &[(crate::WorkerId, crate::JobId)],
        task_id: TaskId,
        now: SimTick,
    ) -> bool {
        if let Some(sid) = station_id
            && participants.iter().any(|(w, _)| {
                let Some(i) = self.worker_idx(*w) else {
                    return true;
                };
                self.workers[i]
                    .cur_job
                    .as_ref()
                    .and_then(|j| j.equipment_mode)
                    .is_some_and(|mode| {
                        self.check_station_action(
                            Some(i),
                            sid,
                            mode.role,
                            mode.family_id,
                            crate::ActionPhase::Commit,
                        )
                        .is_err()
                    })
            })
        {
            self.abort_coop_gang(task_id, JobCondition::InterruptForced, now);
            return true;
        }
        false
    }
}
