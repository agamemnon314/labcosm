use super::World;
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, TOIL_GOTO_INTERACTION, TOIL_UNBOUND_WORK,
    Toil, ToilAction, ToilCompleteMode,
};
use crate::record::CompletionRecord;
use crate::scenario::GridPos;
use crate::time::SimTick;
use crate::world::CommandOutcome;

pub(in crate::world) fn launch(
    world: &mut World,
    w_idx: usize,
    task_id: TaskId,
    work_pos: Option<GridPos>,
    duration_ticks: u64,
    now: SimTick,
) -> (JobId, SimTick) {
    launch_with_reagents(world, w_idx, task_id, work_pos, duration_ticks, true, now)
}

pub(in crate::world) fn launch_coop_coworker(
    world: &mut World,
    w_idx: usize,
    task_id: TaskId,
    work_pos: Option<GridPos>,
    duration_ticks: u64,
    now: SimTick,
) -> (JobId, SimTick) {
    launch_with_reagents(world, w_idx, task_id, work_pos, duration_ticks, false, now)
}

fn launch_with_reagents(
    world: &mut World,
    w_idx: usize,
    task_id: TaskId,
    work_pos: Option<GridPos>,
    duration_ticks: u64,
    consume_reagents: bool,
    now: SimTick,
) -> (JobId, SimTick) {
    let worker_id = world.workers[w_idx].id;
    let worker_name = world.workers[w_idx].name.clone();
    let dest = work_pos.unwrap_or(world.workers[w_idx].pos);
    let consumes = if consume_reagents {
        world.task_consumes_and_produces(Some(task_id)).0
    } else {
        Vec::new()
    };
    let reserved_reagents = world.reserve_job_reagents(&consumes);
    let attention_permille = world.task_attention_permille(Some(task_id));
    let job_id = world.ids.alloc_job_id();

    let mut toils = Vec::new();
    world.append_reagent_pickup_toils(&mut toils, None, &consumes);
    toils.push(Toil {
        debug_name: TOIL_GOTO_INTERACTION.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: None,
        target_pos: Some(dest),
        action: ToilAction::None,
    });
    world.append_reagent_consume_toils(&mut toils, None, Some(dest), &consumes);
    toils.push(Toil {
        debug_name: TOIL_UNBOUND_WORK.to_owned(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: duration_ticks,
        target_station: None,
        target_pos: Some(dest),
        action: ToilAction::None,
    });

    let job = Job {
        bench: None,
        finish: if consume_reagents {
            world.admitted_finish(Some(task_id), None)
        } else {
            Default::default()
        },
        environment_impact: world.admitted_impact(Some(task_id), None),
        equipment_mode: None,
        id: job_id,
        kind: JobKind::UnboundWork,
        target_station: None,
        walk_ticks: 0,
        duration_ticks,
        start_tick: now,
        lease: JobLease {
            batch_members: Vec::new(),
            station: None,
            samples: Vec::new(),
            reserved_reagents,
            attention_permille,
        },
    };
    world.wf_bind_job_tasks(job_id, vec![task_id]);
    let driver = JobDriver::start(&job, toils);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "unbound_job_start",
        format!("[{task_id}] {worker_name}({worker_id}) 接取独立作业（{job_id}, 工时 {duration_ticks}t）"),
    );
    if let Some(cond) = world.settle_workflow_launch_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
    (job_id, SimTick(now.0.saturating_add(duration_ticks)))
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
        world.expect_wf_mut().tasks.mark_completed(
            t_idx,
            worker_id,
            job.id,
            end_penalty_milli,
            now,
        );
    }
    world.completions.push(CompletionRecord {
        job_id: job.id,
        task_id: job_task,
        worker_id,
        station_id: None,
        start_tick: job.start_tick,
        completed_tick: now,
        walk_ticks: job.walk_ticks,
        duration_ticks: job.duration_ticks,
        auto_ticks: 0,
    });
    world.logs.record(
        now,
        "unbound_complete",
        format!(
            "{worker_name}({worker_id}) 完成独立作业（{}, {}->{} tick）",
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
