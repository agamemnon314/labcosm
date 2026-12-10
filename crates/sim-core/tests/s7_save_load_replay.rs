use sim_core::{
    Command, RecordedCommand, SNAPSHOT_SCHEMA_V6, SNAPSHOT_SCHEMA_V7, ScenarioDef, SimTick,
    SnapshotError, TaskStatus, WorkerId, World, WorldSnapshot,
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
            expected: SNAPSHOT_SCHEMA_V7,
            ..
        }
    ));
    let v6_json = serde_json::to_string(&WorldSnapshot {
        schema_version: SNAPSHOT_SCHEMA_V6.to_owned(),
        world: before.clone(),
    })
    .expect("serialize v6 schema");
    assert!(matches!(
        world.try_replace_from_snapshot_json(&v6_json),
        Err(SnapshotError::UnsupportedSchema {
            expected: SNAPSHOT_SCHEMA_V7,
            ..
        })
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

#[test]
fn s7_06_tampered_valid_json_snapshots_violating_physical_invariants_are_rejected() {
    let mut base = World::new(ScenarioDef::s9_default()).unwrap();
    base.advance_to(SimTick(2)).unwrap();
    let live_snapshot_json = base.save_snapshot_json().unwrap();
    let before = base.clone();

    let assert_rejected = |mutated_val: serde_json::Value, label: &str| {
        let mut live = before.clone();
        let raw = serde_json::to_string(&mutated_val).unwrap();
        let err = live
            .try_replace_from_snapshot_json(&raw)
            .expect_err(&format!("{label} must be rejected by validate_invariants"));
        assert!(
            matches!(err, SnapshotError::InvalidState(_)),
            "{label} expected InvalidState, got {err:?}"
        );
        assert_eq!(live, before, "{label} must not mutate live world");
    };

    // 1. Duplicate reservation on the same capacity-1 station
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        let first_res = v["world"]["reservations"]["reservations"][0].clone();
        v["world"]["reservations"]["reservations"]
            .as_array_mut()
            .unwrap()
            .push(first_res);
        assert_rejected(v, "duplicate station reservation");
    }

    // 2. Orphan reservation whose claimant worker has cur_job == null
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v["world"]["workers"][0]["cur_job"] = serde_json::Value::Null;
        v["world"]["workers"][0]["cur_driver"] = serde_json::Value::Null;
        assert_rejected(v, "orphan reservation for idle worker");
    }

    // 3. Discontinuous pather.remaining_steps (teleport jump > 1 cell)
    {
        let mut s2 = World::new(ScenarioDef::s2_detour_default()).unwrap();
        let _ = s2.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(1),
            station_id: sim_core::StationId(1),
            duration_ticks: None,
        });
        let s2_json = s2.save_snapshot_json().unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&s2_json).unwrap();
        v["world"]["workers"][0]["pather"]["remaining_steps"][0] =
            serde_json::json!({"x": 3, "y": 2});
        let mut live_s2 = s2.clone();
        let raw = serde_json::to_string(&v).unwrap();
        let err = live_s2.try_replace_from_snapshot_json(&raw).unwrap_err();
        assert!(matches!(err, SnapshotError::InvalidState(_)));
        assert_eq!(live_s2, s2);
    }

    // 4. Two samples occupying the same StorageSlot
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v["world"]["samples"][1]["location"] = serde_json::json!({
            "kind": "storage_slot",
            "slot_id": 3
        });
        v["world"]["samples"][2]["location"] = serde_json::json!({
            "kind": "storage_slot",
            "slot_id": 3
        });
        assert_rejected(v, "two samples in same storage slot");
    }

    // 5. Sample InsideStation while station autonomous_process is null
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v["world"]["samples"][1]["location"] = serde_json::json!({
            "kind": "inside_station",
            "station_id": 1
        });
        assert_rejected(v, "sample InsideStation without autonomous_process");
    }

    // 6. Physically impossible CarriedBy locations: two samples on same worker, and unknown worker
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v["world"]["samples"][1]["location"] = serde_json::json!({
            "kind": "carried_by",
            "worker_id": 1
        });
        v["world"]["samples"][2]["location"] = serde_json::json!({
            "kind": "carried_by",
            "worker_id": 1
        });
        assert_rejected(v, "two samples carried by same worker");

        let mut v_unknown: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v_unknown["world"]["samples"][1]["location"] = serde_json::json!({
            "kind": "carried_by",
            "worker_id": 999
        });
        assert_rejected(v_unknown, "sample carried by unknown worker");
    }

    // 7. Reagent conservation broken (total_received tampered) & reserved_in_stock > in_stock
    {
        let mut v: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v["world"]["reagents"]["1"]["total_received"] = serde_json::json!(99);
        assert_rejected(v, "reagent conservation mismatch");

        let mut v2: serde_json::Value = serde_json::from_str(&live_snapshot_json).unwrap();
        v2["world"]["reagents"]["1"]["reserved_in_stock"] = serde_json::json!(99);
        assert_rejected(v2, "reagent reserved_in_stock > in_stock");
    }
}
