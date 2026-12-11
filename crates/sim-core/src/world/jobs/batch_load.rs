use super::World;
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::compiler::{
    BatchLoadCompileInput, BatchSampleLeg, ReagentPickupLeg, compile_batch_load_toils,
};
use crate::job::{Job, JobCondition, JobDriver, JobKind, JobLease};
use crate::material::Inventory;
use crate::task::{
    ActiveBatchRun, BatchController, BatchMemberRun, BatchProcessMode, SampleFlowSpec, TaskNode,
    TaskStatus,
};
use crate::time::SimTick;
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

    let job_id = world.ids.alloc_job_id();
    let (mut lease_samples, mut paired_members, max_work_ticks, cold_extra_setup) =
        collect_batch_launch_members(world, st_idx, job_id, plan);
    let setup_ticks = max_work_ticks.saturating_add(cold_extra_setup).max(1);
    let reserved_reagents = world.reserve_job_reagents(&plan.consumes);
    let mut toils =
        build_batch_load_toils(world, plan, st_inter, setup_ticks, world.tray_space(w_idx));

    if world.stations[st_idx].equipment.operation.is_some() {
        super::batch_cancel::prepare_defined_members(world, &mut toils, &mut paired_members);
        lease_samples = paired_members
            .iter()
            .filter_map(|(m, _)| m.sample_id)
            .collect();
    }
    let (batch_members, member_tasks): (Vec<_>, Vec<_>) = paired_members.into_iter().unzip();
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
        bench: None,
        finish: Default::default(),
        environment_impact: world.admitted_impact(lead_task, Some(station_id)),
        equipment_mode: lead_task
            .map(|t| world.admitted_mode(t, setup_ticks, batch_members[0].total_auto_ticks, 0)),
        id: job_id,
        kind: JobKind::BatchSetupLoad,
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: setup_ticks,
        start_tick: now,
        lease: JobLease {
            batch_members,
            station: Some(station_id),
            samples: lease_samples,
            reserved_reagents,
            attention_permille,
        },
    };
    world.wf_bind_job_tasks(job_id, member_tasks);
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
    if let Some(cond) = world.settle_workflow_launch_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
    (job_id, plan.member_tasks.clone())
}

fn collect_batch_launch_members(
    world: &mut World,
    st_idx: usize,
    job_id: JobId,
    plan: &BatchCohortPlan,
) -> (
    Vec<crate::SampleId>,
    Vec<(BatchMemberRun, TaskId)>,
    u64,
    u64,
) {
    let mut max_work_ticks = 0u64;
    let mut cold_extra_setup = 0u64;
    let mut lease_samples = Vec::new();
    let mut paired_members = Vec::new();
    for &tid in &plan.member_tasks {
        if let Some(TaskNode::Atomic { spec, .. }) =
            world.wf().and_then(|wf| wf.tasks.find_node(tid))
        {
            paired_members.push((
                BatchMemberRun {
                    products: world.admitted_finish(Some(tid), None).products,
                    units: spec.facility.batch.units.max(1),
                    sample_id: match spec.material.sample_flow {
                        SampleFlowSpec::Single { sample_id, .. } => Some(sample_id),
                        SampleFlowSpec::None => None,
                    },
                    total_auto_ticks: spec.time.auto_ticks.max(1),
                    ticks_remaining: spec.time.auto_ticks.max(1),
                    released: false,
                    available_in_chamber: false,
                },
                tid,
            ));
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
                Inventory::claim_for_job(&mut world.samples, sample_id, job_id);
                world.wf_bind_sample_task(sample_id, Some(tid));
                lease_samples.push(sample_id);
            }
        }
    }
    (
        lease_samples,
        paired_members,
        max_work_ticks,
        cold_extra_setup,
    )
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
            let TaskNode::Atomic { spec, .. } = world.wf()?.tasks.find_node(tid)? else {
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
    let member_tasks = world.wf_job_leased_tasks(job.id).to_vec();
    if member_tasks.is_empty() {
        let loaded = world.finish_direct_batch(worker_id, &job, condition, now);
        if world.has_workflow() {
            for sample in loaded {
                world.observe_new_load(sample, now);
            }
        }
        return;
    }
    if condition != JobCondition::Succeeded {
        abort_batch_setup(
            world,
            worker_id,
            &mut job,
            &member_tasks,
            condition,
            was_moving,
            now,
        );
        return;
    }

    let station_id = job.target_station.expect("BatchSetupLoad requires station");
    let st_idx = world.station_idx(station_id).expect("valid station");
    let mode = world.stations[st_idx].batch_spec.mode;
    let st_name = world.stations[st_idx].name.clone();

    let members = std::mem::take(&mut job.lease.batch_members);
    let family_id = job.equipment_mode.expect("admitted batch").family_id;
    let (total_auto_ticks, binding_members) =
        collect_batch_binding_members(world, station_id, worker_id, job.id, mode, &members, now);

    let process = world.ids.alloc_process_id();
    Inventory::handoff_to_batch(&mut world.samples, station_id, process);
    world.expect_wf_mut().batch_bindings.insert(
        process,
        crate::world::workflow::BatchTaskBinding {
            station_id,
            started_by: worker_id,
            setup_job_id: job.id,
            batch_start_tick: job.start_tick,
            started_auto_tick: now,
            walk_ticks: job.walk_ticks,
            setup_ticks: job.duration_ticks,
            members: binding_members,
        },
    );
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
    if !start_loaded_batch(
        world,
        station_id,
        process,
        worker_id,
        explicit,
        &member_tasks,
        now,
    ) {
        return;
    }
    world.logs.record(
        now,
        "batch_auto_start",
        format!(
            "{worker_name}({worker_id}) 完成装机并启动 {st_name}({station_id}) 批运行（{} 项，预计总历时 {total_auto_ticks}t）",
            member_tasks.len()
        ),
    );
}

fn start_loaded_batch(
    world: &mut World,
    station_id: crate::StationId,
    process: crate::ProcessId,
    worker_id: WorkerId,
    explicit: bool,
    member_tasks: &[TaskId],
    now: SimTick,
) -> bool {
    if explicit {
        let request = crate::PhysicalAction::StartRun {
            station_id,
            process_id: process,
            operator: worker_id,
            remote: false,
        };
        if matches!(
            world.submit_action_from_route(request),
            crate::CommandOutcome::Rejected { .. }
        ) {
            super::batch_cancel::refuse_loaded_batch(world, member_tasks, station_id, now);
            return false;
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
    true
}

fn collect_batch_binding_members(
    world: &mut World,
    station_id: crate::StationId,
    worker_id: WorkerId,
    job_id: JobId,
    mode: BatchProcessMode,
    members: &[BatchMemberRun],
    now: SimTick,
) -> (
    u64,
    std::collections::BTreeMap<usize, crate::world::workflow::BatchMemberBinding>,
) {
    let member_tasks = world.wf_job_leased_tasks(job_id).to_vec();
    let mut total_auto_ticks = 0u64;
    let mut binding_members = std::collections::BTreeMap::new();
    for (ord, (member, &tid)) in members.iter().zip(member_tasks.iter()).enumerate() {
        let auto_t = member.total_auto_ticks;
        total_auto_ticks = match mode {
            BatchProcessMode::SerialBatch { .. } => total_auto_ticks.saturating_add(auto_t),
            BatchProcessMode::ParallelBatch | BatchProcessMode::Single => {
                total_auto_ticks.max(auto_t)
            }
        };
        if let Some(ti) = world.expect_wf().tasks.index_of(tid) {
            let expected = SimTick(now.0.saturating_add(total_auto_ticks));
            world.expect_wf_mut().tasks.mark_autonomous(
                ti,
                worker_id,
                job_id,
                Some(station_id),
                now,
                expected,
            );
        }
        binding_members.insert(
            ord,
            crate::world::workflow::BatchMemberBinding {
                task_id: tid,
                sample_id: member.sample_id,
                total_auto_ticks: member.total_auto_ticks,
                completed_tick: None,
                settled: false,
            },
        );
    }
    (total_auto_ticks, binding_members)
}

fn abort_batch_setup(
    world: &mut World,
    worker_id: WorkerId,
    job: &mut Job,
    member_tasks: &[TaskId],
    condition: JobCondition,
    was_moving: bool,
    now: SimTick,
) {
    world.release_job_reagent_reservations(job);
    for &tid in member_tasks {
        let keep_for_unload = world
            .expect_wf()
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
        world.wf_clear_samples_for_task(tid);
        if condition != JobCondition::Preempted
            && let Some(ti) = world.expect_wf().tasks.index_of(tid)
        {
            world.expect_wf_mut().tasks.mark_cancelled(ti, now);
        }
    }
    if condition == JobCondition::Preempted {
        return;
    }
    world.cancellations.push(crate::record::CancellationRecord {
        task_id: member_tasks.first().copied(),
        job_id: Some(job.id),
        worker_id: Some(worker_id),
        station_id: job.target_station,
        cancelled_tick: now,
        was_moving,
    });
}
