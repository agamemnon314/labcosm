use super::World;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::{Job, JobCondition, JobKind, TOIL_AUTONOMOUS_SETUP};
use crate::scenario::GridPos;
use crate::station::AutonomousProcess;
use crate::task::TaskKind;
use crate::time::SimTick;
use crate::world::CommandOutcome;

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
    world.launch_station_delay_job(
        w_idx,
        station_id,
        task_id,
        JobKind::AutonomousSetup,
        TOIL_AUTONOMOUS_SETUP,
        setup_ticks,
        auto_ticks,
        steps,
        now,
    )
}

pub(super) fn on_end(
    world: &mut World,
    worker_id: WorkerId,
    worker_name: &str,
    job: Job,
    condition: JobCondition,
    was_moving: bool,
    now: SimTick,
) {
    if condition != JobCondition::Succeeded {
        world.abort_job_before_pickup(worker_id, worker_name, &job, condition, was_moving, now);
        return;
    }

    if let Some(task_id) = job.task_id
        && let Some(t_idx) = world.tasks.index_of(task_id)
        && let TaskKind::AutonomousSelfCheck {
            setup_ticks,
            auto_ticks,
        } = world.tasks.get(t_idx).kind
    {
        let st_idx = world
            .station_idx(job.target_station)
            .expect("valid target station");
        let st_name = world.stations[st_idx].name.clone();
        world.tasks.mark_autonomous(t_idx, worker_id, job.id, now);
        world.stations[st_idx].autonomous_process = Some(AutonomousProcess {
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
        world.logs.record(
            now,
            "auto_start",
            format!(
                "[{task_id}] {worker_name}({worker_id}) 已完成启动并释放；{st_name} 进入独立自动运行（{auto_ticks} ticks，预计 t={} 完工）",
                SimTick(now.0.saturating_add(auto_ticks))
            ),
        );
    }
}

pub(super) fn cancel_in_progress(
    world: &mut World,
    w_idx: usize,
    task_id: TaskId,
    job_id: JobId,
    now: SimTick,
) -> CommandOutcome {
    world.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
    world.arbitrate_work(now);
    CommandOutcome::Cancelled {
        task_id: Some(task_id),
        job_id: Some(job_id),
        cancelled_tick: now,
    }
}
