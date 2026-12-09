use super::super::World;
use super::settlement::Origin;
use crate::task::{
    PrecedenceEdge, PrecedenceKind, TaskKind, WindowPolicy, lower_legacy_runtime_task,
};
use crate::{CompletionRecord, ProcessRun, SampleId, SimTick, StationId, TaskId};

impl World {
    pub(in crate::world) fn observe_process(
        &mut self,
        station: StationId,
        run: &ProcessRun,
        now: SimTick,
    ) {
        let Some(task) = run.task_ref else {
            return;
        };
        let record = CompletionRecord {
            job_id: run.setup_job_id,
            task_id: Some(task),
            worker_id: run.started_by,
            station_id: Some(station),
            start_tick: run.task_start_tick,
            completed_tick: now,
            walk_ticks: run.walk_ticks,
            duration_ticks: run.mode.load_ticks,
            auto_ticks: run.mode.auto_ticks,
        };
        let name = &self.stations[self.station_idx(station).expect("station")].name;
        if run.sample_id.is_none() {
            self.logs.record(
                now,
                "auto_complete",
                format!(
                    "[{task}] {name} 自动运行完成并释放（{}->{} tick）",
                    run.auto_start_tick, now
                ),
            );
        }
        self.observe_ready(Origin::Process(run.id), run.sample_id, record, now);
    }

    pub(super) fn enqueue_legacy_followup_step(
        &mut self,
        station_id: StationId,
        st_name: &str,
        sample_id: SampleId,
        task: TaskId,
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
            Some(task),
        ));
        self.tasks.push_edge(PrecedenceEdge {
            from: task,
            to: next_task_id,
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        });
        let location = if self.sample_idx(sample_id).is_some_and(|s| {
            matches!(
                self.samples[s].location,
                crate::SampleLocation::StationOutput { .. }
            )
        }) {
            "滞留输出位"
        } else {
            "已交接"
        };
        self.logs.record(
            now,
            "step_unlocked",
            format!(
                "[{task}] {st_name}({station_id}) 工序完成（{sample_id} {location}），已解锁下游工序 [{next_task_id}] -> {next_st}",
                next_st = next_step.station_id
            ),
        );
    }
}
