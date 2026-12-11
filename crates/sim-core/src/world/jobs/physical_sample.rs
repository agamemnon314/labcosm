use super::World;
use crate::ids::{SampleId, StationId, WorkerId};
use crate::job::{
    Job, JobCondition, JobDriver, JobKind, JobLease, Toil, ToilAction, ToilCompleteMode,
};
use crate::material::{Inventory, SampleLocation};
use crate::record::{CancellationRecord, PhysicalEventKind};
use crate::station::{EquipmentModeSpec, ProcessRun, ProcessStage, StartTrigger};
use crate::time::SimTick;
use crate::world::{CommandOutcome, PhysicalAction};

fn basic_action_toil() -> Toil {
    Toil {
        debug_name: String::new(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: 1,
        target_station: None,
        target_pos: None,
        action: ToilAction::None,
    }
}
fn build_load_toil(world: &World, toil: &mut Toil, station_id: StationId, sample_id: SampleId) {
    let st = &world.stations[world.station_idx(station_id).expect("checked")];
    toil.default_duration = st.physical_mode.expect("checked").load_ticks;
    toil.debug_name = crate::TOIL_LOAD_SAMPLE.into();
    toil.action = ToilAction::LoadSampleAndStart {
        sample_id,
        station_id,
        reagent_id: crate::ReagentId(1),
        consume_reagent: 0,
    };
}
fn build_unload_toil(
    world: &World,
    toil: &mut Toil,
    action: PhysicalAction,
    station_id: StationId,
    sample_id: SampleId,
) {
    use PhysicalAction::TakeFromRun;
    let st = &world.stations[world.station_idx(station_id).expect("checked")];
    toil.debug_name = crate::TOIL_UNLOAD_SAMPLE.into();
    toil.default_duration = st.physical_mode.map_or(1, |mode| mode.unload_ticks);
    toil.action = ToilAction::UnloadChamber {
        process: if let TakeFromRun { process_id, .. } = action {
            Some(process_id)
        } else {
            None
        },
        sample_id,
        station_id,
    };
}
fn build_toil(
    world: &World,
    action: PhysicalAction,
) -> (Toil, WorkerId, Option<SampleId>, Option<StationId>) {
    use PhysicalAction::*;
    let mut toil = basic_action_toil();
    let (worker_id, sample, station) = match action {
        Bench {
            worker_id,
            station_id,
            ..
        } => {
            toil.debug_name = "BenchOperation".into();
            let def = world
                .equipment(station_id)
                .and_then(|c| c.bench)
                .expect("admitted bench");
            toil.default_duration = def.duration.get();
            (worker_id, None, Some(station_id))
        }
        Maintain {
            station_id,
            operator,
            generation,
        } => {
            maintenance_toil(world, &mut toil, station_id, generation);
            (operator, None, Some(station_id))
        }
        SanitizeRoom {
            worker_id,
            duration_ticks,
            ..
        } => {
            toil.default_duration = duration_ticks;
            toil.debug_name = crate::job::TOIL_UNBOUND_WORK.into();
            (worker_id, None, None)
        }
        PickupSample {
            worker_id,
            sample_id,
            slot_id,
        } => {
            toil.default_duration =
                world.storage_slots[world.slot_idx(slot_id).expect("slot")].transfer_ticks;
            toil.debug_name = crate::TOIL_PICKUP_SAMPLE.into();
            toil.action = ToilAction::PickupSample {
                sample_id,
                from_station_output: None,
            };
            (worker_id, Some(sample_id), None)
        }
        MoveWorker {
            worker_id,
            destination,
        } => {
            toil.debug_name = crate::TOIL_GOTO_INTERACTION.into();
            toil.complete_mode = ToilCompleteMode::PatherArrival;
            toil.target_pos = Some(destination);
            toil.default_duration = 0;
            (worker_id, None, None)
        }
        LoadChamber {
            worker_id,
            sample_id,
            station_id,
        } => {
            build_load_toil(world, &mut toil, station_id, sample_id);
            (worker_id, Some(sample_id), Some(station_id))
        }
        TakeFromRun {
            worker_id,
            sample_id,
            station_id,
            ..
        }
        | UnloadChamber {
            worker_id,
            sample_id,
            station_id,
        } => {
            build_unload_toil(world, &mut toil, action, station_id, sample_id);
            (worker_id, None, Some(station_id))
        }
        PlaceSample {
            worker_id,
            sample_id,
            slot_id,
        } => {
            toil.default_duration =
                world.storage_slots[world.slot_idx(slot_id).expect("slot")].transfer_ticks;
            toil.debug_name = crate::TOIL_PLACE_SAMPLE.into();
            toil.action = ToilAction::PlaceSampleHome { sample_id, slot_id };
            (worker_id, Some(sample_id), None)
        }
        _ => unreachable!("only admitted worker jobs reach the toil builder"),
    };
    (toil, worker_id, sample, station)
}

fn begin_maintenance(world: &mut World, station_id: StationId, job_id: crate::JobId) {
    let i = world.station_idx(station_id).expect("checked");
    if !world.stations[i].service_state.spare_committed
        && let Some(part) = world.stations[i].equipment.service.and_then(|d| d.spare)
    {
        world
            .reagents
            .get_mut(&part)
            .expect("validated stock")
            .try_consume_direct(1)
            .expect("admitted spare");
        world.stations[i].service_state.commit_spare();
    }
    world.stations[i].service_state.begin(job_id);
}

pub(in crate::world) fn launch(world: &mut World, action: PhysicalAction) -> CommandOutcome {
    launch_with_effect(world, action, Default::default())
}

pub(in crate::world) fn launch_with_effect(
    world: &mut World,
    action: PhysicalAction,
    finish: crate::FinishEffect,
) -> CommandOutcome {
    let (mut toil, worker_id, sample, station) = build_toil(world, action);
    let w = world.worker_idx(worker_id).expect("checked worker");
    let now = world.now_tick();
    let job_id = world.ids.alloc_job_id();
    if let Some(id) = station {
        assert!(world.reservations.reserve(id, worker_id, job_id, None, now));
        toil.target_station = station;
    }
    if let Some(id) = sample {
        Inventory::claim_for_job(&mut world.samples, id, job_id);
    }
    if let PhysicalAction::Maintain { station_id, .. } = action {
        begin_maintenance(world, station_id, job_id);
    }
    let duration_ticks = toil.default_duration;
    let walk_ticks = toil.target_pos.map_or(0, |dest| {
        let steps = world
            .nav
            .find_path(&mut world.path_ws.0, world.workers[w].pos, dest)
            .expect("checked path");
        world.nav.path_ticks(&steps)
    });
    let job = Job {
        bench: match action {
            PhysicalAction::Bench {
                operation,
                station_id,
                ..
            } => Some(world.begin_bench(operation, station_id, now)),
            _ => None,
        },
        finish,
        environment_impact: if let PhysicalAction::SanitizeRoom { room_id, .. } = action {
            crate::EnvironmentImpact::SanitizesRoom(room_id)
        } else if station.is_some() {
            crate::EnvironmentImpact::ShedsParticles
        } else {
            crate::EnvironmentImpact::Neutral
        },
        equipment_mode: station.and_then(|id| world.stations[world.station_idx(id)?].physical_mode),
        id: job_id,
        kind: if station.is_some() {
            JobKind::ChamberTransfer
        } else {
            JobKind::Handling
        },
        target_station: station,
        walk_ticks,
        duration_ticks,
        start_tick: now,
        lease: JobLease {
            station,
            samples: sample.into_iter().collect(),
            attention_permille: 1000,
            ..Default::default()
        },
    };
    let mut toils = Vec::new();
    if let PhysicalAction::PlaceSample { slot_id, .. } = action {
        toils.push(Toil {
            debug_name: crate::job::TOIL_GOTO_HOME_SLOT.into(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: None,
            target_pos: Some(
                world.storage_slots[world.slot_idx(slot_id).expect("slot")].interaction_pos,
            ),
            action: ToilAction::None,
        });
    }
    toils.push(toil);
    world.workers[w].cur_driver = Some(
        JobDriver::start(&job, toils)
            .with_operation(station.and_then(|id| world.equipment(id)?.operation)),
    );
    world.workers[w].cur_job = Some(job);
    if let Some(cond) = world.settle_instant_and_zero_walk_toils(w, now) {
        world.cleanup_current_job(w, cond, now);
    }
    let expected_end_tick = SimTick(
        now.0
            .saturating_add(if matches!(action, PhysicalAction::LoadChamber { .. }) {
                world.workers[w].training.load_duration(duration_ticks)
            } else {
                duration_ticks
            })
            .saturating_add(walk_ticks),
    );
    CommandOutcome::Accepted {
        job_id,
        start_tick: now,
        expected_end_tick,
    }
}

pub(super) fn on_end(
    world: &mut World,
    worker: WorkerId,
    job: Job,
    condition: JobCondition,
    was_moving: bool,
    now: SimTick,
) {
    if let Some(exec) = job.bench {
        world.end_bench(exec, condition, now);
    }
    if let Some(i) = job.target_station.and_then(|id| world.station_idx(id))
        && world.stations[i]
            .service_state
            .finish(job.id, condition == JobCondition::Succeeded)
    {
        world.physical_events.push(
            now,
            PhysicalEventKind::EquipmentServiced {
                station: world.stations[i].id,
                job: job.id,
            },
        );
    }
    if condition != JobCondition::Succeeded {
        world.cancellations.push(CancellationRecord {
            task_id: None,
            job_id: Some(job.id),
            worker_id: Some(worker),
            station_id: job.target_station,
            cancelled_tick: now,
            was_moving,
        });
    }
    if condition == JobCondition::Succeeded
        && let crate::EnvironmentImpact::SanitizesRoom(room) = job.environment_impact
    {
        world.sanitize_physical_room(room, now);
    }
    let Some(sample) = job.primary_sample() else {
        return;
    };
    let si = world.sample_idx(sample).expect("leased sample");
    match world.samples[si].location {
        SampleLocation::StorageSlot { .. } => Inventory::release_claim(&mut world.samples[si]),
        SampleLocation::InsideStation { station_id } => {
            let i = world.station_idx(station_id).expect("loaded station");
            let mode = job.equipment_mode.expect("checked mode");
            world.stage_sample(i, worker, &job, sample, mode, now);
        }
        SampleLocation::CarriedBy { worker_id } => {
            let previous = world
                .custody_receipt(sample, worker_id)
                .expect("held sample");
            Inventory::claim_for_job(&mut world.samples, sample, previous);
        }
        _ => {}
    }
}

impl World {
    pub(in crate::world) fn stage_sample(
        &mut self,
        index: usize,
        worker: WorkerId,
        job: &Job,
        sample: SampleId,
        mode: EquipmentModeSpec,
        now: SimTick,
    ) -> crate::ProcessId {
        let process = self.ids.alloc_process_id();
        let station = self.stations[index].id;
        self.stations[index].stage_load(
            ProcessRun {
                thermal: None,
                products: job.finish.products.clone(),
                operation: None,
                environment_impact: job.environment_impact,
                id: process,
                mode,
                stage: ProcessStage::Loaded,
                started_by: worker,
                setup_job_id: job.id,
                auto_start_tick: now,
                walk_ticks: job.walk_ticks,
                ticks_remaining: mode.auto_ticks,
                sample_id: Some(sample),
            },
            now,
        );
        let si = self.sample_idx(sample).expect("loaded sample");
        Inventory::handoff_to_process(&mut self.samples[si], process);
        self.physical_events.push(
            now,
            PhysicalEventKind::SampleLoaded {
                station,
                sample,
                process,
            },
        );
        if mode.start_trigger == StartTrigger::ImmediateOnLoad {
            self.physical_events
                .push(now, PhysicalEventKind::ProcessStarted { station, process });
        }
        process
    }

    pub(in crate::world) fn unload_chamber(
        &mut self,
        w: usize,
        station: StationId,
        sample: SampleId,
        now: SimTick,
        out: &mut crate::world::physical_step::PhysicalStepOutcome,
    ) {
        let i = self.station_idx(station).expect("checked station");
        let worker = self.workers[w].id;
        let job = self.workers[w].cur_job.as_ref().expect("unloading").id;
        let si = self.sample_idx(sample).expect("checked sample");
        if matches!(
            self.samples[si].location,
            SampleLocation::InsideStation { .. }
        ) {
            if let Some(batch) = self.stations[i].active_batch.as_mut() {
                if !batch.awaiting_start
                    && batch.members.iter().any(|m| {
                        m.sample_id == Some(sample)
                            && m.total_auto_ticks > 0
                            && m.ticks_remaining == 0
                    })
                {
                    Inventory::clear_owner(&mut self.samples, sample, Some(station));
                }
                batch.withdraw(sample);
                if batch.awaiting_start
                    && matches!(batch.mode, crate::BatchProcessMode::SerialBatch { .. })
                {
                    batch.total_auto_ticks = batch.members.iter().map(|m| m.total_auto_ticks).sum();
                    batch.ticks_remaining = batch.total_auto_ticks;
                }
                if batch.members.iter().all(|m| m.released) {
                    self.stations[i].active_batch = None;
                }
            } else {
                let run = self.stations[i].take_process().expect("loaded chamber");
                if run.stage == ProcessStage::CompletedInChamber {
                    Inventory::clear_owner(&mut self.samples, sample, Some(station));
                }
            }
        }
        Inventory::pickup_sample(&mut self.samples, sample, worker);
        Inventory::claim_for_job(&mut self.samples, sample, job);
        self.physical_events.push(
            now,
            PhysicalEventKind::SampleUnloaded {
                worker,
                sample,
                job,
            },
        );
        out.unloads.push((sample, station, worker, job));
    }
}

fn maintenance_toil(world: &World, toil: &mut Toil, station_id: StationId, generation: u64) {
    toil.default_duration = world
        .equipment(station_id)
        .expect("valid station")
        .service
        .expect("service definition")
        .repair_ticks
        .get();
    toil.debug_name = "maintain_equipment".into();
    toil.action = ToilAction::Maintain {
        station_id,
        generation,
    };
}
