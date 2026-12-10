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

#[allow(clippy::too_many_arguments)]
pub(super) fn on_end(
    world: &mut World,
    worker_id: WorkerId,
    worker_name: &str,
    mut job: Job,
    condition: JobCondition,
    was_moving: bool,
    end_penalty_milli: i64,
    now: SimTick,
) {
    if condition != JobCondition::Succeeded {
        world.abort_job_before_pickup(worker_id, worker_name, &mut job, condition, was_moving, now);
        return;
    }

    let job_task = world.wf_job_task(job.id);
    if let Some(task_id) = job_task
        && let Some(t_idx) = world.expect_wf().tasks.index_of(task_id)
    {
        world.commit_task_produces(Some(task_id), now);
        world.expect_wf_mut().tasks.mark_completed(
            t_idx,
            worker_id,
            job.id,
            end_penalty_milli,
            now,
        );
    }
    let station_id = job.target_station.expect("ManualCheck requires station");
    let st_idx = world.station_idx(station_id).expect("valid station");
    let st_name = world.stations[st_idx].name.clone();
    if let Some(tid) = job_task
        && let Some(crate::task::TaskNode::Atomic { spec, .. }) =
            world.wf().and_then(|wf| wf.tasks.find_node(tid)).cloned()
    {
        if spec.facility.role == crate::task::FacilityRole::RoomSanitize {
            world.commit_room_impact(tid, job.environment_impact, now);
        } else if spec.facility.role == crate::task::FacilityRole::CleanInPlace {
            crate::task::BatchController::complete_cip(&mut world.stations[st_idx].machine_state);
            world.logs.record(
                now,
                "cip_complete",
                format!("{st_name}({station_id}) CIP 清洗完成，已恢复 CleanReady"),
            );
        } else if spec.facility.family_id.is_some()
            || world.stations[st_idx].batch_spec.max_cycles_before_cip > 0
        {
            let max_c = world.stations[st_idx].batch_spec.max_cycles_before_cip;
            crate::task::BatchController::record_cycles_completed(
                max_c,
                &mut world.stations[st_idx].machine_state,
                spec.facility.family_id,
                1,
            );
        }
    }
    world.completions.push(CompletionRecord {
        job_id: job.id,
        task_id: job_task,
        worker_id,
        station_id: Some(station_id),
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
