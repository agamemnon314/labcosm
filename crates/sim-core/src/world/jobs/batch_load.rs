use super::World;
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, TOIL_BATCH_RUN, TOIL_GOTO_INTERACTION, TOIL_GOTO_SAMPLE,
    TOIL_PICKUP_SAMPLE, TOIL_STAGE_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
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
    for &tid in &plan.member_tasks {
        if let Some(TaskNode::Atomic { spec, .. }) = world.tasks.find_node(tid) {
            max_work_ticks = max_work_ticks.max(spec.time.work_ticks);
            let eff = BatchController::effective_setup_work_ticks(
                &world.stations[st_idx].batch_spec,
                &world.stations[st_idx].machine_state,
                spec,
            );
            cold_extra_setup = cold_extra_setup.max(eff.saturating_sub(spec.time.work_ticks));
            if let SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow {
                Inventory::bind_owner(&mut world.samples, sample_id, tid);
            }
        }
    }
    let setup_ticks = max_work_ticks.saturating_add(cold_extra_setup).max(1);
    let reserved_reagents = world.reserve_job_reagents(&plan.consumes);
    let toils = build_batch_load_toils(world, plan, st_inter, setup_ticks);

    let job_id = world.ids.alloc_job_id();
    let lead_task = plan.member_tasks.first().copied();
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, lead_task, now);
    debug_assert!(reserved, "batch_load::launch called while station busy");

    let job = Job {
        id: job_id,
        kind: JobKind::BatchSetupLoad,
        task_id: lead_task,
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: setup_ticks,
        start_tick: now,
        sample_id: None,
        reagent_reserved: 0,
        reagent_cost: 0,
        reserved_reagents,
        batch_tasks: plan.member_tasks.clone(),
    };
    let driver = JobDriver::start(&job, toils);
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
) -> Vec<Toil> {
    let station_id = plan.station_id;
    let mut toils = Vec::new();
    world.append_reagent_pickup_toils(&mut toils, Some(station_id), &plan.consumes);
    for &tid in &plan.member_tasks {
        if let Some(TaskNode::Atomic { spec, .. }) = world.tasks.find_node(tid)
            && let SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow
            && let Some((pickup_pos, from_out)) = world.sample_pickup_pos(sample_id)
        {
            toils.push(Toil {
                debug_name: TOIL_GOTO_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: Some(station_id),
                target_pos: Some(pickup_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: Some(station_id),
                target_pos: Some(pickup_pos),
                action: ToilAction::PickupSample {
                    sample_id,
                    from_station_output: from_out,
                },
            });
            toils.push(Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: Some(station_id),
                target_pos: Some(st_inter),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_STAGE_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: Some(station_id),
                target_pos: Some(st_inter),
                action: ToilAction::StageSampleInStation {
                    sample_id,
                    station_id,
                },
            });
        }
    }
    toils.push(Toil {
        debug_name: TOIL_GOTO_INTERACTION.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: Some(station_id),
        target_pos: Some(st_inter),
        action: ToilAction::None,
    });
    world.append_reagent_consume_toils(
        &mut toils,
        Some(station_id),
        Some(st_inter),
        &plan.consumes,
    );
    toils.push(Toil {
        debug_name: TOIL_BATCH_RUN.to_owned(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: setup_ticks,
        target_station: Some(station_id),
        target_pos: Some(st_inter),
        action: ToilAction::None,
    });
    toils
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
        abort_batch_setup(world, worker_id, &job, was_moving, now);
        return;
    }

    let station_id = job.target_station.expect("BatchSetupLoad requires station");
    let st_idx = world.station_idx(station_id).expect("valid station");
    let mode = world.stations[st_idx].batch_spec.mode;
    let st_name = world.stations[st_idx].name.clone();

    let mut members = Vec::new();
    let mut family_id = None;
    let mut total_auto_ticks = 0u64;
    for &tid in &job.batch_tasks {
        let Some((fam_opt, smp_flow, auto_raw, units_raw)) =
            world.tasks.find_node(tid).and_then(|n| match n {
                TaskNode::Atomic { spec, .. } => Some((
                    spec.facility.family_id,
                    spec.material.sample_flow.clone(),
                    spec.time.auto_ticks,
                    spec.facility.batch.units,
                )),
                TaskNode::Composite { .. } => None,
            })
        else {
            continue;
        };
        if family_id.is_none() {
            family_id = fam_opt;
        }
        let sample_id = match smp_flow {
            SampleFlowSpec::Single { sample_id, .. } => Some(sample_id),
            SampleFlowSpec::None => None,
        };
        let auto_t = auto_raw.max(1);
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
        members.push(BatchMemberRun {
            task_id: tid,
            units: units_raw.max(1),
            sample_id,
            total_auto_ticks: auto_t,
            ticks_remaining: auto_t,
            released: false,
            holding_end_gate: false,
        });
    }

    world.stations[st_idx].active_batch = Some(ActiveBatchRun {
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
    world.logs.record(
        now,
        "batch_auto_start",
        format!(
            "{worker_name}({worker_id}) 完成装机并启动 {st_name}({station_id}) 批运行（{} 项，预计总历时 {total_auto_ticks}t）",
            job.batch_tasks.len()
        ),
    );
}

fn abort_batch_setup(
    world: &mut World,
    worker_id: WorkerId,
    job: &Job,
    was_moving: bool,
    now: SimTick,
) {
    world.release_job_reagent_reservations(job);
    for &tid in &job.batch_tasks {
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
        if let Some(ti) = world.tasks.index_of(tid) {
            world.tasks.mark_cancelled(ti, now);
        }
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
        .map(|j| j.batch_tasks.clone())
        .unwrap_or_else(|| vec![task_id]);
    let stranded = collect_and_eject_staged_samples(world, station_id);
    let carried_sample = Inventory::carried_sample_of(&world.samples, worker_id);
    if carried_sample.is_some() || world.workers[w_idx].total_carried_reagents() > 0 {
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
) -> Vec<TaskId> {
    let mut stranded_tasks = Vec::new();
    let Some(sid) = station_id else {
        return stranded_tasks;
    };
    let staged: Vec<(crate::ids::SampleId, Option<TaskId>)> = world
        .samples
        .iter()
        .filter(|s| s.location == SampleLocation::InsideStation { station_id: sid })
        .map(|s| (s.id, s.owner_task))
        .collect();
    for (smp_id, owner_opt) in staged {
        Inventory::move_to_station_output(&mut world.samples, smp_id, sid);
        if let Some(tid) = owner_opt {
            stranded_tasks.push(tid);
            if let Some(ti) = world.tasks.index_of(tid) {
                world
                    .tasks
                    .request_cancel(ti, crate::task::CancelStage::AwaitingUnloadForCancel);
            }
        }
    }
    stranded_tasks
}
