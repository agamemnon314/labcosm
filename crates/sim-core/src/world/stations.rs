use super::World;
use crate::ids::{SampleId, StationId};
use crate::material::Inventory;
use crate::record::CompletionRecord;
use crate::station::AutonomousProcess;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{
    CancelStage, PrecedenceEdge, PrecedenceKind, SampleFlowSpec, TaskKind, TaskNode, WindowPolicy,
    lower_legacy_runtime_task,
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
            if proc.holding_end_gate || now <= proc.auto_start_tick {
                continue;
            }
            proc.ticks_remaining = proc.ticks_remaining.saturating_sub(1);
            proc.ticks_spent = proc.ticks_spent.saturating_add(1);
            if proc.ticks_remaining > 0 {
                continue;
            }

            let task_id = proc.task_id;
            let sample_id = proc.sample_id;
            if let Some(smp_id) = sample_id {
                let done = self.stations[st_idx]
                    .autonomous_process
                    .take()
                    .expect("autonomous_process checked Some");
                let st_name = self.stations[st_idx].name.clone();
                self.finish_autonomous_sample_run(station_id, &st_name, smp_id, done, now);
                freed = true;
                continue;
            }

            match eval_end_gates(&self.tasks, task_id, now) {
                GateOutcome::Open { soft_penalty_milli } => {
                    let done = self.stations[st_idx]
                        .autonomous_process
                        .take()
                        .expect("autonomous_process checked Some");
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
                    proc.holding_end_gate = true;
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
                    let _ = self.stations[st_idx].autonomous_process.take();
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
        Inventory::move_to_station_output(&mut self.samples, sample_id, station_id);

        let t_idx = self.tasks.index_of(done.task_id);
        let (followup_opt, cancel_req) =
            t_idx.map_or((None, false), |ti| match self.tasks.get(ti) {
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
                ),
                TaskNode::Composite { .. } => (None, false),
            });

        if !cancel_req && let Some(next_step) = followup_opt {
            self.commit_task_produces(Some(done.task_id), now);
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

    pub(in crate::world) fn finish_autonomous_self_check(
        &mut self,
        station_id: StationId,
        st_name: &str,
        done: AutonomousProcess,
        end_penalty_milli: i64,
        now: SimTick,
    ) {
        self.commit_task_produces(Some(done.task_id), now);
        if let Some(ti) = self.tasks.index_of(done.task_id) {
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
}
