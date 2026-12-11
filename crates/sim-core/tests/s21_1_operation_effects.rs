use serde_json::{Value, json};
use sim_core::*;

const SCENE: &str = include_str!("../../../scenarios/demos/s21_1_effect_boundary.json");

#[test]
fn batch_yields_follow_each_members_clock_in_both_modes() {
    for (mode, second_finish) in [
        (json!({"mode":"parallel_batch"}), 5),
        (
            json!({"mode":"serial_batch","availability":"item_availability"}),
            7,
        ),
    ] {
        let mut s = scene();
        s["station"]["batch_spec"] = json!({"mode":mode,"capacity_units":2});
        for (idx, duration, amount) in [(0, 2, 1), (2, 4, 3)] {
            let n = &mut s["task_graph"]["nodes"][idx];
            n.as_object_mut().unwrap().remove("assigned_worker");
            n["spec"]["facility"] = json!({"target":{"kind":"station","station_id":1},
                "family_id":1,"batch":{"units":1,"min_batch_units":2}});
            n["spec"]["time"] = json!({"work_ticks":1,"auto_ticks":duration});
            n["spec"]["material"]["produces"] = json!([{"reagent_id":1,"amount":amount}]);
        }
        let mut w = world(s);
        advance(&mut w, 2);
        assert_eq!(units(&w), 0);
        advance(&mut w, 3);
        assert_eq!(units(&w), 1);
        let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
        advance(&mut w, second_finish - 1);
        assert_eq!(units(&w), 1);
        advance(&mut w, second_finish);
        assert_eq!(units(&w), 4);
        advance(&mut w, 10);
        assert_eq!(units(&w), 4);
    }
}

#[test]
fn dirty_station_is_reusable_after_cleaning_even_while_confirmation_is_pending() {
    let mut s = scene();
    s["station"]["batch_spec"] = json!({"max_cycles_before_cip":1});
    let mut pre = s["task_graph"]["nodes"][2].clone();
    pre["id"] = json!(4);
    pre["spec"]["facility"]["family_id"] = json!(1);
    pre["spec"]["time"]["release_tick"] = json!(0);
    s["task_graph"]["nodes"].as_array_mut().unwrap().push(pre);
    s["task_graph"]["nodes"][0]["spec"]["time"] = json!({"work_ticks":3,"release_tick":1});
    s["task_graph"]["nodes"][2]["spec"]["facility"]["family_id"] = json!(2);
    let mut w = world(s);
    advance(&mut w, 1);
    assert!(matches!(
        w.view().station.machine_state,
        MachineState::DirtyNeedsCip { .. }
    ));
    advance(&mut w, 4);
    assert_eq!(units(&w), 1);
    assert_eq!(w.view().station.machine_state, MachineState::CleanReady);
    advance(&mut w, 5);
    assert_eq!(node(&w, 3)["started_tick"], 5);
    assert_eq!(node(&w, 1)["status"]["state"], "holding_for_end_gate");
}

#[test]
fn room_sanitation_and_joint_labor_commit_at_their_own_finish_boundary() {
    let mut s = scene();
    s["room_zones"] = json!([{"id":1,"name":"Zone","seed_pos":{"x":1,"y":1},
        "kind":"cleanroom_grade_b","initial_cleanliness_permille":830,"min_cleanliness_permille":800,
        "shed_per_tick_permille":0}]);
    s["task_graph"]["nodes"][0]["spec"]["facility"]["role"] = json!("room_sanitize");
    for people in [1, 2] {
        let mut s = s.clone();
        s["task_graph"]["nodes"][0]["spec"]["personnel"]["worker_count"] = json!(people);
        let mut w = world(s);
        advance(&mut w, 3);
        assert_eq!(w.view().rooms[0].cleanliness_permille, 830);
        advance(&mut w, 4);
        assert_eq!(w.view().rooms[0].cleanliness_permille, 1000);
        assert_eq!(units(&w), 1);
        assert!(w.view().workers.iter().all(|w| w.active_job_id.is_none()));
        let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
        cancel(&mut w);
        advance(&mut w, 10);
        assert_eq!(units(&w), 1);
    }
}

#[test]
fn corrupt_effect_or_missing_administrative_receipt_is_rejected_at_load() {
    let mut w = world(scene());
    let mut early = serde_json::to_value(w.save_snapshot()).unwrap();
    early["world"]["workers"][0]["cur_job"]["finish"]["products"]["amounts"][0]["reagent_id"] =
        json!(999);
    assert!(matches!(
        World::load_snapshot_json(&early.to_string()),
        Err(SnapshotError::InvalidState(_))
    ));
    advance(&mut w, 4);
    let mut finished = serde_json::to_value(w.save_snapshot()).unwrap();
    finished["world"]["workflow_runtime"]["work_receipts"] = json!({});
    assert!(matches!(
        World::load_snapshot_json(&finished.to_string()),
        Err(SnapshotError::InvalidState(_))
    ));
}

fn scene() -> Value {
    serde_json::from_str(SCENE).unwrap()
}
fn world(s: Value) -> World {
    World::new(serde_json::from_value(s).unwrap()).unwrap()
}
fn advance(w: &mut World, t: u64) {
    w.advance_to(SimTick(t)).unwrap();
    w.validate_invariants().unwrap();
}
fn node(w: &World, id: u64) -> Value {
    let v = serde_json::to_value(w.view().task_graph).unwrap();
    v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == id)
        .unwrap()
        .clone()
}
fn units(w: &World) -> u32 {
    w.view().reagent_catalog[0].total_produced
}
fn cancel(w: &mut World) {
    assert!(matches!(
        w.apply_command(Command::CancelTask { task_id: TaskId(1) }),
        CommandOutcome::Cancelled { .. }
    ));
}

#[test]
fn confirmation_uses_no_station_or_labor_and_restore_cannot_produce_twice() {
    let mut w = world(scene());
    advance(&mut w, 3);
    assert_eq!(units(&w), 0);
    advance(&mut w, 4);
    assert_eq!(units(&w), 1);
    assert_eq!(node(&w, 1)["status"]["state"], "holding_for_end_gate");
    assert!(w.view().station.occupied_by.is_none());
    let at_four = w.save_snapshot_json().unwrap();
    let mut restored = World::load_snapshot_json(&at_four).unwrap();
    for t in 5..=9 {
        advance(&mut w, t);
        advance(&mut restored, t);
        assert_eq!(w.save_snapshot(), restored.save_snapshot());
        assert_eq!(units(&w), 1);
    }
    assert_eq!(node(&w, 3)["started_tick"], 5);
    assert_eq!(node(&w, 1)["completed_tick"], 8);
    assert_eq!(w.view().cost_summary.labor_cost_milli, 40);
    let physical = w
        .view()
        .completions
        .into_iter()
        .find(|r| r.task_id == Some(TaskId(1)))
        .unwrap();
    assert_eq!(physical.completed_tick, SimTick(4));
    let old = at_four.replace(SNAPSHOT_SCHEMA_V8, SNAPSHOT_SCHEMA_V7);
    assert!(
        World::load_snapshot_json(&old)
            .unwrap_err()
            .to_string()
            .contains("physical-core-v1.0.0")
    );
}

#[test]
fn explicit_watch_keeps_operator_and_station_charged_without_repeating_effects() {
    let mut s = scene();
    s["task_graph"]["nodes"][0]["spec"]["time"]["watch_until_confirmation"] = json!(true);
    let mut w = world(s);
    advance(&mut w, 4);
    assert!(w.view().workers[0].active_job_id.is_some());
    assert!(w.view().station.occupied_by.is_some());
    assert_eq!(units(&w), 1);
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    advance(&mut w, 7);
    assert!(node(&w, 3)["started_tick"].is_null());
    advance(&mut w, 9);
    assert_eq!(node(&w, 3)["started_tick"], 8);
    assert_eq!(units(&w), 1);
    assert_eq!(w.view().cost_summary.labor_cost_milli, 80);
}

#[test]
fn cancelling_before_or_after_physical_commit_has_different_material_results() {
    for (tick, expected) in [(3, 0), (4, 1), (6, 1)] {
        let mut w = world(scene());
        advance(&mut w, tick);
        cancel(&mut w);
        advance(&mut w, 10);
        assert_eq!(units(&w), expected);
        assert_eq!(node(&w, 1)["status"]["state"], "cancelled");
    }
}

#[test]
fn finishing_after_an_expired_confirmation_window_still_changes_the_world() {
    let mut s = scene();
    s["task_graph"]["nodes"][1]["spec"]["time"]["auto_ticks"] = json!(6);
    let edge = &mut s["task_graph"]["edges"][0];
    edge["kind"] = json!("start_to_end");
    edge["max_lag"] = json!(1);
    let mut w = world(s);
    advance(&mut w, 4);
    assert_eq!(units(&w), 1);
    assert_eq!(node(&w, 1)["status"]["state"], "expired");
    assert!(w.view().station.occupied_by.is_none());
}

#[test]
fn unattended_and_equipment_yields_survive_administrative_wait() {
    for bound in [false, true] {
        let mut s = scene();
        let n = &mut s["task_graph"]["nodes"][0];
        n.as_object_mut().unwrap().remove("assigned_worker");
        n["spec"]["personnel"] = json!({"worker_count":0,"attention_permille":0});
        n["spec"]["time"] = json!({"work_ticks":0,"auto_ticks":4});
        if !bound {
            n["spec"]["facility"] = json!({});
        }
        let mut w = world(s);
        advance(&mut w, 3);
        assert_eq!(units(&w), 0);
        advance(&mut w, 4);
        assert_eq!(units(&w), 1);
        assert_eq!(node(&w, 1)["status"]["state"], "holding_for_end_gate");
        let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
        advance(&mut w, 6);
        cancel(&mut w);
        advance(&mut w, 10);
        assert_eq!(units(&w), 1);
    }
}
