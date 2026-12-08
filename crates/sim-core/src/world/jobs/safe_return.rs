use super::World;
use crate::ids::{TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, TOIL_GOTO_HOME_SLOT, TOIL_GOTO_REAGENT,
    TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, Toil, ToilAction, ToilCompleteMode,
};
use crate::record::CancellationRecord;
use crate::task::CancelStage;
use crate::time::SimTick;
use crate::world::{CommandOutcome, RejectReason};

pub(super) fn launch(world: &mut World, t_idx: usize, w_idx: usize, now: SimTick) {
    let task_id = world.tasks.get(t_idx).id;
    let station_id = world.tasks.get(t_idx).station_id;
    let worker_id = world.workers[w_idx].id;

    if let Some(old_job) = world.workers[w_idx].cur_job.take() {
        world.workers[w_idx].pather.stop_dead();
        if let Some(driver) = world.workers[w_idx].cur_driver.as_mut() {
            driver.ended = true;
        }
        world.workers[w_idx].cur_driver = None;
        // Release station reservation immediately since sample wasn't loaded yet!
        world.reservations.release_claimed_by(worker_id, old_job.id);
        if old_job.reagent_reserved > 0
            && let Some(reag) = world.reagent.as_mut()
        {
            reag.try_release_reservation(old_job.reagent_reserved)
                .expect("valid reagent reservation on safe return");
        }
    }

    world
        .tasks
        .request_cancel(t_idx, CancelStage::ReturningCarriedMaterials);

    let has_stranded_upstream = world.stranded_upstream_output(t_idx).is_some();
    if world.workers[w_idx].carried_sample.is_none() && !has_stranded_upstream {
        for smp in &mut world.samples {
            if smp.owner_task == Some(task_id) {
                smp.owner_task = None;
            }
        }
    }

    let mut toils = Vec::new();
    if let Some(smp_id) = world.workers[w_idx].carried_sample
        && let Some(s_idx) = world.sample_idx(smp_id)
    {
        let home_slot = world.samples[s_idx].home_slot;
        if let Some(sl_idx) = world.slot_idx(home_slot) {
            let home_pos = world.storage_slots[sl_idx].interaction_pos;
            toils.push(Toil {
                debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_PLACE_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::PlaceSampleHome {
                    sample_id: smp_id,
                    slot_id: home_slot,
                },
            });
        }
    }
    let carried_reag = world.workers[w_idx].carried_reagent;
    if carried_reag > 0
        && let Some(reag) = &world.reagent
    {
        let r_pos = reag.interaction_pos;
        toils.push(Toil {
            debug_name: TOIL_GOTO_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(r_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_RETURN_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(r_pos),
            action: ToilAction::ReturnReagent {
                amount: carried_reag,
            },
        });
    }

    let job_id = world.ids.alloc_job_id();
    let job = Job {
        id: job_id,
        kind: JobKind::SafeReturn,
        task_id: Some(task_id),
        target_station: station_id,
        walk_ticks: 0,
        duration_ticks: 0,
        start_tick: now,
        sample_id: world.workers[w_idx].carried_sample,
        reagent_reserved: 0,
        reagent_cost: 0,
    };
    let driver = JobDriver::start(&job, toils);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "cancel_requested",
        format!("任务 {task_id} 已请求取消：设备已释放，{worker_id} 正在安全退回携带物料"),
    );
    if let Some(cond) = world.settle_instant_and_zero_walk_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
        world.arbitrate_work(now);
    }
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
        if let Some((src_sid, sample_id)) = world.stranded_upstream_output(t_idx) {
            if let Some(s_idx) = world.sample_idx(sample_id) {
                world.samples[s_idx].owner_task = Some(task_id);
            }
            world
                .tasks
                .request_cancel(t_idx, CancelStage::SafeUnloadStrandedUpstream);
            world.logs.record(
                now,
                "cancel_requested",
                format!(
                    "[{task_id}] {worker_name}({worker_id}) 已退回试剂，继续卸载 {src_sid} 上的 {sample_id}"
                ),
            );
            return;
        }
        if let Some(smp_id) = job.sample_id
            && let Some(s_idx) = world.sample_idx(smp_id)
        {
            world.samples[s_idx].owner_task = None;
        } else {
            for smp in &mut world.samples {
                if smp.owner_task == Some(task_id) {
                    smp.owner_task = None;
                }
            }
        }
        world.tasks.mark_cancelled(t_idx, now);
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
            format!("[{task_id}] {worker_name}({worker_id}) 已安全退回携带物料并终结任务"),
        );
    }
}

pub(super) fn cancel_in_progress(task_id: TaskId) -> CommandOutcome {
    CommandOutcome::Rejected {
        reason: RejectReason::TaskAlreadyCancelling { task_id },
    }
}
