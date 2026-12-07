use sim_core::needs::NeedLevels;
use sim_core::{
    Command, DayCycleConfig, Scenario, SimTime, StationId, TimeAssignment, WorkSelectionMode,
    WorkerId, World,
};

fn scenario() -> Scenario {
    let mut scenario: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/single_order.json")).unwrap();
    scenario.day_cycle = Some(DayCycleConfig {
        ms_per_game_hour: 60_000,
        start_hour: 8,
        apply_room_speed_effects: false,
    });
    scenario.needs_tuning.initial = NeedLevels {
        food: 1000,
        rest: 1000,
        joy: 1000,
        bladder: 1000,
    };
    scenario
}

fn worker() -> WorkerId {
    WorkerId::new("w-1").unwrap()
}

#[test]
fn actual_job_boundaries_and_fault_pause_use_the_rate_of_the_elapsed_interval() {
    let mut world = World::new(scenario()).unwrap();
    // This fixture reaches prep after 4 seconds of walking, then performs a
    // 5-second manual operation. A fault after 3 manual seconds pauses it.
    world.advance_to(SimTime(7000)).unwrap();
    let hash = world.state_hash();
    let view = world.view();
    let needs = view.workers[0].needs.as_ref().unwrap();
    let expected_before_fault = 1000 * 60_000 - 4000 * 85 - 3000 * 100;
    assert_eq!(needs.food, (expected_before_fault / 60_000) as u16);
    assert_eq!(world.state_hash(), hash, "view must be read-only");

    let outcome = world
        .apply_command_now(Command::InjectFault {
            station_id: StationId::new("prep-1").unwrap(),
            auto_repair_after_ms: None,
            reason: None,
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
    let snapshot = world.snapshot().unwrap();
    assert_eq!(
        snapshot.state.workers[&worker()]
            .colony
            .as_ref()
            .unwrap()
            .food_pm_ms,
        expected_before_fault
    );

    world.advance_to(SimTime(8000)).unwrap();
    let outcome = world
        .apply_command_now(Command::RepairStation {
            station_id: StationId::new("prep-1").unwrap(),
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
    let snapshot = world.snapshot().unwrap();
    let after_pause = snapshot.state.workers[&worker()].colony.as_ref().unwrap();
    assert_eq!(after_pause.food_pm_ms, expected_before_fault - 1000 * 85);

    world.advance_to(SimTime(10_000)).unwrap();
    let snapshot = world.snapshot().unwrap();
    let after_completion = snapshot.state.workers[&worker()].colony.as_ref().unwrap();
    assert_eq!(
        after_completion.food_pm_ms,
        expected_before_fault - 1000 * 85 - 2000 * 100
    );
    world.validate_invariants().unwrap();
}

#[test]
fn changing_current_schedule_does_not_reclassify_already_elapsed_work_as_overtime() {
    let mut scenario = scenario();
    scenario.work_selection_mode = WorkSelectionMode::Managed;
    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTime(10_000)).unwrap();
    let outcome = world
        .apply_command_now(Command::SetWorkerSchedule {
            worker_id: worker(),
            hours: vec![8],
            assignment: TimeAssignment::Sleep,
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
    assert_eq!(
        world.view().workers[0].needs.as_ref().unwrap().overtime_ms,
        0
    );
    // This minimal lab has no timeclock: the worker is still on site, so only
    // time after the schedule command counts as scheduled-off-duty presence.
    world.advance_to(SimTime(20_000)).unwrap();
    assert_eq!(
        world.view().workers[0].needs.as_ref().unwrap().overtime_ms,
        10_000
    );
}

#[test]
fn spawned_worker_begins_with_explicit_needs_at_its_own_creation_time() {
    let mut scenario = scenario();
    scenario.work_selection_mode = WorkSelectionMode::Managed;
    let mut new_worker = scenario.workers[0].clone();
    new_worker.id = WorkerId::new("new-worker").unwrap();
    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTime(50_000)).unwrap();
    let outcome = world
        .apply_command_now(Command::SpawnWorker {
            worker: new_worker.clone(),
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
    let snapshot = world.snapshot().unwrap();
    let colony = snapshot.state.workers[&new_worker.id]
        .colony
        .as_ref()
        .unwrap();
    assert_eq!(colony.needs_last_updated_ms, SimTime(50_000));
    assert_eq!(colony.food_pm_ms, 1000 * 60_000);
    assert_eq!(colony.rest_pm_ms, 1000 * 60_000);
    assert_eq!(colony.joy_pm_ms, 1000 * 60_000);
    assert_eq!(colony.bladder_pm_ms, 1000 * 60_000);
}

#[test]
fn restore_rejects_invalid_needs_even_when_the_snapshot_hash_is_recomputed() {
    let world = World::new(scenario()).unwrap();
    for defect in [
        "future_time",
        "above_ceiling",
        "short_schedule",
        "missing_state",
    ] {
        let mut snapshot = world.snapshot().unwrap();
        let worker = snapshot.state.workers.get_mut(&worker()).unwrap();
        match defect {
            "future_time" => {
                worker.colony.as_mut().unwrap().needs_last_updated_ms = SimTime(1);
            }
            "above_ceiling" => {
                worker.colony.as_mut().unwrap().food_pm_ms = 1000 * 60_000 + 1;
            }
            "short_schedule" => {
                worker.colony.as_mut().unwrap().schedule.pop();
            }
            "missing_state" => worker.colony = None,
            _ => unreachable!(),
        }
        snapshot.expected_state_hash = sim_core::StateHash::from_canonical_bytes(
            &serde_json::to_vec(&snapshot.state).unwrap(),
        );
        assert!(World::restore(snapshot).is_err(), "accepted {defect}");
    }
}

#[test]
fn real_personal_operation_uses_configured_duration_and_earns_recovery_before_completion() {
    let mut scenario: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/pd_campus_autonomous.json")).unwrap();
    scenario.initial_orders.clear();
    scenario.workers.truncate(1);
    scenario.workers[0].initial_schedule = Some(vec![TimeAssignment::Work; 24]);
    let worker_id = scenario.workers[0].id.clone();
    scenario.work_selection_mode = WorkSelectionMode::Managed;
    scenario.worker_work_modes.clear();
    scenario.day_cycle.as_mut().unwrap().start_hour = 8;
    scenario.day_cycle.as_mut().unwrap().ms_per_game_hour = 60_000;
    scenario.needs_tuning.initial = NeedLevels {
        food: 0,
        rest: 1000,
        joy: 1000,
        bladder: 1000,
    };
    scenario.activity_tuning.eat_meal.duration_ms = 4000;
    let mut world = World::new(scenario).unwrap();
    let operation = (0..1000)
        .find_map(|_| {
            let snapshot = world.snapshot().unwrap();
            if let Some(operation) = snapshot.state.operations.values().find(|operation| {
                operation.personal_activity == Some(sim_core::needs::PersonalActivityKind::EatMeal)
            }) {
                return Some(operation.clone());
            }
            world.advance_next_event().unwrap();
            None
        })
        .expect("hungry worker should reach a cafeteria");
    assert_eq!(operation.total_duration_ms, 4000);
    let halfway = operation
        .segment_started_at_ms
        .checked_add_ms(2000)
        .unwrap();
    world.advance_to(halfway).unwrap();
    let hash = world.state_hash();
    let view = world.view();
    let needs = view
        .workers
        .iter()
        .find(|worker| worker.id == worker_id)
        .unwrap()
        .needs
        .as_ref()
        .unwrap();
    let expected_food = 800 * 60_000 / 2 - 2000 * 85;
    assert_eq!(needs.food, (expected_food / 60_000) as u16);
    assert_eq!(needs.personal_break_ms, 2000);
    assert_eq!(hash, world.state_hash());

    let mut restored = World::restore(world.snapshot().unwrap()).unwrap();
    let end = operation
        .segment_started_at_ms
        .checked_add_ms(4000)
        .unwrap();
    restored.advance_to(end).unwrap();
    let mut uninterrupted = world.fork();
    uninterrupted.advance_to(end).unwrap();
    assert_eq!(restored.state_hash(), uninterrupted.state_hash());

    let outcome = world
        .apply_command_now(Command::InterruptWorkerJob {
            worker_id: worker_id.clone(),
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
    let snapshot = world.snapshot().unwrap();
    let colony = snapshot.state.workers[&worker_id].colony.as_ref().unwrap();
    assert_eq!(colony.food_pm_ms, expected_food);
    assert_eq!(colony.personal_break_ms, 2000);
    world.validate_invariants().unwrap();
}
