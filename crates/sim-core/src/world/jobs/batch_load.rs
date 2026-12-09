use super::World;
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::compiler::{
    BatchLoadCompileInput, BatchSampleLeg, ReagentPickupLeg, compile_batch_load_toils,
};
use crate::job::{Job, JobCondition, JobDriver, JobKind, JobLease};
use crate::material::{Inventory, SampleLocation};
use crate::task::{
    ActiveBatchRun, BatchController, BatchMemberRun, BatchProcessMode, SampleFlowSpec, TaskNode,
    TaskStatus,
};
use crate::time::SimTick;
use crate::world::CommandOutcome;
use crate::world::batch_exec::BatchCohortPlan;

pub(in crate::world) fn launch(
    world: &mut World,
    w_idx: usize,
    plan: &BatchCohortPlan,
    now: SimTick,
) -> (JobId, Vec<TaskId>) {
    let worker_id = world.workers[w_idx].id;
    let worker_name = world.workers[w_idx].name.clone();
    let station_id = plan.station_id;
    let st_idx = world.station_idx(station_id).expect("valid station");
    let st_inter = world.stations[st_idx].interaction_pos;
    let st_name = world.stations[st_idx].name.clone();

    let mut max_work_ticks = 0u64;
    let mut cold_extra_setup = 0u64;
    let job_id = world.ids.alloc_job_id();
    let mut lease_samples = Vec::new();
    let mut batch_members = Vec::new();
    for &tid in &plan.member_tasks {
        if let Some(TaskNode::Atomic { spec, .. }) = world.tasks.find_node(tid) {
            batch_members.push(BatchMemberRun {
                task_ref: Some(tid),
                units: spec.facility.batch.units.max(1),
                sample_id: match spec.material.sample_flow {
                    SampleFlowSpec::Single { sample_id, .. } => Some(sample_id),
                    SampleFlowSpec::None => None,
                },
                total_auto_ticks: spec.time.auto_ticks.max(1),
                ticks_remaining: spec.time.auto_ticks.max(1),
                released: false,
                available_in_chamber: false,
            });
            max_work_ticks = max_work_ticks.max(spec.time.work_ticks);
            let eff = BatchController::effective_setup_work_ticks(
                &world.stations[st_idx].batch_spec,
                &world.stations[st_idx].machine_state,
                spec.facility.role,
                spec.facility.family_id,
                spec.time.work_ticks,
            );
            cold_extra_setup = cold_extra_setup.max(eff.saturating_sub(spec.time.work_ticks));
            if let SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow {
                Inventory::claim_for_job(&mut world.samples, sample_id, job_id, Some(tid));
                lease_samples.push(sample_id);
            }
        }
    }
    let setup_ticks = max_work_ticks.saturating_add(cold_extra_setup).max(1);
    let reserved_reagents = world.reserve_job_reagents(&plan.consumes);
    let mut toils =
        build_batch_load_toils(world, plan, st_inter, setup_ticks, world.tray_space(w_idx));

    if world.stations[st_idx].equipment.operation.is_some() {
        prepare_defined_members(world, &mut toils, &mut batch_members);
        lease_samples = batch_members.iter().filter_map(|m| m.sample_id).collect();
    }
    if world.workers[w_idx].training.load_practice.is_some() {
        super::separate_changeover(&mut toils, crate::job::TOIL_BATCH_RUN, cold_extra_setup);
    }
    let lead_task = plan.member_tasks.first().copied();
    let attention_permille = world.task_attention_permille(lead_task);
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, None, now);
    debug_assert!(reserved, "batch_load::launch called while station busy");

    let job = Job {
        environment_impact: world.admitted_impact(lead_task, Some(station_id)),
        equipment_mode: lead_task
            .map(|t| world.admitted_mode(t, setup_ticks, batch_members[0].total_auto_ticks, 0)),
        id: job_id,
        kind: JobKind::BatchSetupLoad,
        task_id: lead_task,
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: setup_ticks,
        start_tick: now,
        lease: JobLease {
            tasks: batch_members.iter().filter_map(|m| m.task_ref).collect(),
            batch_members,
            station: Some(station_id),
            samples: lease_samples,
            reserved_reagents,
            attention_permille,
        },
    };
    let driver =
        JobDriver::start(&job, toils).with_operation(world.stations[st_idx].equipment.operation);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "batch_job_start",
        format!(
            "{worker_name}({worker_id}) 领受 {st_name}({station_id}) 批作业 {job_id}（{} 项/{} 单位，setup={setup_ticks}t）",
            plan.member_tasks.len(),
            plan.total_units
        ),
    );
    if let Some(cond) = world.settle_instant_and_zero_walk_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
    (job_id, plan.member_tasks.clone())
}

fn build_batch_load_toils(
    world: &World,
    plan: &BatchCohortPlan,
    st_inter: crate::GridPos,
    setup_ticks: u64,
    tray_capacity: u32,
) -> Vec<crate::job::Toil> {
    let reagents: Vec<ReagentPickupLeg> = plan
        .consumes
        .iter()
        .filter(|r| r.amount > 0)
        .filter_map(|r| {
            world
                .reagents
                .get(&r.reagent_id)
                .map(|led| ReagentPickupLeg {
                    reagent_id: r.reagent_id,
                    amount: r.amount,
                    interaction_pos: led.interaction_pos,
                })
        })
        .collect();
    let samples: Vec<BatchSampleLeg> = plan
        .member_tasks
        .iter()
        .filter_map(|&tid| {
            let TaskNode::Atomic { spec, .. } = world.tasks.find_node(tid)? else {
                return None;
            };
            let SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow else {
                return None;
            };
            let (pickup_pos, from_station_output) = world.sample_pickup_pos(sample_id)?;
            Some(BatchSampleLeg {
                sample_id,
                pickup_pos,
                from_station_output,
            })
        })
        .collect();
    compile_batch_load_toils(&BatchLoadCompileInput {
        station_id: plan.station_id,
        st_inter,
        setup_ticks,
        tray_capacity,
        samples: &samples,
        reagents: &reagents,
        consumes: &plan.consumes,
    })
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
    if job.task_id.is_none() {
        world.finish_direct_batch(worker_id, &job, condition, now);
        return;
    }
    if condition != JobCondition::Succeeded {
        abort_batch_setup(world, worker_id, &mut job, condition, was_moving, now);
        return;
    }

    let station_id = job.target_station.expect("BatchSetupLoad requires station");
    let st_idx = world.station_idx(station_id).expect("valid station");
    let mode = world.stations[st_idx].batch_spec.mode;
    let st_name = world.stations[st_idx].name.clone();

    let members = std::mem::take(&mut job.lease.batch_members);
    let family_id = job.equipment_mode.expect("admitted batch").family_id;
    let mut total_auto_ticks = 0u64;
    for member in &members {
        let tid = member.task_ref.expect("workflow member");
        let auto_t = member.total_auto_ticks;
        total_auto_ticks = match mode {
            BatchProcessMode::SerialBatch { .. } => total_auto_ticks.saturating_add(auto_t),
            BatchProcessMode::ParallelBatch | BatchProcessMode::Single => {
                total_auto_ticks.max(auto_t)
            }
        };
        if let Some(ti) = world.tasks.index_of(tid) {
            let expected = SimTick(now.0.saturating_add(total_auto_ticks));
            world
                .tasks
                .mark_autonomous(ti, worker_id, job.id, Some(station_id), now, expected);
        }
    }

    let process = world.ids.alloc_process_id();
    Inventory::handoff_to_batch(&mut world.samples, station_id, process);
    let explicit = world.stations[st_idx]
        .physical_mode
        .is_some_and(|m| m.start_trigger == crate::StartTrigger::ExplicitStart);
    world.stations[st_idx].active_batch = Some(ActiveBatchRun {
        member_ordinals: Vec::new(),
        operation: world.stations[st_idx].equipment.operation,
        id: process,
        awaiting_start: explicit,
        mode,
        family_id,
        started_by: worker_id,
        setup_job_id: job.id,
        batch_start_tick: job.start_tick,
        auto_start_tick: now,
        walk_ticks: job.walk_ticks,
        setup_ticks: job.duration_ticks,
        cur_member_idx: 0,
        ticks_remaining: total_auto_ticks,
        total_auto_ticks,
        members,
    });
    world.physical_events.push(
        now,
        crate::PhysicalEventKind::BatchLoaded {
            station: station_id,
            process,
        },
    );
    if explicit {
        let request = crate::PhysicalAction::StartRun {
            station_id,
            process_id: process,
            operator: worker_id,
            remote: false,
        };
        if matches!(
            world.submit_action_for(request, job.task_id),
            crate::CommandOutcome::Rejected { .. }
        ) {
            refuse_loaded_batch(world, &job, station_id, now);
            return;
        }
    } else {
        world.physical_events.push(
            now,
            crate::PhysicalEventKind::BatchStarted {
                station: station_id,
                process,
            },
        );
    }
    world.logs.record(
        now,
        "batch_auto_start",
        format!(
            "{worker_name}({worker_id}) 完成装机并启动 {st_name}({station_id}) 批运行（{} 项，预计总历时 {total_auto_ticks}t）",
            job.leased_tasks().len()
        ),
    );
}

fn abort_batch_setup(
    world: &mut World,
    worker_id: WorkerId,
    job: &mut Job,
    condition: JobCondition,
    was_moving: bool,
    now: SimTick,
) {
    world.release_job_reagent_reservations(job);
    for &tid in &job.lease.tasks {
        let keep_for_unload = world
            .tasks
            .find_node(tid)
            .and_then(TaskNode::atomic_status)
            .is_some_and(|s| {
                matches!(
                    s,
                    TaskStatus::Cancelling {
                        stage: crate::task::CancelStage::AwaitingUnloadForCancel
                            | crate::task::CancelStage::SafeUnloadStrandedUpstream,
                    }
                )
            });
        if keep_for_unload {
            continue;
        }
        Inventory::clear_owner_for_task(&mut world.samples, tid);
        if condition != JobCondition::Preempted
            && let Some(ti) = world.tasks.index_of(tid)
        {
            world.tasks.mark_cancelled(ti, now);
        }
    }
    if condition == JobCondition::Preempted {
        return;
    }
    world.cancellations.push(crate::record::CancellationRecord {
        task_id: job.task_id,
        job_id: Some(job.id),
        worker_id: Some(worker_id),
        station_id: job.target_station,
        cancelled_tick: now,
        was_moving,
    });
}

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
    let batch_tasks = world.workers[w_idx]
        .cur_job
        .as_ref()
        .map(|j| j.leased_tasks().to_vec())
        .unwrap_or_else(|| vec![task_id]);
    let stranded = collect_and_eject_staged_samples(world, station_id, job_id, worker_id, now);
    let carried_samples = Inventory::carried_samples_of(&world.samples, worker_id);
    if !carried_samples.is_empty() || world.workers[w_idx].total_carried_reagents() > 0 {
        let mut lead_idx = t_idx;
        for &tid in &batch_tasks {
            if !stranded.contains(&tid)
                && let Some(ti) = world.tasks.index_of(tid)
            {
                if lead_idx == t_idx && stranded.contains(&task_id) {
                    lead_idx = ti;
                }
                world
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
        .map(|s| (s.id, s.task_ref))
        .collect();
    let st = world.station_idx(sid).expect("known station");
    let mut room = world.stations[st]
        .output_capacity()
        .saturating_sub(Inventory::output_samples_of(&world.samples, sid).len());
    let mut retained = vec![];
    for (smp_id, owner_opt) in staged {
        if room > 0 {
            Inventory::move_to_station_output(&mut world.samples, smp_id, sid);
            room -= 1;
        } else {
            retained.push(BatchMemberRun {
                task_ref: owner_opt,
                units: 1,
                sample_id: Some(smp_id),
                total_auto_ticks: 0,
                ticks_remaining: 0,
                released: false,
                available_in_chamber: false,
            });
        }
        if let Some(tid) = owner_opt {
            stranded_tasks.push(tid);
            if let Some(ti) = world.tasks.index_of(tid) {
                world
                    .tasks
                    .request_cancel(ti, crate::task::CancelStage::AwaitingUnloadForCancel);
            }
        }
    }
    if !retained.is_empty() {
        let process = world.ids.alloc_process_id();
        Inventory::handoff_to_batch(&mut world.samples, sid, process);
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

fn refuse_loaded_batch(world: &mut World, job: &Job, station_id: crate::StationId, now: SimTick) {
    for &task in job.leased_tasks() {
        if let Some(idx) = world.tasks.index_of(task) {
            world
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

fn prepare_defined_members(
    world: &World,
    toils: &mut Vec<crate::Toil>,
    members: &mut [BatchMemberRun],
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
    members.sort_by_key(|m| m.sample_id);
}
