#[path = "common/nibrt_dynamic.rs"]
mod nibrt_dynamic;

use nibrt_dynamic::{NibrtDynamicConfig, build_nibrt_dynamic_scenario};
use sim_core::*;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn idx(&mut self, len: usize) -> usize {
        (self.next_u64() as usize) % len
    }
}

fn assert_conservation(
    w: &World,
    expected_samples: usize,
    initial_reagents: &BTreeMap<ReagentId, u32>,
    restocked: &BTreeMap<ReagentId, u32>,
) {
    w.validate_invariants().expect("world invariants must hold");
    let v = w.view();
    assert_eq!(v.samples.len(), expected_samples, "sample count conserved");

    let mut seen_samples = HashSet::new();
    for smp in &v.samples {
        assert!(seen_samples.insert(smp.id), "unique sample {}", smp.id);
        match smp.location {
            SampleLocation::StorageSlot { slot_id } => {
                let slot = v.storage_slots.iter().find(|s| s.id == slot_id).unwrap();
                assert_eq!(slot.occupant, Some(smp.id));
            }
            SampleLocation::CarriedBy { worker_id } => {
                let wk = v.workers.iter().find(|wk| wk.id == worker_id).unwrap();
                assert!(wk.carried_samples.contains(&smp.id));
            }
            SampleLocation::InsideStation { station_id }
            | SampleLocation::StationOutput { station_id } => {
                assert!(v.stations.iter().any(|st| st.id == station_id));
            }
        }
    }

    for rv in &v.reagent_catalog {
        let init = initial_reagents.get(&rv.id).copied().unwrap_or(0);
        let add = restocked.get(&rv.id).copied().unwrap_or(0);
        assert_eq!(
            rv.in_stock + rv.carried_unconsumed + rv.total_consumed,
            init + add + rv.total_produced,
            "reagent {} conservation broken",
            rv.id
        );
    }

    let worker_ids: HashSet<WorkerId> = v.workers.iter().map(|wk| wk.id).collect();
    for st in &v.stations {
        if let Some(occ) = st.occupied_by {
            assert!(worker_ids.contains(&occ.worker_id));
        }
    }
}

fn random_action_command(rng: &mut SplitMix64, w: &World) -> Command {
    let v = w.view();
    let wk = &v.workers[rng.idx(v.workers.len())];
    let st = &v.stations[rng.idx(v.stations.len())];
    match rng.idx(11) {
        0..=3 => random_sample_or_move_command(rng, &v, wk, st),
        4..=6 => random_station_cycle_command(rng, &v, wk, st),
        _ => random_service_or_intervention_command(rng, &v, wk, st),
    }
}

fn random_sample_or_move_command(
    rng: &mut SplitMix64,
    v: &WorldView,
    wk: &WorkerView,
    st: &StationView,
) -> Command {
    match rng.idx(4) {
        0 | 1 => {
            let dest = if rng.idx(2) == 0 || v.storage_slots.is_empty() {
                st.interaction_pos
            } else {
                v.storage_slots[rng.idx(v.storage_slots.len())].interaction_pos
            };
            Command::SubmitAction {
                action: PhysicalAction::MoveWorker {
                    worker_id: wk.id,
                    destination: dest,
                },
            }
        }
        2 => {
            let occ: Vec<_> = v
                .storage_slots
                .iter()
                .filter_map(|s| s.occupant.map(|id| (s.id, id)))
                .collect();
            if occ.is_empty() {
                return Command::SubmitAction {
                    action: PhysicalAction::MoveWorker {
                        worker_id: wk.id,
                        destination: st.interaction_pos,
                    },
                };
            }
            let (slot_id, sample_id) = occ[rng.idx(occ.len())];
            Command::SubmitAction {
                action: PhysicalAction::PickupSample {
                    worker_id: wk.id,
                    sample_id,
                    slot_id,
                },
            }
        }
        _ => {
            let sid = wk
                .carried_samples
                .first()
                .copied()
                .or_else(|| v.samples.first().map(|s| s.id))
                .unwrap_or(SampleId(1));
            let home = v
                .samples
                .iter()
                .find(|s| s.id == sid)
                .map_or(StorageSlotId(1), |s| s.home_slot);
            Command::SubmitAction {
                action: PhysicalAction::PlaceSample {
                    worker_id: wk.id,
                    sample_id: sid,
                    slot_id: home,
                },
            }
        }
    }
}

fn random_station_cycle_command(
    rng: &mut SplitMix64,
    v: &WorldView,
    wk: &WorkerView,
    st: &StationView,
) -> Command {
    match rng.idx(3) {
        0 => {
            let smp = wk
                .carried_samples
                .first()
                .copied()
                .or_else(|| v.samples.first().map(|s| s.id))
                .unwrap_or(SampleId(1));
            if let Some(OperationDef::Load { version, .. }) = st.operation {
                let ver = if rng.idx(5) == 0 {
                    version.get() + 1
                } else {
                    version.get()
                };
                Command::LoadSelection {
                    station_id: st.id,
                    worker_id: wk.id,
                    version: ver,
                    samples: vec![smp],
                }
            } else {
                Command::SubmitAction {
                    action: PhysicalAction::LoadChamber {
                        worker_id: wk.id,
                        sample_id: smp,
                        station_id: st.id,
                    },
                }
            }
        }
        1 => {
            let pid = st.process.as_ref().map_or(ProcessId(1), |p| p.id);
            if st.operation.is_some() {
                Command::SubmitAction {
                    action: PhysicalAction::StartRun {
                        station_id: st.id,
                        process_id: pid,
                        operator: wk.id,
                        remote: false,
                    },
                }
            } else {
                Command::SubmitAction {
                    action: PhysicalAction::StartProcess {
                        station_id: st.id,
                        process_id: pid,
                    },
                }
            }
        }
        _ => {
            let smp = st
                .output_sample
                .or_else(|| st.process.as_ref().and_then(|p| p.sample_id))
                .unwrap_or(SampleId(1));
            Command::SubmitAction {
                action: PhysicalAction::UnloadChamber {
                    worker_id: wk.id,
                    sample_id: smp,
                    station_id: st.id,
                },
            }
        }
    }
}

fn random_service_or_intervention_command(
    rng: &mut SplitMix64,
    v: &WorldView,
    wk: &WorkerView,
    st: &StationView,
) -> Command {
    match rng.idx(4) {
        0 => {
            let faulted = v
                .stations
                .iter()
                .find(|s| s.service.fault && s.service.job.is_none())
                .unwrap_or(st);
            Command::SubmitAction {
                action: PhysicalAction::Maintain {
                    station_id: faulted.id,
                    operator: wk.id,
                    generation: faulted.service.generation,
                },
            }
        }
        1 => Command::SubmitAction {
            action: PhysicalAction::SanitizeRoom {
                worker_id: wk.id,
                room_id: v.rooms.first().map_or(RoomId(1), |r| r.id),
                duration_ticks: 2,
            },
        },
        2 => Command::ApplyIntervention {
            intervention: WorldIntervention::SetStationSupply {
                station_id: st.id,
                available: rng.idx(3) != 0,
            },
        },
        _ => {
            if let Some(job_id) = v.workers.iter().find_map(|w| w.active_job_id) {
                Command::ApplyIntervention {
                    intervention: WorldIntervention::CancelJob { job_id },
                }
            } else if let Some(rv) = v.reagent_catalog.first() {
                Command::ApplyIntervention {
                    intervention: WorldIntervention::RestockTypedReagent {
                        reagent_id: rv.id,
                        amount: 1,
                    },
                }
            } else {
                Command::ApplyIntervention {
                    intervention: WorldIntervention::RestockReagent { amount: 1 },
                }
            }
        }
    }
}

fn run_fuzz_trajectory(scenario: ScenarioDef, with_workflow: bool, seed: u64, ticks: u64) {
    let mut rng = SplitMix64(seed);
    let mut w = if with_workflow {
        World::new(scenario.clone()).expect("build workflow world")
    } else {
        World::new_physical_only(scenario.clone().split().0).expect("build physical world")
    };
    let expected_samples = w.view().samples.len();
    let initial_reagents: BTreeMap<ReagentId, u32> = w
        .view()
        .reagent_catalog
        .iter()
        .map(|r| (r.id, r.in_stock + r.carried_unconsumed))
        .collect();
    let mut restocked: BTreeMap<ReagentId, u32> = BTreeMap::new();

    for t in 0..ticks {
        for _ in 0..3 {
            let cmd = random_action_command(&mut rng, &w);
            let before = w.clone();
            let out = w.apply_command(cmd.clone());
            if matches!(out, CommandOutcome::Rejected { .. }) {
                assert!(
                    w == before,
                    "rejected {cmd:?} mutated world at t{t}, seed {seed}: {out:?}"
                );
            }
            if !matches!(out, CommandOutcome::Rejected { .. })
                && let Command::ApplyIntervention {
                    intervention: WorldIntervention::RestockTypedReagent { reagent_id, amount },
                } = cmd
            {
                *restocked.entry(reagent_id).or_default() += amount;
            }
        }
        w.step_tick();
        assert_conservation(&w, expected_samples, &initial_reagents, &restocked);
        if t == ticks / 3 || t == (ticks * 2) / 3 {
            let tick = w.now_tick();
            let checkpoint = if with_workflow {
                World::replay(scenario.clone(), w.command_log(), tick)
            } else {
                World::replay_physical(scenario.clone().split().0, w.command_log(), tick)
            }
            .unwrap();
            assert!(checkpoint == w, "checkpoint replay seed={seed} t={tick}");
            let json = w.save_snapshot_json().expect("save snapshot");
            w = World::load_snapshot_json(&json).expect("load snapshot");
            assert_conservation(&w, expected_samples, &initial_reagents, &restocked);
        }
    }

    let replayed = if with_workflow {
        World::replay(scenario, w.command_log(), SimTick(ticks)).expect("replay workflow")
    } else {
        World::replay_physical(scenario.split().0, w.command_log(), SimTick(ticks))
            .expect("replay physical")
    };
    assert!(replayed == w, "final replay seed={seed} ticks={ticks}");
}

#[test]
fn s17_and_s20_multi_seed_physical_fuzz_preserves_invariants_and_replay() {
    let s20: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/demos/s20_facilities.json")).unwrap();
    for seed in [101u64, 202, 303] {
        run_fuzz_trajectory(ScenarioDef::s17_physical(), false, seed, 400);
        run_fuzz_trajectory(s20.clone(), false, seed + 10, 400);
        run_fuzz_trajectory(s20.clone(), true, seed + 20, 400);
    }
}

#[test]
fn nibrt_five_suite_dynamic_multi_seed_fuzz() {
    let physical_sc = build_nibrt_dynamic_scenario(NibrtDynamicConfig {
        num_workers: 24,
        num_samples: 24,
        with_workflow: false,
    });
    let workflow_sc = build_nibrt_dynamic_scenario(NibrtDynamicConfig {
        num_workers: 24,
        num_samples: 24,
        with_workflow: true,
    });
    for seed in [7001u64, 7002] {
        run_fuzz_trajectory(physical_sc.clone(), false, seed, 500);
        run_fuzz_trajectory(workflow_sc.clone(), true, seed + 100, 500);
    }
}

#[test]
fn nibrt_airlock_contention_storm_drains_cleanly_after_supply_restored() {
    let sc = build_nibrt_dynamic_scenario(NibrtDynamicConfig {
        num_workers: 36,
        num_samples: 24,
        with_workflow: false,
    });
    let mut w = World::new_physical_only(sc.split().0).expect("nibrt physical");
    let targets = [
        GridPos { x: 15, y: 44 },
        GridPos { x: 37, y: 44 },
        GridPos { x: 13, y: 6 },
        GridPos { x: 30, y: 12 },
        GridPos { x: 61, y: 21 },
        GridPos { x: 30, y: 29 },
    ];
    let worker_ids: Vec<_> = w.view().workers.iter().map(|p| p.id).collect();
    for (i, &wid) in worker_ids.iter().enumerate() {
        let out = w.apply_command(Command::SubmitAction {
            action: PhysicalAction::MoveWorker {
                worker_id: wid,
                destination: targets[i % targets.len()],
            },
        });
        assert!(
            matches!(out, CommandOutcome::Accepted { .. }),
            "{wid}: {out:?}"
        );
    }
    let mut arrival = vec![None; worker_ids.len()];
    let mut peak = 0;
    let mut waiting = BTreeMap::<WorkerId, u32>::new();
    for t in 0..236 {
        if matches!(t, 6 | 16) {
            let outcome = w.apply_intervention(WorldIntervention::SetStationSupply {
                station_id: StationId(30),
                available: t == 16,
            });
            assert!(
                !matches!(outcome, CommandOutcome::Rejected { .. }),
                "{outcome:?}"
            );
        }
        w.step_tick();
        w.validate_invariants().unwrap();
        let v = w.view();
        for lock in w.airlocks() {
            for &id in &lock.queue {
                *waiting.entry(id).or_default() += 1;
            }
        }
        peak = peak.max(
            v.interlocks
                .iter()
                .map(|(_, l)| l.queue_len)
                .max()
                .unwrap_or(0),
        );
        for (i, &wid) in worker_ids.iter().enumerate() {
            let wk = v.workers.iter().find(|wk| wk.id == wid).unwrap();
            if !wk.busy && wk.pos == targets[i % targets.len()] {
                arrival[i].get_or_insert(t + 1);
            }
        }
    }
    assert!(peak >= 2, "no observed contention, peak={peak}");
    assert!(
        arrival.iter().all(Option::is_some),
        "unfinished: {arrival:?}"
    );
    for (i, &id) in worker_ids.iter().enumerate() {
        let v = w.view();
        let worker = v.workers.iter().find(|x| x.id == id).unwrap();
        assert!(!worker.busy && worker.pos == targets[i % targets.len()]);
    }
    eprintln!(
        "storm arrivals={} peak_queue={peak} last_arrival={:?} max_total_queue_ticks={:?}",
        arrival.len(),
        arrival.iter().max(),
        waiting.values().max()
    );
    for (_, lock) in &w.view().interlocks {
        assert_eq!(lock.queue_len, 0, "airlock queue must drain");
        assert_eq!(lock.occupant, None, "airlock occupant must clear");
    }
}

#[test]
fn multi_waiter_passing_bay_triangle_does_not_deadlock() {
    let mut sc: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/demos/s20_facilities.json")).unwrap();
    sc.doors[0].interlock.as_mut().unwrap().supply = None;
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let move_to = |w: &mut World, id: u32, x: i32, y: i32| {
        let out = w.apply_command(Command::SubmitAction {
            action: PhysicalAction::MoveWorker {
                worker_id: WorkerId(id),
                destination: GridPos { x, y },
            },
        });
        assert!(matches!(out, CommandOutcome::Accepted { .. }), "{out:?}");
    };
    move_to(&mut w, 5, 7, 3);
    move_to(&mut w, 6, 3, 3);
    move_to(&mut w, 4, 3, 3);
    for _ in 0..40 {
        w.step_tick();
        w.validate_invariants().unwrap();
    }
    for (id, x) in [(5, 7), (6, 3), (4, 3)] {
        let pos = w
            .view()
            .workers
            .iter()
            .find(|wk| wk.id == WorkerId(id))
            .unwrap()
            .pos;
        assert_eq!(pos, GridPos { x, y: 3 }, "worker {id} stuck at {pos:?}");
    }
    assert_eq!(w.view().interlocks[0].1.queue_len, 0);
}
