use super::World;
use crate::PhysicalEventKind;
use crate::ids::{JobId, SampleId, StationId, WorkerId};
use crate::material::Inventory;
use crate::record::CompletionRecord;
use crate::station::{AutonomousProcess, CompletionDisposition};
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{
    BatchController, CancelStage, FacilityRole, PrecedenceEdge, PrecedenceKind, SampleFlowSpec,
    TaskKind, TaskNode, WindowPolicy, lower_legacy_runtime_task,
};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn tick_autonomous_stations(&mut self, now: SimTick) -> bool {
        let mut freed = false;
        let mut order: Vec<(StationId, usize)> = self
            .stations
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(sid, _)| *sid);

        for (station_id, st_idx) in order {
            let Some(proc) = self.stations[st_idx].autonomous_process.as_mut() else {
                continue;
            };
            if !proc.tick_run(now) {
                continue;
            }
            let id = proc.id;
            self.physical_events.push(
                now,
                PhysicalEventKind::ProcessPhysicallyCompleted {
                    station: station_id,
                    process: id,
                },
            );
            if let Some(sample_id) = proc.sample_id {
                self.physical_events.push(
                    now,
                    PhysicalEventKind::OutputAvailable {
                        station: station_id,
                        sample: sample_id,
                    },
                );
                if proc.mode.completion_disposition == CompletionDisposition::HoldInChamber {
                    continue;
                }
                let done = self.stations[st_idx]
                    .take_process()
                    .expect("completed process");
                Inventory::move_to_station_output(&mut self.samples, sample_id, station_id);
                if let Some(legacy) = done.legacy_view() {
                    let st_name = self.stations[st_idx].name.clone();
                    self.finish_autonomous_sample_run(station_id, &st_name, sample_id, legacy, now);
                }
                freed = true;
                continue;
            }
            let Some(task_id) = proc.task_ref else {
                continue;
            };

            match eval_end_gates(&self.tasks, task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    let done = self.stations[st_idx]
                        .take_process()
                        .and_then(|p| p.legacy_view())
                        .expect("workflow process");
                    let st_name = self.stations[st_idx].name.clone();
                    self.finish_autonomous_self_check(
                        station_id,
                        &st_name,
                        done,
                        soft_penalty_milli,
                        now,
                    );
                    freed = true;
                }
                GateOutcome::Wait(_) => {
                    if let Some(ti) = self.tasks.index_of(task_id) {
                        self.tasks
                            .mark_holding_end_gate(ti, Some(station_id), None, None, now);
                    }
                    self.logs.record(
                        now,
                        "holding_end_gate",
                        format!("[{task_id}] {station_id} 运行达终点，等待 EE/SE 终点门控"),
                    );
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    let _ = self.stations[st_idx].take_process();
                    self.release_task_supervision(task_id);
                    if let Some(ti) = self.tasks.index_of(task_id) {
                        self.tasks.mark_expired(ti, predecessor, kind, now);
                    }
                    freed = true;
                }
            }
        }
        freed
    }

    fn finish_autonomous_sample_run(
        &mut self,
        station_id: StationId,
        st_name: &str,
        sample_id: SampleId,
        done: AutonomousProcess,
        now: SimTick,
    ) {
        self.release_task_supervision(done.task_id);

        let t_idx = self.tasks.index_of(done.task_id);
        let (followup_opt, cancel_req, family_id) =
            t_idx.map_or((None, false, None), |ti| match self.tasks.get(ti) {
                TaskNode::Atomic {
                    spec,
                    cancel_requested,
                    ..
                } => (
                    match &spec.material.sample_flow {
                        SampleFlowSpec::Single { followup, .. } => followup.clone(),
                        SampleFlowSpec::None => None,
                    },
                    *cancel_requested,
                    spec.facility.family_id,
                ),
                TaskNode::Composite { .. } => (None, false, None),
            });

        if let Some(st_idx) = self.station_idx(station_id)
            && (family_id.is_some() || self.stations[st_idx].batch_spec.max_cycles_before_cip > 0)
        {
            let max_c = self.stations[st_idx].batch_spec.max_cycles_before_cip;
            BatchController::record_cycles_completed(
                max_c,
                &mut self.stations[st_idx].machine_state,
                family_id,
                1,
            );
        }

        let has_graph_downstream =
            self.has_pending_downstream_sample_consumer(station_id, sample_id);
        if !cancel_req && (followup_opt.is_some() || has_graph_downstream) {
            self.commit_task_produces(Some(done.task_id), now);
            self.release_task_supervision(done.task_id);
            if let Some(ti) = t_idx {
                self.tasks
                    .mark_completed(ti, done.started_by, done.setup_job_id, 0, now);
            }
            Inventory::clear_owner(&mut self.samples, sample_id, Some(station_id));
            self.completions.push(CompletionRecord {
                job_id: done.setup_job_id,
                task_id: Some(done.task_id),
                worker_id: done.started_by,
                station_id: Some(station_id),
                start_tick: done.task_start_tick,
                completed_tick: now,
                walk_ticks: done.walk_ticks,
                duration_ticks: done.setup_ticks,
                auto_ticks: done.total_auto_ticks,
            });
            if let Some(next_step) = followup_opt {
                self.enqueue_legacy_followup_step(
                    station_id, st_name, sample_id, &done, &next_step, now,
                );
            }
        } else {
            if let Some(ti) = t_idx {
                if cancel_req {
                    self.tasks
                        .request_cancel(ti, CancelStage::AwaitingUnloadForCancel);
                } else {
                    self.tasks
                        .mark_awaiting_unload(ti, station_id, sample_id, now);
                }
            }
            self.logs.record(
                now,
                "sample_ready",
                format!(
                    "[{}] {st_name} 运行结束，{sample_id} 停留输出位等待取回（设备保持占位）",
                    done.task_id
                ),
            );
        }
    }

    fn enqueue_legacy_followup_step(
        &mut self,
        station_id: StationId,
        st_name: &str,
        sample_id: SampleId,
        done: &AutonomousProcess,
        next_step: &crate::material::FollowupStep,
        now: SimTick,
    ) {
        let next_task_id = self.ids.alloc_task_id();
        self.tasks.push_node(lower_legacy_runtime_task(
            next_task_id,
            next_step.station_id,
            TaskKind::SampleProcess {
                sample_id,
                load_ticks: next_step.load_ticks,
                auto_ticks: next_step.auto_ticks,
                unload_ticks: next_step.unload_ticks,
                reagent_cost: next_step.reagent_cost,
                source_station: Some(station_id),
                followup: None,
            },
            None,
            true,
            now,
            Some(done.task_id),
        ));
        self.tasks.push_edge(PrecedenceEdge {
            from: done.task_id,
            to: next_task_id,
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        });
        self.logs.record(
            now,
            "step_unlocked",
            format!(
                "[{task}] {st_name}({station_id}) 工序完成（{sample_id} 滞留输出位），已解锁下游工序 [{next_task_id}] -> {next_st}",
                task = done.task_id,
                next_st = next_step.station_id
            ),
        );
    }

    pub(in crate::world) fn finish_autonomous_self_check(
        &mut self,
        station_id: StationId,
        st_name: &str,
        done: AutonomousProcess,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        self.commit_task_produces(Some(done.task_id), now);
        self.release_task_supervision(done.task_id);
        if let Some(ti) = self.tasks.index_of(done.task_id) {
            if let TaskNode::Atomic { spec, .. } = self.tasks.get(ti)
                && let Some(st_idx) = self.station_idx(station_id)
            {
                if spec.facility.role == FacilityRole::CleanInPlace {
                    BatchController::complete_cip(&mut self.stations[st_idx].machine_state);
                    self.logs.record(
                        now,
                        "cip_complete",
                        format!("{st_name}({station_id}) CIP 清洗完成，已恢复 CleanReady"),
                    );
                } else if spec.facility.family_id.is_some()
                    || self.stations[st_idx].batch_spec.max_cycles_before_cip > 0
                {
                    let max_c = self.stations[st_idx].batch_spec.max_cycles_before_cip;
                    let fam = spec.facility.family_id;
                    BatchController::record_cycles_completed(
                        max_c,
                        &mut self.stations[st_idx].machine_state,
                        fam,
                        1,
                    );
                }
            }
            self.tasks.mark_completed(
                ti,
                done.started_by,
                done.setup_job_id,
                end_penalty_milli,
                now,
            );
        }
        self.completions.push(CompletionRecord {
            job_id: done.setup_job_id,
            task_id: Some(done.task_id),
            worker_id: done.started_by,
            station_id: Some(station_id),
            start_tick: done.task_start_tick,
            completed_tick: now,
            walk_ticks: done.walk_ticks,
            duration_ticks: done.setup_ticks,
            auto_ticks: done.total_auto_ticks,
        });
        self.logs.record(
            now,
            "auto_complete",
            format!(
                "[{}] {st_name} 自动运行完成并释放（{}->{} tick）",
                done.task_id, done.auto_start_tick, now
            ),
        );
    }

    pub(in crate::world) fn tick_unattended_unbound(&mut self, now: SimTick) -> bool {
        let mut progressed = false;
        let mut finished = Vec::new();
        for (i, run) in self.unattended_unbound.iter_mut().enumerate() {
            if now <= run.started_tick {
                continue;
            }
            run.ticks_remaining = run.ticks_remaining.saturating_sub(1);
            if run.ticks_remaining == 0 {
                finished.push(i);
            }
        }
        for i in finished.into_iter().rev() {
            let run = self.unattended_unbound.remove(i);
            let Some(t_idx) = self.tasks.index_of(run.task_id) else {
                continue;
            };
            match eval_end_gates(&self.tasks, run.task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    self.commit_task_produces(Some(run.task_id), now);
                    let _ = self.apply_room_sanitize_if_needed(Some(run.task_id), None, now);
                    self.tasks.mark_completed(
                        t_idx,
                        WorkerId(0),
                        JobId(0),
                        soft_penalty_milli,
                        now,
                    );
                    self.completions.push(CompletionRecord {
                        job_id: JobId(0),
                        task_id: Some(run.task_id),
                        worker_id: WorkerId(0),
                        station_id: None,
                        start_tick: run.started_tick,
                        completed_tick: now,
                        walk_ticks: 0,
                        duration_ticks: run.total_ticks,
                        auto_ticks: run.total_ticks,
                    });
                    progressed = true;
                }
                GateOutcome::Wait(_) => {
                    self.unattended_unbound.push(run);
                    self.tasks
                        .mark_holding_end_gate(t_idx, None, None, None, now);
                }
                GateOutcome::HardExpired { predecessor, kind } => {
                    self.tasks.mark_expired(t_idx, predecessor, kind, now);
                    progressed = true;
                }
            }
        }
        progressed
    }
}
