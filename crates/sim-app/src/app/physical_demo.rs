use super::{PdLabApp, ScenarioPreset};
use sim_core::{Command, PhysicalAction, World};

pub(super) fn assemble(
    preset: ScenarioPreset,
    scenario: sim_core::ScenarioDef,
) -> Result<World, sim_core::ScenarioError> {
    if matches!(
        preset,
        ScenarioPreset::S23Thermal
            | ScenarioPreset::S22Outage
            | ScenarioPreset::S22Quantities
            | ScenarioPreset::S17Physical
            | ScenarioPreset::S20Facilities
            | ScenarioPreset::S21Fifo
            | ScenarioPreset::S21Recovery
    ) {
        World::new_physical_only(scenario.split().0)
    } else {
        World::new(scenario)
    }
}

impl PdLabApp {
    pub(super) fn step_demo(&mut self, ticks: u64) {
        for _ in 0..ticks {
            if self.demo_script_enabled {
                before_tick(self.preset, &mut self.world);
            }
            self.world.step_tick();
        }
    }
}

/// Only the demonstration client supplies these commands. The engine never starts a loaded
/// chamber by itself. A user intervention may invalidate a later request, which is skipped.
pub(super) fn before_tick(preset: ScenarioPreset, world: &mut World) {
    use PhysicalAction::*;
    if preset == ScenarioPreset::S23Thermal {
        thermal_demo(world);
        return;
    }
    if matches!(
        preset,
        ScenarioPreset::S22Outage | ScenarioPreset::S22Quantities
    ) {
        run_measurement_demo(preset, world);
        return;
    }
    if matches!(
        preset,
        ScenarioPreset::S21Recovery | ScenarioPreset::S21Fifo
    ) {
        run_courier_demo(preset, world);
        return;
    }
    if preset == ScenarioPreset::S20Facilities {
        #[derive(serde::Deserialize)]
        struct Input {
            at_tick: u64,
            cmd: Command,
        }
        static SCRIPT: std::sync::OnceLock<Vec<Input>> = std::sync::OnceLock::new();
        let now = world.now_tick().0;
        for i in SCRIPT
            .get_or_init(|| {
                serde_json::from_str(include_str!(
                    "../../../../scenarios/demos/s20_commands.json"
                ))
                .expect("validated S20 script")
            })
            .iter()
            .filter(|i| i.at_tick == now)
        {
            world.apply_command(i.cmd.clone());
        }
        return;
    }
    if preset != ScenarioPreset::S17Physical || world.now_tick().0 > 11 {
        return;
    }
    let v = world.view();
    let worker_id = v.workers[0].id;
    let sample_id = v.samples[0].id;
    let slot_id = v.samples[0].home_slot;
    let station_id = v.station.id;
    let action = match v.now_tick.0 {
        0 => PickupSample {
            worker_id,
            sample_id,
            slot_id,
        },
        1 => MoveWorker {
            worker_id,
            destination: v.station.interaction_pos,
        },
        3 => LoadChamber {
            worker_id,
            sample_id,
            station_id,
        },
        5 => {
            let Some(p) = world.process(station_id) else {
                return;
            };
            StartProcess {
                station_id,
                process_id: p.id,
            }
        }
        8 => UnloadChamber {
            worker_id,
            sample_id,
            station_id,
        },
        9 => MoveWorker {
            worker_id,
            destination: v.storage_slots[0].interaction_pos,
        },
        11 => PlaceSample {
            worker_id,
            sample_id,
            slot_id,
        },
        _ => return,
    };
    world.apply_command(Command::SubmitAction { action });
}

#[test]
fn preset_reaches_storage_without_orders() {
    let preset = ScenarioPreset::S17Physical;
    let mut world = assemble(preset, preset.load_scenario()).unwrap();
    assert!(!world.has_workflow());
    for _ in 0..12 {
        before_tick(preset, &mut world);
        world.step_tick();
    }
    let v = world.view();
    assert!(v.tasks.is_empty());
    assert_eq!(world.command_log().len(), 7);
    assert_eq!(v.samples[0].ambient_exposure_ticks, 7);
    assert_eq!(v.samples[0].claim, None);
}

fn thermal_demo(world: &mut World) {
    use sim_core::{
        PhysicalAction::*, SampleId, StationId, StorageSlotId, WorkerId, WorldIntervention,
    };
    let station_id = StationId(1);
    let worker_id = WorkerId(1);
    let sample_id = SampleId(1);
    let slot_id = StorageSlotId(1);
    let tick = world.now_tick().0;
    if tick == 6 || tick == 7 {
        world.apply_intervention(WorldIntervention::SetStationSupply {
            station_id,
            available: tick == 7,
        });
    }
    let action = match tick {
        0 => PickupSample {
            worker_id,
            sample_id,
            slot_id,
        },
        1 => LoadChamber {
            worker_id,
            sample_id,
            station_id,
        },
        2 => StartProcess {
            station_id,
            process_id: match world.process(station_id) {
                Some(p) => p.id,
                None => return,
            },
        },
        12 => UnloadChamber {
            worker_id,
            sample_id,
            station_id,
        },
        13 => PlaceSample {
            worker_id,
            sample_id,
            slot_id,
        },
        _ => return,
    };
    world.apply_command(Command::SubmitAction { action });
}

fn run_measurement_demo(preset: ScenarioPreset, world: &mut World) {
    if preset == ScenarioPreset::S22Outage && world.now_tick().0 == 7 {
        world.apply_intervention(sim_core::WorldIntervention::SetStationSupply {
            station_id: sim_core::StationId(1),
            available: false,
        });
    }
    let mut port = world
        .worker_port(sim_core::WorkerId(1))
        .expect("fixture operator");
    if let Some(action) = sim_core::aliquot_demo_action(&port.observe()) {
        port.submit(action);
    }
}

fn run_courier_demo(preset: ScenarioPreset, world: &mut World) {
    if world.now_tick().0 == 1 {
        world.apply_intervention(sim_core::WorldIntervention::FaultStation {
            station_id: sim_core::StationId(1),
        });
    }
    let mut port = world
        .worker_port(sim_core::WorkerId(1))
        .expect("fixture operator");
    let policy = if preset == ScenarioPreset::S21Fifo {
        sim_core::CourierPolicy::Fifo
    } else {
        sim_core::CourierPolicy::ExposureFirst
    };
    if let Some(a) = policy.next(
        &port.observe(),
        &[
            (sim_core::SampleId(1), sim_core::StorageSlotId(3)),
            (sim_core::SampleId(2), sim_core::StorageSlotId(4)),
        ],
    ) {
        port.submit(a);
    }
}
