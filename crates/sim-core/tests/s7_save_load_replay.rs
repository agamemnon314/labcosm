use sim_core::{
    Command, RecordedCommand, SNAPSHOT_SCHEMA_V1, ScenarioDef, SimTick, SnapshotError, TaskStatus,
    WorkerId, World, WorldSnapshot,
};

#[test]
fn s7_01_mid_walk_save_restore_matches_continuous_run() {
    let scenario = ScenarioDef::s7_default();
    let mut continuous = World::new(scenario.clone()).expect("s7 scenario");
    continuous.advance_to(SimTick(1)).expect("t=1");
    assert!(continuous.view().workers[0].moving);
    assert_eq!(continuous.view().wait_queue.len(), 1);

    let json = continuous.save_snapshot_json().expect("save mid-walk");
    let mut restored = World::load_snapshot_json(&json).expect("load mid-walk");

    continuous.advance_to(SimTick(20)).expect("continuous t=20");
    restored.advance_to(SimTick(20)).expect("restored t=20");

    assert_eq!(restored.view().completed_count, 2);
    assert_eq!(restored.state_digest(), continuous.state_digest());
    assert_eq!(restored.view(), continuous.view());
}

#[test]
fn s7_02_mid_manual_setup_with_wait_queue_save_restore_matches() {
    let scenario = ScenarioDef::s7_default();
    let mut continuous = World::new(scenario).expect("s7 scenario");
    continuous.advance_to(SimTick(4)).expect("t=4 mid setup");
    let v4 = continuous.view();
    assert!(!v4.workers[0].moving);
    assert!(v4.workers[0].busy);
    assert_eq!(v4.wait_queue.len(), 1);

    let json = continuous.save_snapshot_json().expect("save mid-work");
    let mut restored = World::load_snapshot_json(&json).expect("load mid-work");

    continuous.advance_to(SimTick(17)).expect("continuous t=17");
    restored.advance_to(SimTick(17)).expect("restored t=17");

    assert_eq!(restored.view().completed_count, 2);
    assert_eq!(restored.state_digest(), continuous.state_digest());
}

#[test]
fn s7_03_mid_autonomous_phase_save_restore_preserves_station_and_ids() {
    let scenario = ScenarioDef::s7_default();
    let mut continuous = World::new(scenario).expect("s7 scenario");
    continuous.advance_to(SimTick(7)).expect("t=7 mid auto");
    let v7 = continuous.view();
    assert!(!v7.workers[0].busy);
    let auto = v7.station.autonomous.as_ref().expect("auto running at t=7");
    assert_eq!(auto.ticks_spent, 2);
    assert_eq!(auto.ticks_remaining, 4);

    let json = continuous.save_snapshot_json().expect("save mid-auto");
    let mut restored = World::load_snapshot_json(&json).expect("load mid-auto");

    continuous.advance_to(SimTick(11)).expect("continuous t=11");
    restored.advance_to(SimTick(11)).expect("restored t=11");
    assert_eq!(restored.view().completed_count, 1);
    assert_eq!(restored.state_digest(), continuous.state_digest());

    // Enqueue a follow-up after restore to verify monotonic UniqueIdsManager continuity
    let out_c = continuous.apply_command(Command::EnqueueManualCheck {
        station_id: v7.station.id,
        duration_ticks: Some(3),
    });
    let out_r = restored.apply_command(Command::EnqueueManualCheck {
        station_id: v7.station.id,
        duration_ticks: Some(3),
    });
    assert_eq!(out_c, out_r);

    continuous.advance_to(SimTick(25)).expect("continuous t=25");
    restored.advance_to(SimTick(25)).expect("restored t=25");
    assert_eq!(restored.state_digest(), continuous.state_digest());
}

#[test]
fn s7_04_corrupt_or_wrong_schema_snapshot_rejected_without_mutating_running_world() {
    let scenario = ScenarioDef::s7_default();
    let mut world = World::new(scenario).expect("s7");
    world.advance_to(SimTick(4)).expect("t=4");
    let before = world.clone();

    let err_parse = world
        .try_replace_from_snapshot_json("{not valid json")
        .expect_err("corrupt JSON must fail");
    assert!(matches!(err_parse, SnapshotError::Parse(_)));
    assert_eq!(world, before);

    let bad_schema = WorldSnapshot {
        schema_version: "pd-world-snapshot-v99".to_owned(),
        world: before.clone(),
    };
    let bad_schema_json = serde_json::to_string(&bad_schema).expect("serialize bad schema");
    let err_schema = world
        .try_replace_from_snapshot_json(&bad_schema_json)
        .expect_err("wrong schema must fail");
    assert!(matches!(
        err_schema,
        SnapshotError::UnsupportedSchema {
            expected: SNAPSHOT_SCHEMA_V1,
            ..
        }
    ));
    assert_eq!(world, before);
}

#[test]
fn s7_05_command_log_replay_reproduces_identical_world_and_events() {
    let scenario = ScenarioDef::s1_default();
    let mut live = World::new(scenario.clone()).expect("s1");
    let _ = live.apply_command(Command::EnqueueManualCheck {
        station_id: live.view().station.id,
        duration_ticks: Some(4),
    });
    live.advance_to(SimTick(2)).expect("t=2");
    let _ = live.apply_command(Command::CancelTask {
        task_id: sim_core::TaskId(1),
    });
    let _ = live.apply_command(Command::EnqueueManualCheck {
        station_id: live.view().station.id,
        duration_ticks: Some(5),
    });
    live.advance_to(SimTick(10)).expect("t=10");

    let recorded: Vec<RecordedCommand> = live.command_log().to_vec();
    assert_eq!(recorded.len(), 3);
    let replayed = World::replay(scenario, &recorded, SimTick(10)).expect("replay t=10");

    assert_eq!(replayed.view().completed_count, 1);
    assert_eq!(replayed.view().cancelled_count, 1);
    assert!(matches!(
        replayed.view().tasks[1].status,
        TaskStatus::Completed {
            worker_id: WorkerId(1),
            completed_tick: SimTick(7),
            ..
        }
    ));
    assert_eq!(replayed.state_digest(), live.state_digest());
}
