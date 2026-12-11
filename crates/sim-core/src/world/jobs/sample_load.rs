use super::World;
use crate::ids::{JobId, ReagentId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, TOIL_GOTO_INTERACTION, TOIL_GOTO_SAMPLE,
    TOIL_LOAD_SAMPLE, TOIL_PICKUP_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::material::Inventory;
use crate::task::{BatchController, CancelStage, ReagentAmount, TaskNode};
use crate::time::SimTick;
use crate::world::CommandOutcome;

struct LoadToilSpec<'a> {
    station_id: StationId,
    st_inter: crate::GridPos,
    sample_id: SampleId,
    pickup_pos: crate::GridPos,
    from_station_out: Option<StationId>,
    load_ticks: u64,
    consumes: &'a [ReagentAmount],
}

fn build_sample_load_toils(world: &World, spec: LoadToilSpec<'_>) -> Vec<Toil> {
    let mut toils = Vec::new();
    world.append_reagent_pickup_toils(&mut toils, Some(spec.station_id), spec.consumes);
    toils.push(Toil {
        debug_name: TOIL_GOTO_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: Some(spec.station_id),
        target_pos: Some(spec.pickup_pos),
        action: ToilAction::None,
    });
    let pickup_ticks = world
        .station_idx(spec.station_id)
        .and_then(|i| world.stations[i].physical_mode)
        .and_then(|_| world.sample_idx(spec.sample_id))
        .and_then(|i| match world.samples[i].location {
            crate::SampleLocation::StorageSlot { slot_id } => world.slot_idx(slot_id),
            _ => None,
        })
        .map_or(0, |i| world.storage_slots[i].transfer_ticks);
    toils.push(Toil {
        debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
        complete_mode: if pickup_ticks == 0 {
            ToilCompleteMode::Instant
        } else {
            ToilCompleteMode::Delay
        },
        default_duration: pickup_ticks,
        target_station: Some(spec.station_id),
        target_pos: Some(spec.pickup_pos),
        action: ToilAction::PickupSample {
            sample_id: spec.sample_id,
            from_station_output: spec.from_station_out,
        },
    });
    toils.push(Toil {
        debug_name: TOIL_GOTO_INTERACTION.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: Some(spec.station_id),
        target_pos: Some(spec.st_inter),
        action: ToilAction::None,
    });
    let primary_consume = spec.consumes.first().copied().unwrap_or(ReagentAmount {
        reagent_id: ReagentId(1),
        amount: 0,
    });
    toils.push(Toil {
        debug_name: TOIL_LOAD_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: spec.load_ticks,
        target_station: Some(spec.station_id),
        target_pos: Some(spec.st_inter),
        action: ToilAction::LoadSampleAndStart {
            sample_id: spec.sample_id,
            station_id: spec.station_id,
            reagent_id: primary_consume.reagent_id,
            consume_reagent: primary_consume.amount,
        },
    });
    if spec.consumes.len() > 1 {
        world.append_reagent_consume_toils(
            &mut toils,
            Some(spec.station_id),
            Some(spec.st_inter),
            &spec.consumes[1..],
        );
    }
    toils
}

#[allow(clippy::too_many_arguments)]
pub(super) fn launch(
    world: &mut World,
    w_idx: usize,
    station_id: StationId,
    task_id: TaskId,
    sample_id: SampleId,
    load_ticks: u64,
    auto_ticks: u64,
    unload_ticks: u64,
    reagent_cost: u32,
    now: SimTick,
) -> (JobId, SimTick) {
    let worker_id = world.workers[w_idx].id;
    let worker_name = world.workers[w_idx].name.clone();
    let st_idx = world.station_idx(station_id).expect("valid station");
    let st_inter = world.stations[st_idx].interaction_pos;
    let st_name = world.stations[st_idx].name.clone();
    let mode = world.stations[st_idx]
        .physical_mode
        .unwrap_or_else(|| world.admitted_mode(task_id, load_ticks, auto_ticks, unload_ticks));
    let auto_ticks = mode.auto_ticks;
    let load_ticks = mode.load_ticks;
    let load_ticks = match world.wf().and_then(|wf| wf.tasks.find_node(task_id)) {
        Some(TaskNode::Atomic { spec, .. }) => BatchController::effective_setup_work_ticks(
            &world.stations[st_idx].batch_spec,
            &world.stations[st_idx].machine_state,
            spec.facility.role,
            spec.facility.family_id,
            load_ticks,
        )
        .max(load_ticks),
        _ => load_ticks,
    };
    let (pickup_pos, from_station_out) = world
        .sample_pickup_pos(sample_id)
        .expect("verified sample pickup pos");

    let (mut consumes, _) = world.task_consumes_and_produces(Some(task_id));
    if consumes.is_empty() && reagent_cost > 0 {
        consumes.push(ReagentAmount {
            reagent_id: ReagentId(1),
            amount: reagent_cost,
        });
    }

    let reserved_reagents = world.reserve_job_reagents(&consumes);
    let attention_permille = world.task_attention_permille(Some(task_id));

    let job_id = world.ids.alloc_job_id();
    Inventory::claim_for_job(&mut world.samples, sample_id, job_id);
    world.wf_bind_sample_task(sample_id, Some(task_id));
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, None, now);
    debug_assert!(reserved, "sample_load::launch called while station busy");

    let mut toils = build_sample_load_toils(
        world,
        LoadToilSpec {
            station_id,
            st_inter,
            sample_id,
            pickup_pos,
            from_station_out,
            load_ticks,
            consumes: &consumes,
        },
    );
    if world.workers[w_idx].training.load_practice.is_some() {
        super::separate_changeover(
            &mut toils,
            crate::TOIL_LOAD_SAMPLE,
            load_ticks.saturating_sub(mode.load_ticks),
        );
    }
    let job = Job {
        bench: None,
        finish: world.admitted_finish(Some(task_id), Some(station_id)),
        environment_impact: world.admitted_impact(Some(task_id), Some(station_id)),
        equipment_mode: Some(mode),
        id: job_id,
        kind: JobKind::SampleLoad,
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: load_ticks,
        start_tick: now,
        lease: JobLease {
            batch_members: Vec::new(),
            station: Some(station_id),
            samples: vec![sample_id],
            reserved_reagents,
            attention_permille,
        },
    };
    world.wf_bind_job_tasks(job_id, vec![task_id]);
    let driver =
        JobDriver::start(&job, toils).with_operation(world.stations[st_idx].equipment.operation);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "sample_job_start",
        format!(
            "[{task_id}] {worker_name}({worker_id}) 出发取样 {sample_id} -> {st_name}（{job_id}, 上机 {load_ticks}t + 自动 {auto_ticks}t + 卸载 {unload_ticks}t）"
        ),
    );
    if let Some(cond) = world.settle_workflow_launch_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
    (
        job_id,
        SimTick(
            now.0
                .saturating_add(world.workers[w_idx].training.load_duration(load_ticks))
                .saturating_add(auto_ticks),
        ),
    )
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

    if let Some(task_id) = world.wf_job_task(job.id)
        && let Some(t_idx) = world.expect_wf().tasks.index_of(task_id)
        && let Some(sample_id) = job.primary_sample()
    {
        let mode = job.equipment_mode.expect("admitted sample mode");
        let auto_ticks = mode.auto_ticks;
        let cancel_req = world.cancellation_requested(task_id);
        let station_id = job.target_station.expect("SampleLoad requires station");
        let expected_end = SimTick(now.0.saturating_add(auto_ticks));
        if !cancel_req {
            world.expect_wf_mut().tasks.mark_autonomous(
                t_idx,
                worker_id,
                job.id,
                Some(station_id),
                now,
                expected_end,
            );
        }
        let st_idx = world.station_idx(station_id).expect("valid target station");
        let st_name = world.stations[st_idx].name.clone();
        let process_id = world.stage_sample(st_idx, worker_id, &job, sample_id, mode, now);
        world.expect_wf_mut().process_bindings.insert(
            process_id,
            crate::world::workflow::ProcessTaskBinding {
                task_id,
                station_id,
                worker_id,
                setup_job_id: job.id,
                task_start_tick: job.start_tick,
                started_auto_tick: now,
                walk_ticks: job.walk_ticks,
                load_ticks: mode.load_ticks,
                auto_ticks,
                sample_id: Some(sample_id),
                completed_tick: None,
                settled: false,
            },
        );
        if mode.start_trigger == crate::StartTrigger::ExplicitStart
            && !matches!(
                world.submit_action_from_route(crate::PhysicalAction::StartRun {
                    operator: worker_id,
                    remote: false,
                    station_id,
                    process_id
                }),
                CommandOutcome::ProcessStarted { .. }
            )
        {
            world
                .expect_wf_mut()
                .tasks
                .request_cancel(t_idx, CancelStage::AwaitingUnloadForCancel);
            return;
        }
        world.logs.record(
            now,
            "auto_start",
            format!(
                "[{task_id}] {worker_name}({worker_id}) 将 {sample_id} 装入 {st_name} 并释放空闲，设备独立推进 {auto_ticks}t"
            ),
        );
    }
}

pub(super) fn cancel_in_progress(
    world: &mut World,
    t_idx: usize,
    w_idx: usize,
    worker_id: WorkerId,
    task_id: TaskId,
    job_id: JobId,
    now: SimTick,
) -> CommandOutcome {
    let carrying_any = Inventory::carried_sample_of(&world.samples, worker_id).is_some()
        || world.workers[w_idx].total_carried_reagents() > 0;
    if carrying_any {
        super::safe_return::launch(world, t_idx, w_idx, now);
        return CommandOutcome::CancelRequested {
            task_id,
            current_tick: now,
        };
    }
    if let Some((src_sid, sample_id)) = world.stranded_upstream_output(t_idx) {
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
        world.wf_bind_sample_task(sample_id, Some(task_id));
        world
            .expect_wf_mut()
            .tasks
            .request_cancel(t_idx, CancelStage::SafeUnloadStrandedUpstream);
        world.logs.record(
            now,
            "cancel_requested",
            format!(
                "下游任务 {task_id} 已于取样前取消：释放目标工位并将卸载归位 {src_sid} 上的 {sample_id}"
            ),
        );
        world.arbitrate_work(now);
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
