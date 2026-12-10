#[path = "../tests/common/nibrt_dynamic.rs"]
mod nibrt_dynamic;

use nibrt_dynamic::{NibrtDynamicConfig, build_nibrt_dynamic_scenario};
use sim_core::*;
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let ticks: u64 = 5_000;
    let sc = build_nibrt_dynamic_scenario(NibrtDynamicConfig {
        num_workers: 40,
        num_samples: 210,
        with_workflow: false,
    });
    let mut world = World::new_physical_only(sc.split().0).expect("valid nibrt stress scenario");
    let v0 = world.view();
    let initial_samples = v0.samples.len();
    let initial_reagents: BTreeMap<ReagentId, u32> = v0
        .reagent_catalog
        .iter()
        .map(|r| (r.id, r.in_stock + r.carried_unconsumed))
        .collect();
    let active_stations = [
        StationId(1),
        StationId(2),
        StationId(6),
        StationId(11),
        StationId(15),
        StationId(21),
        StationId(29),
    ];

    let mut per_tick_us = Vec::with_capacity(ticks as usize);
    let mut kernel_tick_us = Vec::with_capacity(ticks as usize);
    let wall_start = Instant::now();
    for t in 0..ticks {
        let step_start = Instant::now();
        drive_concurrent_cycle(&mut world, t, &active_stations);
        let kernel_start = Instant::now();
        world.step_tick();
        kernel_tick_us.push(kernel_start.elapsed().as_micros() as u64);
        per_tick_us.push(step_start.elapsed().as_micros() as u64);
        if t % 500 == 0 || t + 1 == ticks {
            world.validate_invariants().expect("invariants hold");
        }
    }
    let total_ms = wall_start.elapsed().as_secs_f64() * 1000.0;
    per_tick_us.sort_unstable();
    kernel_tick_us.sort_unstable();
    let pct = |samples: &[u64], num: usize, den: usize| samples[(samples.len() * num) / den];

    let v_end = world.view();
    assert_eq!(v_end.samples.len(), initial_samples);
    for rv in &v_end.reagent_catalog {
        assert_eq!(
            rv.in_stock + rv.carried_unconsumed + rv.total_consumed,
            initial_reagents[&rv.id] + rv.total_produced
        );
    }
    println!(
        "NIBRT facility_stress_bench: workers={} stations={} samples={} ticks={} total_ms={:.2} \
         total_p50_us={} total_p95_us={} total_p99_us={} total_max_us={} \
         kernel_p50_us={} kernel_p95_us={} kernel_p99_us={} kernel_max_us={} physical_events={}",
        v_end.workers.len(),
        v_end.stations.len(),
        v_end.samples.len(),
        ticks,
        total_ms,
        pct(&per_tick_us, 1, 2),
        pct(&per_tick_us, 95, 100),
        pct(&per_tick_us, 99, 100),
        per_tick_us.last().copied().unwrap_or(0),
        pct(&kernel_tick_us, 1, 2),
        pct(&kernel_tick_us, 95, 100),
        pct(&kernel_tick_us, 99, 100),
        kernel_tick_us.last().copied().unwrap_or(0),
        world.physical_events().len()
    );
}

fn drive_concurrent_cycle(world: &mut World, t: u64, active_stations: &[StationId]) {
    if t % 250 == 120 {
        let _ = world.apply_intervention(WorldIntervention::SetStationSupply {
            station_id: StationId(30),
            available: false,
        });
    } else if t % 250 == 135 {
        let _ = world.apply_intervention(WorldIntervention::SetStationSupply {
            station_id: StationId(30),
            available: true,
        });
    }

    let v = world.view();
    for wk in &v.workers {
        if wk.busy {
            continue;
        }
        if wk.id.0 % 8 == 0
            && let Some(dirty) = v.rooms.iter().find(|r| {
                r.min_cleanliness_permille > 0
                    && r.cleanliness_permille < r.min_cleanliness_permille
            })
        {
            let _ = world.apply_command(Command::SubmitAction {
                action: PhysicalAction::SanitizeRoom {
                    worker_id: wk.id,
                    room_id: dirty.id,
                    duration_ticks: 2,
                },
            });
            continue;
        }
        let st_id = active_stations[(wk.id.0 as usize) % active_stations.len()];
        let Some(st) = v.stations.iter().find(|s| s.id == st_id) else {
            continue;
        };
        step_worker_station_action(world, &v, wk, st);
    }
}

fn step_worker_station_action(world: &mut World, v: &WorldView, wk: &WorkerView, st: &StationView) {
    let move_or = |world: &mut World, dest: GridPos, action: Command| {
        if wk.pos != dest {
            let _ = world.apply_command(Command::SubmitAction {
                action: PhysicalAction::MoveWorker {
                    worker_id: wk.id,
                    destination: dest,
                },
            });
        } else {
            let _ = world.apply_command(action);
        }
    };
    if st.service.fault && st.service.job.is_none() {
        move_or(
            world,
            st.interaction_pos,
            Command::SubmitAction {
                action: PhysicalAction::Maintain {
                    station_id: st.id,
                    operator: wk.id,
                    generation: st.service.generation,
                },
            },
        );
    } else if let Some(out_smp) = st.output_sample {
        move_or(
            world,
            st.interaction_pos,
            Command::SubmitAction {
                action: PhysicalAction::UnloadChamber {
                    worker_id: wk.id,
                    sample_id: out_smp,
                    station_id: st.id,
                },
            },
        );
    } else if let Some(run) = &st.process
        && run.stage == ProcessStage::Loaded
    {
        move_or(
            world,
            st.interaction_pos,
            Command::SubmitAction {
                action: PhysicalAction::StartRun {
                    station_id: st.id,
                    process_id: run.id,
                    operator: wk.id,
                    remote: false,
                },
            },
        );
    } else if let Some(&smp) = wk.carried_samples.first() {
        if st.occupied_by.is_none()
            && st.process.is_none()
            && !v
                .samples
                .iter()
                .any(|s| s.id == smp && s.thermally_compromised)
            && let Some(OperationDef::Load { version, .. }) = st.operation
        {
            move_or(
                world,
                st.interaction_pos,
                Command::LoadSelection {
                    station_id: st.id,
                    worker_id: wk.id,
                    version: version.get(),
                    samples: vec![smp],
                },
            );
        } else if let Some(info) = v.samples.iter().find(|s| s.id == smp)
            && let Some(slot) = v.storage_slots.iter().find(|sl| sl.id == info.home_slot)
        {
            move_or(
                world,
                slot.interaction_pos,
                Command::SubmitAction {
                    action: PhysicalAction::PlaceSample {
                        worker_id: wk.id,
                        sample_id: smp,
                        slot_id: slot.id,
                    },
                },
            );
        }
    } else if let Some(slot) = v
        .storage_slots
        .iter()
        .skip((wk.id.0 as usize * 5) % v.storage_slots.len())
        .find(|s| s.occupant.is_some())
        && let Some(smp) = slot.occupant
    {
        move_or(
            world,
            slot.interaction_pos,
            Command::SubmitAction {
                action: PhysicalAction::PickupSample {
                    worker_id: wk.id,
                    sample_id: smp,
                    slot_id: slot.id,
                },
            },
        );
    }
}
