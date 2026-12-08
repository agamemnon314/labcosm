use super::World;
use crate::ids::{JobId, ReagentId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, TOIL_GOTO_INTERACTION, TOIL_GOTO_SAMPLE,
    TOIL_LOAD_SAMPLE, TOIL_PICKUP_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::material::Inventory;
use crate::station::AutonomousProcess;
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
    toils.push(Toil {
        debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::Instant,
        default_duration: 0,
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
    if spec.consumes.len() > 1 {
        world.append_reagent_consume_toils(
            &mut toils,
            Some(spec.station_id),
            Some(spec.st_inter),
            &spec.consumes[1..],
        );
    }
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
    let load_ticks = match world.tasks.find_node(task_id) {
        Some(TaskNode::Atomic { spec, .. }) => BatchController::effective_setup_work_ticks(
            &world.stations[st_idx].batch_spec,
            &world.stations[st_idx].machine_state,
            spec,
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

    Inventory::bind_owner(&mut world.samples, sample_id, task_id);
    let reserved_reagents = world.reserve_job_reagents(&consumes);
    let attention_permille = world.task_attention_permille(Some(task_id));

    let job_id = world.ids.alloc_job_id();
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, Some(task_id), now);
    debug_assert!(reserved, "sample_load::launch called while station busy");

    let toils = build_sample_load_toils(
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
    let job = Job {
        id: job_id,
        kind: JobKind::SampleLoad,
        task_id: Some(task_id),
        target_station: Some(station_id),
        walk_ticks: 0,
        duration_ticks: load_ticks,
        start_tick: now,
        sample_id: Some(sample_id),
        reagent_reserved: consumes
            .iter()
            .filter(|r| r.reagent_id == ReagentId(1))
            .map(|r| r.amount)
            .sum(),
        reagent_cost,
        reserved_reagents: reserved_reagents.clone(),
        batch_tasks: Vec::new(),
        lease: JobLease {
            tasks: vec![task_id],
            station: Some(station_id),
            samples: vec![sample_id],
            reserved_reagents,
            attention_permille,
        },
    };
    let driver = JobDriver::start(&job, toils);
    world.workers[w_idx].cur_job = Some(job);
    world.workers[w_idx].cur_driver = Some(driver);
    world.logs.record(
        now,
        "sample_job_start",
        format!(
            "[{task_id}] {worker_name}({worker_id}) 出发取样 {sample_id} -> {st_name}（{job_id}, 上机 {load_ticks}t + 自动 {auto_ticks}t + 卸载 {unload_ticks}t）"
        ),
    );
    if let Some(cond) = world.settle_instant_and_zero_walk_toils(w_idx, now) {
        world.cleanup_current_job(w_idx, cond, now);
    }
    (
        job_id,
        SimTick(now.0.saturating_add(load_ticks).saturating_add(auto_ticks)),
    )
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
        && let TaskNode::Atomic {
            spec,
            cancel_requested,
            ..
        } = world.tasks.get(t_idx)
        && let crate::task::SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow
    {
        let load_ticks = spec.time.work_ticks;
        let auto_ticks = spec.time.auto_ticks;
        let cancel_req = *cancel_requested;
        let station_id = job.target_station.expect("SampleLoad requires station");
        let expected_end = SimTick(now.0.saturating_add(auto_ticks));
        if !cancel_req {
            world.tasks.mark_autonomous(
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
        world.stations[st_idx].autonomous_process = Some(AutonomousProcess {
            task_id,
            started_by: worker_id,
            setup_job_id: job.id,
            task_start_tick: job.start_tick,
            auto_start_tick: now,
            walk_ticks: job.walk_ticks,
            setup_ticks: load_ticks,
            ticks_spent: 0,
            ticks_remaining: auto_ticks,
            total_auto_ticks: auto_ticks,
            sample_id: Some(sample_id),
            holding_end_gate: false,
        });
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
        if let Some(old_job) = world.workers[w_idx].cur_job.take() {
            world.workers[w_idx].pather.stop_dead();
            if let Some(driver) = world.workers[w_idx].cur_driver.as_mut() {
                driver.ended = true;
            }
            world.workers[w_idx].cur_driver = None;
            world.reservations.release_claimed_by(worker_id, old_job.id);
            world.release_job_reagent_reservations(&old_job);
        }
        Inventory::bind_owner(&mut world.samples, sample_id, task_id);
        world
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
