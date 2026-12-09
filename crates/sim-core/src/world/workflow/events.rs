use super::super::World;
use crate::material::Inventory;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{
    PrecedenceEdge, PrecedenceKind, TaskKind, WindowPolicy, lower_legacy_runtime_task,
};
use crate::{AutonomousProcess, CancelStage, CompletionRecord, SampleId, SimTick, StationId};

impl World {
    /// Called once per terminal physical event, before deciding whether the order may close.
    pub(in crate::world) fn on_process_completed(
        &mut self,
        st: usize,
        event: crate::PhysicalEventKind,
        now: SimTick,
    ) -> bool {
        let crate::PhysicalEventKind::ProcessPhysicallyCompleted { station, process } = event
        else {
            return false;
        };
        let Some(p) = self.stations[st]
            .autonomous_process
            .as_ref()
            .filter(|p| p.id == process)
        else {
            return false;
        };
        let Some(task) = p.task_ref else {
            return self.release_finished_process(st, false);
        };
        if self.cancellation_requested(task) {
            return self.accept_finished_process(st, 0, now);
        }
        match eval_end_gates(&self.tasks, task, now) {
            GateOutcome::Open { soft_penalty_milli } => {
                self.accept_finished_process(st, soft_penalty_milli, now)
            }
            GateOutcome::Wait(_) => {
                if let Some(i) = self.tasks.index_of(task) {
                    self.tasks
                        .mark_holding_end_gate(i, Some(station), None, None, now);
                }
                self.logs.record(
                    now,
                    "holding_end_gate",
                    format!("[{task}] {station} 运行达终点，等待 EE/SE 终点门控"),
                );
                false
            }
            GateOutcome::HardExpired { predecessor, kind } => {
                self.release_finished_process(st, true);
                self.release_task_supervision(task);
                if let Some(i) = self.tasks.index_of(task) {
                    self.tasks.mark_expired(i, predecessor, kind, now);
                }
                true
            }
        }
    }

    pub(in crate::world) fn accept_finished_process(
        &mut self,
        st: usize,
        penalty: i64,
        now: SimTick,
    ) -> bool {
        let station = self.stations[st].id;
        let Some(done) = self.stations[st]
            .autonomous_process
            .as_ref()
            .and_then(|p| p.legacy_view())
        else {
            return false;
        };
        let name = self.stations[st].name.clone();
        self.release_finished_process(st, false);
        if let Some(sample) = done.sample_id {
            self.finish_autonomous_sample_run(station, &name, sample, done, now);
        } else {
            self.finish_autonomous_self_check(station, &name, done, penalty, now);
        }
        true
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
        let followup_opt = self.workflow_followup(done.task_id);
        let cancel_req = self.cancellation_requested(done.task_id);
        let has_graph_downstream =
            self.has_pending_downstream_sample_consumer(station_id, sample_id);
        if !cancel_req
            && (followup_opt.is_some() || has_graph_downstream)
            && matches!(
                self.samples[self.sample_idx(sample_id).expect("loaded")].location,
                crate::SampleLocation::StationOutput { .. }
            )
        {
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
            let location = if self.process(station_id).is_some() {
                "腔内"
            } else {
                "输出位"
            };
            self.logs.record(
                now,
                "sample_ready",
                format!(
                    "[{}] {st_name} 运行结束，{sample_id} 停留{location}等待取回（设备保持占位）",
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
