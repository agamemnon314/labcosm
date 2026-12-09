use PhysicalAction::*;
use sim_core::*;

const W: WorkerId = WorkerId(1);
const C: StorageSlotId = StorageSlotId(1);
const S: SampleId = SampleId(1);
const E: StationId = StationId(1);
const P: ProcessId = ProcessId(1);

fn pickup(worker_id: WorkerId) -> PhysicalAction {
    PickupSample {
        worker_id,
        sample_id: S,
        slot_id: C,
    }
}

fn action(t: u64) -> Option<PhysicalAction> {
    Some(match t {
        0 => pickup(W),
        1 | 9 => MoveWorker {
            worker_id: W,
            destination: GridPos {
                x: if t == 1 { 3 } else { 1 },
                y: 3,
            },
        },
        3 => LoadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
        5 => StartProcess {
            station_id: E,
            process_id: P,
        },
        8 => UnloadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
        11 => PlaceSample {
            worker_id: W,
            sample_id: S,
            slot_id: C,
        },
        _ => return None,
    })
}

fn submit(world: &mut World, action: PhysicalAction) -> Option<JobId> {
    let snapshot = world.save_snapshot();
    assert_eq!(world.check_action(&action), Ok(()));
    assert_eq!(world.save_snapshot(), snapshot);
    let result = world.apply_command(Command::SubmitAction { action });
    world.validate_invariants().unwrap();
    match result {
        CommandOutcome::Accepted {
            job_id,
            expected_end_tick,
            ..
        } => {
            assert!(expected_end_tick > world.now_tick());
            Some(job_id)
        }
        CommandOutcome::ProcessStarted { process_id: P } => None,
        other => panic!("{action:?} rejected: {other:?}"),
    }
}

fn step(world: &mut World) {
    if let Some(a) = action(world.now_tick().0) {
        submit(world, a);
    }
    world.step_tick();
    world.validate_invariants().unwrap();
}

fn until(t: u64) -> World {
    let mut world = World::new(ScenarioDef::s17_physical()).unwrap();
    for _ in 0..t {
        step(&mut world);
    }
    world
}

fn assert_rejected(w: &mut World, action: PhysicalAction, expected: ActionBlock) {
    let before = w.save_snapshot();
    assert_eq!(w.check_action(&action), Err(expected));
    assert_eq!(
        w.apply_command(Command::SubmitAction { action }),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked { reason: expected }
        }
    );
    assert_eq!(before, w.save_snapshot());
}

#[test]
fn no_orders_twelve_ticks_and_exact_mid_run_restore() {
    let mut w = until(0);
    let mut restored: Option<World> = None;
    for (t, exposure) in [0, 1, 2, 3, 4, 4, 4, 4, 4, 5, 6, 7].into_iter().enumerate() {
        step(&mut w);
        if let Some(r) = restored.as_mut() {
            step(r);
            assert_eq!(r.save_snapshot(), w.save_snapshot());
        }
        let v = w.view();
        let tick = t + 1;
        assert_eq!(v.now_tick, SimTick(tick as u64));
        assert!(v.tasks.is_empty());
        assert_eq!(v.samples[0].ambient_exposure_ticks, exposure, "t={tick}");
        assert_eq!(
            v.samples[0].location,
            match tick {
                5..=8 => SampleLocation::InsideStation { station_id: E },
                12 => SampleLocation::StorageSlot { slot_id: C },
                _ => SampleLocation::CarriedBy { worker_id: W },
            }
        );
        match tick {
            1 => assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(JobId(1)))),
            5..=8 => {
                let run = w.process(E).unwrap();
                assert_eq!((run.id, run.task_ref), (P, None));
                assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
                assert!(!v.workers[0].busy);
                assert_eq!(
                    run.stage,
                    match tick {
                        5 => ProcessStage::Loaded,
                        8 => ProcessStage::CompletedInChamber,
                        _ => ProcessStage::Running,
                    }
                );
                assert_eq!(run.ticks_remaining, 8 - tick as u64);
                if tick == 6 {
                    restored =
                        Some(World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap());
                    assert_eq!(
                        w.save_snapshot(),
                        restored.as_ref().unwrap().save_snapshot()
                    );
                    assert_rejected(&mut w, action(5).unwrap(), ActionBlock::NotLoaded);
                    assert_rejected(&mut w, action(8).unwrap(), ActionBlock::StillRunning);
                }
            }
            9 => {
                assert_eq!(w.process(E), None);
                assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(JobId(4))));
            }
            12 => assert_eq!(w.material_claim(S), None),
            _ => {}
        }
    }
    assert_eq!(
        w.physical_events()
            .iter()
            .map(|e| e.tick.0)
            .collect::<Vec<_>>(),
        [1, 5, 5, 8, 8, 9, 12]
    );
    assert!(matches!(
        w.physical_events()[3].kind,
        PhysicalEventKind::ProcessPhysicallyCompleted {
            process: P,
            station: E
        }
    ));
    assert!(matches!(
        w.physical_events()[4].kind,
        PhysicalEventKind::OutputAvailable {
            sample: S,
            station: E
        }
    ));
    let replay = World::replay(ScenarioDef::s17_physical(), w.command_log(), SimTick(12)).unwrap();
    assert_eq!(replay.save_snapshot(), w.save_snapshot());
}

#[test]
fn loaded_withdrawal_has_no_completion_or_history() {
    let mut w = until(5);
    w.advance_to(SimTick(8)).unwrap();
    assert_eq!(w.process(E).unwrap().stage, ProcessStage::Loaded);
    assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
    assert_eq!(w.physical_events().len(), 2);
    submit(&mut w, action(8).unwrap());
    assert_rejected(&mut w, action(5).unwrap(), ActionBlock::StationBusy);
    w.step_tick();
    assert!(w.process(E).is_none());
    let sample = &w.view().samples[0];
    assert!(sample.completed_stations.is_empty());
    assert_eq!(sample.location, SampleLocation::CarriedBy { worker_id: W });
}

#[test]
fn first_claim_wins_before_any_tick_and_cancel_releases_it() {
    let mut scenario = ScenarioDef::s17_physical();
    scenario.extra_workers.push(WorkerDef {
        id: WorkerId(2),
        ..scenario.worker.clone()
    });
    let mut w = World::new(scenario).unwrap();
    let job_id = submit(&mut w, pickup(W)).unwrap();
    assert_rejected(&mut w, pickup(WorkerId(2)), ActionBlock::SampleClaimed);
    w.apply_command(Command::CancelJob { job_id });
    assert_eq!(w.material_claim(S), None);
    submit(&mut w, pickup(WorkerId(2)));
    w.step_tick();
    assert_eq!(w.view().workers[1].carried_sample, Some(S));
}

#[test]
fn cancelled_chamber_transfer_preserves_current_container() {
    for t in [3, 8] {
        let mut w = until(t);
        let job_id = submit(&mut w, action(t).unwrap()).unwrap();
        if t == 3 {
            w.step_tick();
        }
        w.apply_command(Command::CancelJob { job_id });
        w.validate_invariants().unwrap();
        if t == 3 {
            assert!(w.process(E).is_none());
            assert_eq!(w.view().workers[0].carried_sample, Some(S));
        } else {
            assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
        }
        submit(&mut w, action(t).unwrap());
    }
}

#[test]
fn v4_refuses_corrupted_process_or_custody_and_rejects_v3_before_body_decode() {
    let w = until(6);
    let snapshot = serde_json::to_value(w.save_snapshot()).unwrap();
    assert_eq!(snapshot["schema_version"], SNAPSHOT_SCHEMA_V4);
    for (ptr, value) in [
        (
            "/world/stations/0/autonomous_process/id",
            serde_json::json!(99),
        ),
        (
            "/world/stations/0/autonomous_process/ticks_remaining",
            serde_json::json!(99),
        ),
        ("/world/samples/0/claim", serde_json::Value::Null),
    ] {
        let mut copy = snapshot.clone();
        *copy.pointer_mut(ptr).expect(ptr) = value;
        assert!(
            World::load_snapshot_json(&copy.to_string()).is_err(),
            "{ptr}"
        );
    }
    assert!(matches!(
        World::load_snapshot_json(
            &serde_json::json!({"schema_version":SNAPSHOT_SCHEMA_V3}).to_string()
        ),
        Err(SnapshotError::UnsupportedSchema { .. })
    ));
}

#[test]
fn a_move_job_cannot_impersonate_the_last_transfer_or_invent_a_claim() {
    let w = until(3);
    let mut snapshot = serde_json::to_value(w.save_snapshot()).unwrap();
    let claim = snapshot.pointer_mut("/world/samples/0/claim").unwrap();
    assert_eq!(
        *claim,
        serde_json::to_value(MaterialClaim::Job(JobId(1))).unwrap()
    );
    *claim = serde_json::to_value(MaterialClaim::Job(JobId(2))).unwrap();
    assert!(World::load_snapshot_json(&snapshot.to_string()).is_err());
}

#[test]
fn transfer_duration_belongs_to_the_slot_and_only_commits_at_its_boundary() {
    let mut scenario = ScenarioDef::s17_physical();
    scenario.storage_slots[0].transfer_ticks = 2;
    let mut w = World::new(scenario).unwrap();
    submit(&mut w, pickup(W));
    w.step_tick();
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StorageSlot { slot_id: C }
    );
    w.step_tick();
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, 0);
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::CarriedBy { worker_id: W }
    );
}
