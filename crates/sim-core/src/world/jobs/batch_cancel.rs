use super::World;
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::JobCondition;
use crate::material::{Inventory, SampleLocation};
use crate::task::{ActiveBatchRun, BatchMemberRun};
use crate::time::SimTick;
use crate::world::CommandOutcome;

pub(super) fn cancel_in_progress(
    world: &mut World,
    t_idx: usize,
    w_idx: usize,
    task_id: TaskId,
    job_id: JobId,
    now: SimTick,
) -> CommandOutcome {
    let worker_id = world.workers[w_idx].id;
    let station_id = world.workers[w_idx]
        .cur_job
        .as_ref()
        .and_then(|j| j.target_station);
    let batch_tasks = {
        let leased = world.wf_job_leased_tasks(job_id).to_vec();
        if leased.is_empty() {
            vec![task_id]
        } else {
            leased
        }
    };
    let stranded = collect_and_eject_staged_samples(world, station_id, job_id, worker_id, now);
    let carried_samples = Inventory::carried_samples_of(&world.samples, worker_id);
    if !carried_samples.is_empty() || world.workers[w_idx].total_carried_reagents() > 0 {
        let mut lead_idx = t_idx;
        for &tid in &batch_tasks {
            if !stranded.contains(&tid)
                && let Some(ti) = world.expect_wf().tasks.index_of(tid)
            {
                if lead_idx == t_idx && stranded.contains(&task_id) {
                    lead_idx = ti;
                }
                world
                    .expect_wf_mut()
                    .tasks
                    .request_cancel(ti, crate::task::CancelStage::ReturningCarriedMaterials);
            }
        }
        super::safe_return::launch_for_tasks(world, lead_idx, w_idx, batch_tasks, now);
        return CommandOutcome::CancelRequested {
            task_id,
            current_tick: now,
        };
    }
    world.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
    let _ = stranded;
    world.arbitrate_work(now);
    CommandOutcome::Cancelled {
        task_id: Some(task_id),
        job_id: Some(job_id),
        cancelled_tick: now,
    }
}

fn collect_and_eject_staged_samples(
    world: &mut World,
    station_id: Option<crate::ids::StationId>,
    job_id: JobId,
    worker: WorkerId,
    now: SimTick,
) -> Vec<TaskId> {
    let mut stranded_tasks = Vec::new();
    let Some(sid) = station_id else {
        return stranded_tasks;
    };
    let staged: Vec<(crate::ids::SampleId, Option<TaskId>)> = world
        .samples
        .iter()
        .filter(|s| s.location == SampleLocation::InsideStation { station_id: sid })
        .map(|s| (s.id, world.wf_sample_task(s.id)))
        .collect();
    let st = world.station_idx(sid).expect("known station");
    let mut room = world.stations[st]
        .output_capacity()
        .saturating_sub(Inventory::output_samples_of(&world.samples, sid).len());
    let mut retained = vec![];
    let mut retained_bindings = std::collections::BTreeMap::new();
    for (smp_id, owner_opt) in staged {
        if room > 0 {
            Inventory::move_to_station_output(&mut world.samples, smp_id, sid);
            room -= 1;
        } else {
            let ord = retained.len();
            retained.push(BatchMemberRun {
                products: Default::default(),
                units: 1,
                sample_id: Some(smp_id),
                total_auto_ticks: 0,
                ticks_remaining: 0,
                released: false,
                available_in_chamber: false,
            });
            if let Some(tid) = owner_opt {
                retained_bindings.insert(
                    ord,
                    crate::world::workflow::BatchMemberBinding {
                        task_id: tid,
                        sample_id: Some(smp_id),
                        total_auto_ticks: 0,
                        completed_tick: None,
                        settled: false,
                    },
                );
            }
        }
        if let Some(tid) = owner_opt {
            stranded_tasks.push(tid);
            if let Some(ti) = world.expect_wf().tasks.index_of(tid) {
                world
                    .expect_wf_mut()
                    .tasks
                    .request_cancel(ti, crate::task::CancelStage::AwaitingUnloadForCancel);
            }
        }
    }
    if !retained.is_empty() {
        let process = world.ids.alloc_process_id();
        Inventory::handoff_to_batch(&mut world.samples, sid, process);
        if !retained_bindings.is_empty() {
            world.expect_wf_mut().batch_bindings.insert(
                process,
                crate::world::workflow::BatchTaskBinding {
                    station_id: sid,
                    started_by: worker,
                    setup_job_id: job_id,
                    batch_start_tick: now,
                    started_auto_tick: now,
                    walk_ticks: 0,
                    setup_ticks: 0,
                    members: retained_bindings,
                },
            );
        }
        world.stations[st].active_batch = Some(ActiveBatchRun {
            member_ordinals: Vec::new(),
            operation: world.stations[st].equipment.operation,
            id: process,
            awaiting_start: false,
            mode: world.stations[st].batch_spec.mode,
            family_id: None,
            started_by: worker,
            setup_job_id: job_id,
            batch_start_tick: now,
            auto_start_tick: now,
            walk_ticks: 0,
            setup_ticks: 0,
            cur_member_idx: 0,
            ticks_remaining: 0,
            total_auto_ticks: 0,
            members: retained,
        });
    }
    stranded_tasks
}

pub(super) fn refuse_loaded_batch(
    world: &mut World,
    member_tasks: &[TaskId],
    station_id: crate::StationId,
    now: SimTick,
) {
    for &task in member_tasks {
        if let Some(idx) = world.expect_wf().tasks.index_of(task) {
            world
                .expect_wf_mut()
                .tasks
                .request_cancel(idx, crate::CancelStage::AwaitingUnloadForCancel);
        }
    }
    world.logs.record(
        now,
        "batch_awaiting_start",
        format!("{station_id} 已装入，等待授权启动"),
    );
}

pub(super) fn prepare_defined_members(
    world: &World,
    toils: &mut Vec<crate::Toil>,
    members: &mut [(BatchMemberRun, TaskId)],
) {
    for toil in toils.iter_mut() {
        if let crate::ToilAction::PickupSample {
            sample_id,
            from_station_output: None,
        } = toil.action
            && let Some(i) = world.sample_idx(sample_id)
            && let SampleLocation::StorageSlot { slot_id } = world.samples[i].location
            && let Some(slot) = world.slot_idx(slot_id)
        {
            toil.default_duration = world.storage_slots[slot].transfer_ticks;
            toil.complete_mode = crate::ToilCompleteMode::Delay;
        }
    }
    let (stage, mut rest): (Vec<_>, Vec<_>) = std::mem::take(toils)
        .into_iter()
        .partition(|t| matches!(t.action, crate::ToilAction::StageSampleInStation { .. }));
    rest.extend(stage);
    *toils = rest;
    members.sort_by_key(|(m, _)| m.sample_id);
}
