use sim_core::{
    Command, CommandOutcome, RejectReason, SampleId, SampleLocation, ScenarioDef, SimTick,
    StationId, StorageSlotId, TaskBlockReason, TaskId, TaskStatus, WorkerId, World,
};

#[test]
fn s8_01_hand_calculated_single_sample_lifecycle_and_unique_location_every_tick() {
    let scenario: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/s8_sample_lifecycle.json"))
            .expect("s8 scenario json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s8_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    let expected_loc = |t: u64| -> SampleLocation {
        match t {
            0..=4 => SampleLocation::CarriedBy {
                worker_id: WorkerId(1),
            },
            5..=8 => SampleLocation::InsideStation {
                station_id: StationId(1),
            },
            9 => SampleLocation::StationOutput {
                station_id: StationId(1),
            },
            10..=12 => SampleLocation::CarriedBy {
                worker_id: WorkerId(1),
            },
            _ => SampleLocation::StorageSlot {
                slot_id: StorageSlotId(1),
            },
        }
    };

    for t in 0..=15 {
        let view = world.view();
        assert_eq!(view.now_tick, SimTick(t));
        assert_eq!(view.samples.len(), 2);
        assert_eq!(
            view.samples[0].location,
            expected_loc(t),
            "mismatch at t={t}"
        );
        assert_eq!(
            view.samples[1].location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(2)
            },
            "SMP2 must stay undisturbed at t={t}"
        );
        match t {
            0..=4 => {
                assert_eq!(view.workers[0].carried_sample, Some(SampleId(1)));
                assert!(view.station.is_busy);
                assert_eq!(view.station.output_sample, None);
            }
            5..=8 => {
                assert_eq!(view.workers[0].carried_sample, None);
                assert!(!view.workers[0].busy);
                assert!(view.station.is_busy);
                assert_eq!(view.station.output_sample, None);
            }
            9 => {
                assert!(view.station.is_busy);
                assert_eq!(view.station.output_sample, Some(SampleId(1)));
            }
            10..=12 => {
                assert_eq!(view.workers[0].carried_sample, Some(SampleId(1)));
                assert!(!view.station.is_busy);
                assert_eq!(view.station.output_sample, None);
            }
            13..=15 => {
                assert_eq!(view.workers[0].carried_sample, None);
                assert!(!view.workers[0].busy);
                assert_eq!(view.completed_count, 1);
                assert!(matches!(view.tasks[0].status, TaskStatus::Completed { .. }));
            }
            _ => {}
        }
        world.step_tick();
    }
}

#[test]
fn s8_02_station_output_blocks_next_task_until_unload_completes() {
    let mut s = ScenarioDef::s8_default();
    s.initial_tasks.push(sim_core::InitialTaskDef {
        station_id: StationId(1),
        sample_id: Some(SampleId(2)),
        duration_ticks: Some(2),
        auto_ticks: Some(4),
        unload_ticks: Some(1),
        ..Default::default()
    });
    let mut world = World::new(s).unwrap();
    world.advance_to(SimTick(9)).unwrap();

    let v9 = world.view();
    assert_eq!(v9.station.output_sample, Some(SampleId(1)));
    assert_eq!(
        v9.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(matches!(v9.tasks[1].status, TaskStatus::Pending));
    assert!(v9.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::StationOutputBlocked {
                    station_id: StationId(1),
                    blocking_sample: SampleId(1)
                }
            )
    }));

    world.advance_to(SimTick(13)).unwrap();
    let v13 = world.view();
    assert_eq!(
        v13.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert!(v13.workers[0].busy && v13.workers[0].moving);
    assert_eq!(v13.completed_count, 1);

    // W1 walks 1 cell (1,3)->(2,3) during [13,14) and picks up SMP2 at t=14
    world.advance_to(SimTick(14)).unwrap();
    assert_eq!(world.view().workers[0].carried_sample, Some(SampleId(2)));

    world.advance_to(SimTick(25)).unwrap();
    let v28 = world.view();
    assert_eq!(v28.completed_count, 2);
    assert_eq!(
        v28.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        v28.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
}

#[test]
fn s8_03_cancel_while_carrying_triggers_safe_return_without_losing_or_duplicating_sample() {
    let mut world = World::new(ScenarioDef::s8_default()).unwrap();
    world.advance_to(SimTick(2)).unwrap(); // mid-walk carrying SMP1
    assert_eq!(world.view().workers[0].carried_sample, Some(SampleId(1)));

    let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(
        outcome,
        CommandOutcome::CancelRequested {
            task_id: TaskId(1),
            ..
        }
    ));

    let dup = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(
        dup,
        CommandOutcome::Rejected {
            reason: RejectReason::TaskAlreadyCancelling { .. }
        }
    ));

    world.advance_to(SimTick(10)).unwrap();
    let v = world.view();
    assert_eq!(
        v.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(v.workers[0].carried_sample, None);
    assert!(!v.station.is_busy);
    assert_eq!(v.completed_count, 0);
    assert_eq!(v.cancelled_count, 1);
    assert!(matches!(v.tasks[0].status, TaskStatus::Cancelled { .. }));
}

#[test]
fn s8_04_cancel_during_autonomous_phase_completes_mandatory_unload_and_returns_home() {
    let mut world = World::new(ScenarioDef::s8_default()).unwrap();
    world.advance_to(SimTick(6)).unwrap(); // SMP1 is InsideStation(S1)
    assert_eq!(
        world.view().samples[0].location,
        SampleLocation::InsideStation {
            station_id: StationId(1)
        }
    );

    let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(outcome, CommandOutcome::CancelRequested { .. }));

    world.advance_to(SimTick(14)).unwrap();
    let v = world.view();
    assert_eq!(
        v.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(v.station.output_sample, None);
    assert!(!v.station.is_busy);
    assert_eq!(v.completed_count, 0);
    assert_eq!(v.cancelled_count, 1);
    assert!(matches!(v.tasks[0].status, TaskStatus::Cancelled { .. }));
}

#[test]
fn s8_05_mid_run_snapshot_save_restore_preserves_sample_ownership() {
    let mut continuous = World::new(ScenarioDef::s8_default()).unwrap();
    continuous.advance_to(SimTick(4)).unwrap(); // mid-load carrying SMP1 at station
    let snap = continuous.save_snapshot_json().unwrap();
    continuous.advance_to(SimTick(20)).unwrap();

    let mut restored = World::load_snapshot_json(&snap).unwrap();
    assert_eq!(
        restored.view().samples[0].location,
        SampleLocation::CarriedBy {
            worker_id: WorkerId(1)
        }
    );
    restored.advance_to(SimTick(20)).unwrap();
    assert_eq!(continuous.state_digest(), restored.state_digest());
    assert_eq!(restored.view().completed_count, 1);
}
