use super::World;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::{Job, JobCondition, JobKind, TOIL_AUTONOMOUS_SETUP};
use crate::scenario::GridPos;
use crate::station::{ProcessRun, ProcessStage};
use crate::time::SimTick;
use crate::world::CommandOutcome;

impl World {
    /// The action gate has already checked both resources and the path.
    pub(in crate::world) fn start_physical_self_check(
        &mut self,
        operator: WorkerId,
        station_id: StationId,
        setup_ticks: u64,
        auto_ticks: u64,
    ) -> CommandOutcome {
        let i = self.worker_idx(operator).expect("checked operator");
        let s = self.station_idx(station_id).expect("checked station");
        let steps = self
            .nav
            .find_path(
                &mut self.path_ws.0,
                self.workers[i].pos,
                self.stations[s].interaction_pos,
            )
            .expect("checked interaction position");
        let start_tick = self.now_tick();
        let (job_id, expected_end_tick) = launch(
            self,
            i,
            station_id,
            None,
            setup_ticks,
            auto_ticks,
            steps,
            start_tick,
        );
        let mode = crate::EquipmentModeSpec::immediate(setup_ticks, auto_ticks, 0);
        self.workers[i]
            .cur_job
            .as_mut()
            .expect("setup started")
            .equipment_mode = Some(mode);
        CommandOutcome::Accepted {
            job_id,
            start_tick,
            expected_end_tick,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn launch(
    world: &mut World,
    w_idx: usize,
    station_id: StationId,
    task_id: Option<TaskId>,
    setup_ticks: u64,
    auto_ticks: u64,
    steps: Vec<GridPos>,
    now: SimTick,
) -> (JobId, SimTick) {
    let result = world.launch_station_delay_job(
        w_idx,
        station_id,
        task_id,
        JobKind::AutonomousSetup,
        TOIL_AUTONOMOUS_SETUP,
        setup_ticks,
        auto_ticks,
        steps,
        now,
    );
    if let Some(task) = task_id {
        let mode = world.admitted_mode(task, setup_ticks, auto_ticks, 0);
        if let Some(job) = world.workers[w_idx].cur_job.as_mut() {
            job.equipment_mode = Some(mode);
        }
    }
    result
}

fn begin_unbound_process(
    world: &mut World,
    worker_id: WorkerId,
    job: Job,
    mode: crate::EquipmentModeSpec,
    now: SimTick,
) {
    let station = job.target_station.expect("setup target");
    let idx = world.station_idx(station).expect("checked target");
    let process = world.ids.alloc_process_id();
    world.stations[idx].stage_load(
        ProcessRun {
            thermal: None,
            products: job.finish.products,
            operation: None,
            environment_impact: job.environment_impact,
            id: process,
            stage: ProcessStage::Loaded,
            mode,
            ticks_remaining: mode.auto_ticks,
            started_by: worker_id,
            setup_job_id: job.id,
            auto_start_tick: now,
            walk_ticks: job.walk_ticks,
            sample_id: None,
        },
        now,
    );
    world.physical_events.push(
        now,
        crate::PhysicalEventKind::ProcessStarted { station, process },
    );
}

pub(super) fn on_end(
    world: &mut World,
    worker_id: WorkerId,
    worker_name: &str,
    mut job: Job,
    condition: JobCondition,
    was_moving: bool,
    now: SimTick,
) {
    if condition != JobCondition::Succeeded {
        world.abort_job_before_pickup(worker_id, worker_name, &mut job, condition, was_moving, now);
        return;
    }

    if world.wf_job_task(job.id).is_none()
        && let Some(mode) = job.equipment_mode
    {
        begin_unbound_process(world, worker_id, job, mode, now);
        return;
    }
    if let Some(task_id) = world.wf_job_task(job.id)
        && let Some(t_idx) = world.expect_wf().tasks.index_of(task_id)
        && let Some(mode) = job.equipment_mode
    {
        let auto_ticks = mode.auto_ticks;
        let att_permille = job.lease.attention_permille;
        let station_id = job.target_station.expect("AutonomousSetup has station");
        let st_idx = world.station_idx(station_id).expect("valid target station");
        let st_name = world.stations[st_idx].name.clone();
        let expected_end = SimTick(now.0.saturating_add(auto_ticks));
        world.expect_wf_mut().tasks.mark_autonomous(
            t_idx,
            worker_id,
            job.id,
            Some(station_id),
            now,
            expected_end,
        );
        let process_id = world.ids.alloc_process_id();
        if att_permille > 0
            && att_permille < 1000
            && let Some(wi) = world.worker_idx(worker_id)
        {
            world.workers[wi].supervise(process_id, att_permille);
        }
        world.expect_wf_mut().process_bindings.insert(
            process_id,
            crate::world::workflow::ProcessTaskBinding {
                task_id,
                station_id,
                worker_id,
                setup_job_id: job.id,
                task_start_tick: job.start_tick,
                started_auto_tick: now,
                walk_ticks: job.walk_ticks,
                load_ticks: mode.load_ticks,
                auto_ticks,
                sample_id: None,
                completed_tick: None,
                settled: false,
            },
        );
        world.stations[st_idx].stage_load(
            ProcessRun {
                thermal: None,
                products: job.finish.products,
                operation: None,
                environment_impact: job.environment_impact,
                id: process_id,
                stage: ProcessStage::Loaded,
                mode,
                ticks_remaining: auto_ticks,
                started_by: worker_id,
                setup_job_id: job.id,
                auto_start_tick: now,
                walk_ticks: job.walk_ticks,
                sample_id: None,
            },
            now,
        );
        world.physical_events.push(
            now,
            crate::PhysicalEventKind::ProcessStarted {
                station: station_id,
                process: process_id,
            },
        );
        world.logs.record(
            now,
            "auto_start",
            format!(
                "[{task_id}] {worker_name}({worker_id}) 已完成启动并释放；{st_name} 进入独立自动运行（{auto_ticks} ticks，预计 t={expected_end} 完工）"
            ),
        );
    }
}

pub(super) fn cancel_in_progress(
    world: &mut World,
    t_idx: usize,
    w_idx: usize,
    task_id: TaskId,
    job_id: JobId,
    now: SimTick,
) -> CommandOutcome {
    if world.workers[w_idx].total_carried_reagents() > 0 {
        super::safe_return::launch(world, t_idx, w_idx, now);
        return CommandOutcome::CancelRequested {
            task_id,
            current_tick: now,
        };
    }
    world.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
    world.arbitrate_work(now);
    CommandOutcome::Cancelled {
        task_id: Some(task_id),
        job_id: Some(job_id),
        cancelled_tick: now,
    }
}
