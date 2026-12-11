use super::World;
use crate::ids::{SampleId, StationId, TaskId, WorkerId};
use crate::job::compiler::compile_safe_return_toils;
use crate::job::{Job, JobCondition, JobDriver, JobKind, JobLease, Toil};
use crate::material::Inventory;
use crate::record::CancellationRecord;
use crate::task::CancelStage;
use crate::time::SimTick;
use crate::world::{CommandOutcome, RejectReason};

fn build_safe_return_toils(
    world: &World,
    w_idx: usize,
    target_station: Option<StationId>,
    carried_samples: &[SampleId],
) -> Vec<Toil> {
    let mut sample_legs = Vec::new();
    for &smp_id in carried_samples {
        if let Some(s_idx) = world.sample_idx(smp_id)
            && let Some(sl_idx) = world.slot_idx(world.samples[s_idx].home_slot)
        {
            sample_legs.push((
                smp_id,
                world.samples[s_idx].home_slot,
                world.storage_slots[sl_idx].interaction_pos,
            ));
        }
    }
    let mut reagent_legs = Vec::new();
    for (&reagent_id, &amount) in &world.workers[w_idx].carried_reagents {
        if amount > 0
            && let Some(reag) = world.reagents.get(&reagent_id)
        {
            reagent_legs.push((reagent_id, amount, reag.interaction_pos));
        }
    }
    compile_safe_return_toils(target_station, &sample_legs, &reagent_legs)
}

fn prepend_egress(toils: &mut Vec<Toil>, exiting: Option<crate::GridPos>) {
    // Keep the active chamber's remaining dwell and egress path. Only after
    // arrival may the return job plan a new route or wait for a free slot.
    if let Some(exit) = exiting {
        toils.insert(
            0,
            Toil {
                debug_name: crate::job::TOIL_GOTO_INTERACTION.into(),
                complete_mode: crate::ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: None,
                target_pos: Some(exit),
                action: crate::ToilAction::None,
            },
        );
    }
}

pub(in crate::world) fn launch(world: &mut World, t_idx: usize, w_idx: usize, now: SimTick) {
    let task_id = world.expect_wf().tasks.get(t_idx).id();
    launch_for_tasks(world, t_idx, w_idx, vec![task_id], now);
}

pub(super) fn launch_for_tasks(
    world: &mut World,
    t_idx: usize,
    w_idx: usize,
    batch_tasks: Vec<TaskId>,
    now: SimTick,
) {
    let task_id = world.expect_wf().tasks.get(t_idx).id();
    let station_id = world.expect_wf().tasks.get(t_idx).effective_station();
    let worker_id = world.workers[w_idx].id;

    if let Some(mut old_job) = world.workers[w_idx].cur_job.take() {
        world.stop_or_exit(w_idx);
        if let Some(driver) = world.workers[w_idx].cur_driver.as_mut() {
            driver.ended = true;
        }
        world.workers[w_idx].cur_driver = None;
        world.reservations.release_claimed_by(worker_id, old_job.id);
        world.release_job_reagent_reservations(&mut old_job);
        world.wf_unbind_job(old_job.id);
    }

    let already_awaiting_unload = matches!(
        world.expect_wf().tasks.get(t_idx),
        crate::task::TaskNode::Atomic {
            status: crate::task::TaskStatus::Cancelling {
                stage: CancelStage::AwaitingUnloadForCancel,
            },
            ..
        }
    );
    if !already_awaiting_unload {
        world
            .expect_wf_mut()
            .tasks
            .request_cancel(t_idx, CancelStage::ReturningCarriedMaterials);
    }

    let lease_tasks = if batch_tasks.is_empty() {
        vec![task_id]
    } else {
        batch_tasks
    };
    let carried_samples = world.recovery_samples(worker_id, &lease_tasks);
    let unpicked_storage_owners: Vec<(SampleId, TaskId)> = world
        .samples
        .iter()
        .filter(|s| {
            matches!(
                s.location,
                crate::material::SampleLocation::StorageSlot { .. }
            )
        })
        .filter_map(|s| {
            world
                .wf_sample_task(s.id)
                .filter(|tid| lease_tasks.contains(tid))
                .map(|tid| (s.id, tid))
        })
        .collect();
    for (smp_id, tid) in unpicked_storage_owners {
        if let Some(si) = world.sample_idx(smp_id) {
            Inventory::release_claim(&mut world.samples[si]);
        }
        world.wf_clear_sample_task_matching(smp_id, Some(tid));
    }

    let mut toils = build_safe_return_toils(world, w_idx, station_id, &carried_samples);
    let exiting = world.workers[w_idx].pather.destination;
    prepend_egress(&mut toils, exiting);
    let job_id = world.ids.alloc_job_id();
    for &sample_id in &carried_samples {
        Inventory::claim_for_job(&mut world.samples, sample_id, job_id);
    }
    let job = Job {
        bench: None,
        finish: Default::default(),
        environment_impact: crate::EnvironmentImpact::Neutral,
        equipment_mode: None,
        id: job_id,
        kind: JobKind::SafeReturn,
        target_station: station_id,
        walk_ticks: 0,
        duration_ticks: 0,
        start_tick: now,
        lease: JobLease {
            batch_members: Vec::new(),
            station: None,
            samples: carried_samples,
            reserved_reagents: Vec::new(),
            attention_permille: 0,
        },
    };
    world.wf_bind_job_tasks(job_id, lease_tasks);
    let driver = JobDriver::start(&job, toils);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "cancel_requested",
        format!("任务 {task_id} 已请求取消：设备已释放，{worker_id} 正在安全退回携带物料"),
    );
    if exiting.is_none()
        && let Some(cond) = world.settle_workflow_launch_toils(w_idx, now)
    {
        world.cleanup_current_job(w_idx, cond, now);
        world.arbitrate_work(now);
    }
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

    for &sample in &job.lease.samples {
        let Some(si) = world.sample_idx(sample) else {
            continue;
        };
        if world.samples[si].claim == Some(crate::MaterialClaim::Job(job.id))
            && matches!(
                world.samples[si].location,
                crate::SampleLocation::StorageSlot { .. }
            )
        {
            Inventory::release_claim(&mut world.samples[si]);
        }
    }
    let affected = world.wf_job_leased_tasks(job.id).to_vec();
    for task_id in affected {
        let Some(t_idx) = world.expect_wf().tasks.index_of(task_id) else {
            continue;
        };
        if matches!(
            world.expect_wf().tasks.get(t_idx),
            crate::task::TaskNode::Atomic {
                status: crate::task::TaskStatus::Cancelling {
                    stage: CancelStage::AwaitingUnloadForCancel,
                },
                ..
            }
        ) {
            continue;
        }
        if let Some((src_sid, sample_id)) = world.stranded_upstream_output(t_idx) {
            world.wf_bind_sample_task(sample_id, Some(task_id));
            world
                .expect_wf_mut()
                .tasks
                .request_cancel(t_idx, CancelStage::SafeUnloadStrandedUpstream);
            world.logs.record(
                now,
                "cancel_requested",
                format!(
                    "[{task_id}] {worker_name}({worker_id}) 已退回试剂，继续卸载 {src_sid} 上的 {sample_id}"
                ),
            );
            continue;
        }
        for &smp_id in &job.lease.samples {
            world.wf_clear_sample_task_matching(smp_id, Some(task_id));
        }
        world.wf_clear_samples_for_task(task_id);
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
            format!("[{task_id}] {worker_name}({worker_id}) 已安全退回携带物料并终结任务"),
        );
    }
}

pub(super) fn cancel_in_progress(task_id: TaskId) -> CommandOutcome {
    CommandOutcome::Rejected {
        reason: RejectReason::TaskAlreadyCancelling { task_id },
    }
}

impl World {
    fn recovery_samples(&self, worker: WorkerId, tasks: &[TaskId]) -> Vec<SampleId> {
        let mut samples = Inventory::carried_samples_of(&self.samples, worker);
        samples.retain(|&id|tasks.iter().any(|&t|{
            matches!(self.wf().and_then(|wf| wf.tasks.find_node(t)),Some(crate::TaskNode::Atomic{spec,..}) if matches!(spec.material.sample_flow,crate::SampleFlowSpec::Single{sample_id,..} if id==sample_id))
        }));
        samples
    }
}
