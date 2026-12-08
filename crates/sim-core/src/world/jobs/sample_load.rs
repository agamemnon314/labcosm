use super::World;
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT,
    TOIL_GOTO_SAMPLE, TOIL_LOAD_SAMPLE, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE, Toil, ToilAction,
    ToilCompleteMode,
};
use crate::material::Inventory;
use crate::station::AutonomousProcess;
use crate::task::{CancelStage, TaskKind};
use crate::time::SimTick;
use crate::world::CommandOutcome;

struct LoadToilSpec {
    station_id: StationId,
    st_inter: crate::GridPos,
    sample_id: SampleId,
    pickup_pos: crate::GridPos,
    from_station_out: Option<StationId>,
    load_ticks: u64,
    reagent_cost: u32,
    reagent_pos: Option<crate::GridPos>,
}

fn build_sample_load_toils(spec: LoadToilSpec) -> Vec<Toil> {
    let mut toils = Vec::new();
    if spec.reagent_cost > 0
        && let Some(r_pos) = spec.reagent_pos
    {
        toils.push(Toil {
            debug_name: TOIL_GOTO_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: spec.station_id,
            target_pos: Some(r_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_PICKUP_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: spec.station_id,
            target_pos: Some(r_pos),
            action: ToilAction::PickupReagent {
                amount: spec.reagent_cost,
            },
        });
    }
    toils.push(Toil {
        debug_name: TOIL_GOTO_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: spec.station_id,
        target_pos: Some(spec.pickup_pos),
        action: ToilAction::None,
    });
    toils.push(Toil {
        debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::Instant,
        default_duration: 0,
        target_station: spec.station_id,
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
        target_station: spec.station_id,
        target_pos: Some(spec.st_inter),
        action: ToilAction::None,
    });
    toils.push(Toil {
        debug_name: TOIL_LOAD_SAMPLE.to_owned(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: spec.load_ticks,
        target_station: spec.station_id,
        target_pos: Some(spec.st_inter),
        action: ToilAction::LoadSampleAndStart {
            sample_id: spec.sample_id,
            station_id: spec.station_id,
            consume_reagent: spec.reagent_cost,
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
    let (pickup_pos, from_station_out) = world
        .sample_pickup_pos(sample_id)
        .expect("verified sample pickup pos");

    Inventory::bind_owner(&mut world.samples, sample_id, task_id);
    if reagent_cost > 0
        && let Some(reag) = world.reagent.as_mut()
    {
        reag.try_reserve(reagent_cost)
            .expect("verified reservable reagent");
    }

    let job_id = world.ids.alloc_job_id();
    let reserved = world
        .reservations
        .reserve(station_id, worker_id, job_id, Some(task_id), now);
    debug_assert!(reserved, "sample_load::launch called while station busy");

    let toils = build_sample_load_toils(LoadToilSpec {
        station_id,
        st_inter,
        sample_id,
        pickup_pos,
        from_station_out,
        load_ticks,
        reagent_cost,
        reagent_pos: world.reagent.as_ref().map(|r| r.interaction_pos),
    });
    let job = Job {
        id: job_id,
        kind: JobKind::SampleLoad,
        task_id: Some(task_id),
        target_station: station_id,
        walk_ticks: 0,
        duration_ticks: load_ticks,
        start_tick: now,
        sample_id: Some(sample_id),
        reagent_reserved: reagent_cost,
        reagent_cost,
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
        && let TaskKind::SampleProcess {
            sample_id,
            load_ticks,
            auto_ticks,
            ..
        } = world.tasks.get(t_idx).kind
    {
        if !world.tasks.get(t_idx).cancel_requested {
            world.tasks.mark_autonomous(t_idx, worker_id, job.id, now);
        }
        let st_idx = world
            .station_idx(job.target_station)
            .expect("valid target station");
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
        || world.workers[w_idx].carried_reagent > 0;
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
            if old_job.reagent_reserved > 0
                && let Some(reag) = world.reagent.as_mut()
            {
                reag.try_release_reservation(old_job.reagent_reserved)
                    .expect("valid reagent reservation on pre-pickup cancel");
            }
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
