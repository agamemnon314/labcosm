use super::World;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::{Job, JobCondition, JobKind, TOIL_MANUAL_CHECK};
use crate::record::CompletionRecord;
use crate::scenario::GridPos;
use crate::time::SimTick;
use crate::world::CommandOutcome;

pub(super) fn launch(
    world: &mut World,
    w_idx: usize,
    station_id: StationId,
    task_id: Option<TaskId>,
    duration_ticks: u64,
    steps: Vec<GridPos>,
    now: SimTick,
) -> (JobId, SimTick) {
    world.launch_station_delay_job(
        w_idx,
        station_id,
        task_id,
        JobKind::ManualCheck,
        TOIL_MANUAL_CHECK,
        duration_ticks,
        0,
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
    {
        world.tasks.mark_completed(t_idx, worker_id, job.id, now);
    }
    let st_name = world.stations[world
        .station_idx(job.target_station)
        .expect("valid station")]
    .name
    .clone();
    world.completions.push(CompletionRecord {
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
    world.logs.record(
        now,
        "job_complete",
        format!(
            "{worker_name}({worker_id}) 完成检查 {st_name}（{}, {}->{} tick），人员与设备已释放",
            job.id, job.start_tick, now
        ),
    );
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
