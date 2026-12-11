use super::World;
use crate::ids::{SampleId, StationId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION,
    TOIL_PLACE_SAMPLE, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::material::Inventory;
use crate::record::{CancellationRecord, CompletionRecord};
use crate::task::{CancelStage, TaskNode};
use crate::time::SimTick;
use crate::world::CommandOutcome;

#[allow(clippy::too_many_arguments)]
pub(super) fn launch(
    world: &mut World,
    w_idx: usize,
    task_id: TaskId,
    station_id: StationId,
    sample_id: SampleId,
    unload_ticks: u64,
    attention_permille: u16,
    now: SimTick,
) {
    let worker_id = world.workers[w_idx].id;
    let worker_name = world.workers[w_idx].name.clone();
    let st_idx = world.station_idx(station_id).expect("valid station");
    let st_inter = world.stations[st_idx].interaction_pos;
    let st_name = world.stations[st_idx].name.clone();
    let s_idx = world.sample_idx(sample_id).expect("valid sample");
    let home_slot = world.samples[s_idx].home_slot;
    let home_pos =
        world.storage_slots[world.slot_idx(home_slot).expect("valid slot")].interaction_pos;

    let job_id = world.ids.alloc_job_id();
    Inventory::claim_for_job(&mut world.samples, sample_id, job_id);
    world.wf_bind_sample_task(sample_id, Some(task_id));
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, None, now);
    debug_assert!(
        reserved,
        "sample_unload::launch called while station reserved"
    );

    let toils = vec![
        Toil {
            debug_name: TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::None,
        },
        Toil {
            debug_name: TOIL_UNLOAD_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: unload_ticks,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::UnloadSampleFromOutput {
                sample_id,
                station_id,
            },
        },
        Toil {
            debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: Some(station_id),
            target_pos: Some(home_pos),
            action: ToilAction::None,
        },
        Toil {
            debug_name: TOIL_PLACE_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: Some(station_id),
            target_pos: Some(home_pos),
            action: ToilAction::PlaceSampleHome {
                sample_id,
                slot_id: home_slot,
            },
        },
    ];

    let job = Job {
        bench: None,
        finish: Default::default(),
        environment_impact: crate::EnvironmentImpact::ShedsParticles,
        equipment_mode: None,
        id: job_id,
        kind: JobKind::SampleUnloadReturn,
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: unload_ticks,
        start_tick: now,
        lease: JobLease {
            batch_members: Vec::new(),
            station: Some(station_id),
            samples: vec![sample_id],
            reserved_reagents: Vec::new(),
            attention_permille: attention_permille.min(1000),
        },
    };
    world.wf_bind_job_tasks(job_id, vec![task_id]);
    let driver = JobDriver::start(&job, toils);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "unload_start",
        format!("[{task_id}] {worker_name}({worker_id}) 前往 {st_name} 卸载 {sample_id} 并送回 {home_slot}"),
    );
    if let Some(cond) = world.settle_workflow_launch_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn on_end(
    world: &mut World,
    worker_id: WorkerId,
    worker_name: &str,
    mut job: Job,
    condition: JobCondition,
    was_moving: bool,
    _end_penalty_milli: i64,
    now: SimTick,
) {
    if condition != JobCondition::Succeeded {
        world.abort_job_before_pickup(worker_id, worker_name, &mut job, condition, was_moving, now);
        return;
    }

    if let Some(task_id) = world.wf_job_task(job.id)
        && let Some(t_idx) = world.expect_wf().tasks.index_of(task_id)
    {
        let cancel_req = match world.expect_wf().tasks.get(t_idx) {
            TaskNode::Atomic {
                cancel_requested, ..
            } => *cancel_requested,
            TaskNode::Composite { .. } => false,
        };
        if let Some(smp_id) = job.primary_sample() {
            Inventory::clear_owner(&mut world.samples, smp_id, None);
            world.wf_clear_sample_task_matching(smp_id, Some(task_id));
            if world.reject_compromised_return(t_idx, smp_id, now) {
                world.discard_settlement(task_id);
                return;
            }
        }
        if cancel_req {
            world.discard_settlement(task_id);
            world.expect_wf_mut().tasks.mark_cancelled(t_idx, now);
            world.cancellations.push(CancellationRecord {
                task_id: Some(task_id),
                job_id: Some(job.id),
                worker_id: Some(worker_id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving: false,
            });
            world.logs.record(
                now,
                "job_cancelled",
                format!("[{task_id}] {worker_name}({worker_id}) 已完成样品归位收尾并取消任务"),
            );
        } else {
            let (setup_ticks, auto_ticks, started) = match world.expect_wf().tasks.get(t_idx) {
                TaskNode::Atomic {
                    spec, created_tick, ..
                } => (spec.time.work_ticks, spec.time.auto_ticks, *created_tick),
                TaskNode::Composite { .. } => (job.duration_ticks, 0, job.start_tick),
            };
            world.settle_return(
                CompletionRecord {
                    job_id: job.id,
                    task_id: Some(task_id),
                    worker_id,
                    station_id: job.target_station,
                    start_tick: started,
                    completed_tick: now,
                    walk_ticks: 0,
                    duration_ticks: setup_ticks,
                    auto_ticks,
                },
                now,
            );
            if !matches!(
                world.expect_wf().tasks.get(t_idx).atomic_status(),
                Some(crate::TaskStatus::Completed { .. })
            ) {
                return;
            }
            world.logs.record(
                now,
                "sample_complete",
                format!(
                    "[{task_id}] {worker_name}({worker_id}) 已将样本送回样本架，任务完成（t={now}）"
                ),
            );
        }
    }
}

pub(super) fn cancel_in_progress(
    world: &mut World,
    t_idx: usize,
    task_id: TaskId,
    now: SimTick,
) -> CommandOutcome {
    world
        .expect_wf_mut()
        .tasks
        .request_cancel(t_idx, CancelStage::UnloadingAndReturning);
    world.logs.record(
        now,
        "cancel_requested",
        format!("任务 {task_id} 已请求取消：完成样品送回存储位后终结"),
    );
    CommandOutcome::CancelRequested {
        task_id,
        current_tick: now,
    }
}
