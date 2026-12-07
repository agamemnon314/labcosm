use super::*;

fn scenario() -> Scenario {
    serde_json::from_str(include_str!("../../../../../scenarios/single_order.json")).unwrap()
}

fn worker_id(id: &str) -> WorkerId {
    WorkerId::new(id).unwrap()
}
fn station_id(id: &str) -> StationId {
    StationId::new(id).unwrap()
}

fn assign(world: &mut World, task_id: TaskId) {
    let outcome = world
        .apply_command_now(Command::AssignTask {
            worker_id: worker_id("w-1"),
            task_id,
            target_station_id: None,
        })
        .unwrap();
    assert!(outcome.accepted, "{}", outcome.message_zh);
}

fn facilities() -> World {
    let mut scenario = scenario();
    scenario.initial_orders.clear();
    scenario.work_selection_mode = WorkSelectionMode::Managed;
    for worker in &mut scenario.workers {
        worker.initially_active = false;
    }
    let mut second = scenario.workers[0].clone();
    second.id = worker_id("w-2");
    second.start_pos = GridPos::new(3, 1);
    scenario.workers.push(second);
    let mut facility = scenario.stations[1].clone();
    facility.id = station_id("a-cafeteria");
    facility.kind = StationKind::Cafeteria;
    facility.footprint = vec![GridPos::new(6, 1)];
    facility.entry_pos = GridPos::new(5, 1);
    facility.clean_ms = 0;
    facility.facility_capacity = Some(1);
    scenario.stations.push(facility);
    World::new(scenario).unwrap()
}

#[test]
fn job_finalization_releases_every_live_claim_including_issued_materials() {
    let mut world = World::new(scenario()).unwrap();
    world.advance_to(SimTime(100_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
    assert!(world.assignments.is_empty());
    assert!(world.operations.is_empty());
    assert!(world.reservations.records.is_empty());
    assert_eq!(world.stations[&station_id("prep-1")].cleaning_cycle, 1);
    assert_eq!(world.materials.values().next().unwrap().consumed, 1);
    world.validate_invariants().unwrap();
}

#[test]
fn driver_cursor_and_wait_survive_every_physical_phase_restore() {
    let source = scenario();
    let mut reference = World::new(source.clone()).unwrap();
    reference.advance_to(SimTime(100_000)).unwrap();
    for time in [
        0, 1_000, 4_500, 9_000, 12_000, 19_000, 24_000, 29_000, 33_000,
    ] {
        let mut world = World::new(source.clone()).unwrap();
        world.advance_to(SimTime(time)).unwrap();
        let snapshot = world.snapshot().unwrap();
        for assignment in snapshot.state.assignments.values() {
            assert!(assignment.driver.toils.len() > 1);
            assert!(assignment.driver.cursor < assignment.driver.toils.len());
        }
        let mut restored = World::restore(snapshot).unwrap();
        restored.advance_to(SimTime(100_000)).unwrap();
        assert_eq!(
            restored.state_hash(),
            reference.state_hash(),
            "restore time {time}"
        );
    }
}

#[test]
fn interruption_releases_unstarted_claim_but_defers_after_physical_pickup() {
    let mut source = scenario();
    source.work_selection_mode = WorkSelectionMode::Managed;
    source.workers[0].start_pos = GridPos::new(3, 1);
    let mut world = World::new(source).unwrap();
    assign(
        &mut world,
        TaskId::AdvanceOrder {
            order_id: OrderId(1),
            stage_index: 0,
        },
    );
    assert!(!world.reservations.records.is_empty());
    assert_eq!(
        world
            .try_interrupt_job(
                &worker_id("w-1"),
                JobCondition::InterruptForced,
                SimTime::ZERO
            )
            .unwrap(),
        InterruptOutcome::Interrupted
    );
    assert!(world.reservations.records.is_empty());
    assert!(world.assignments.is_empty());
    assert_eq!(
        world.materials.values().next().unwrap().issued_unconsumed,
        0
    );
    world.validate_invariants().unwrap();

    assign(
        &mut world,
        TaskId::AdvanceOrder {
            order_id: OrderId(1),
            stage_index: 0,
        },
    );
    world.advance_to(SimTime(1_000)).unwrap();
    assert!(world.workers[&worker_id("w-1")].carried_sample.is_some());
    assert_eq!(
        world
            .try_interrupt_job(
                &worker_id("w-1"),
                JobCondition::InterruptForced,
                SimTime(1_000)
            )
            .unwrap(),
        InterruptOutcome::Deferred
    );
    world.advance_to(SimTime(30_000)).unwrap();
    assert!(world.workers[&worker_id("w-1")].carried_sample.is_none());
    assert!(matches!(
        world.stations[&station_id("prep-1")].slot,
        ProcessSlot::OutputReady { .. }
    ));
    world.validate_invariants().unwrap();
}

#[test]
fn cleaning_generation_survives_cancellation_and_tool_return_finishes_atomically() {
    let mut source = scenario();
    source.work_selection_mode = WorkSelectionMode::Managed;
    source.initial_orders.clear();
    let mut world = World::new(source).unwrap();
    let station = world.stations.get_mut(&station_id("prep-1")).unwrap();
    station.cleanliness = StationCleanliness::Dirty {
        since_ms: SimTime::ZERO,
    };
    station.cleaning_cycle = 1;
    let task = TaskId::CleanStation {
        station_id: station_id("prep-1"),
        cycle: 1,
    };
    assign(&mut world, task.clone());
    assert_eq!(
        world
            .try_interrupt_job(
                &worker_id("w-1"),
                JobCondition::InterruptForced,
                SimTime::ZERO
            )
            .unwrap(),
        InterruptOutcome::Interrupted
    );
    assert_eq!(world.stations[&station_id("prep-1")].cleaning_cycle, 1);
    assert_eq!(world.discover_tasks()[0].id, task);
    assert!(world.reservations.records.is_empty());
    assign(&mut world, task);
    while world.workers[&worker_id("w-1")].carried_tool.is_none() {
        world
            .advance_next_event()
            .unwrap()
            .expect("tool checkout must have a future event");
    }
    assert_eq!(
        world
            .try_interrupt_job(
                &worker_id("w-1"),
                JobCondition::InterruptForced,
                world.now()
            )
            .unwrap(),
        InterruptOutcome::Deferred
    );
    world.advance_to(SimTime(30_000)).unwrap();
    assert_eq!(
        world.stations[&station_id("prep-1")].cleanliness,
        StationCleanliness::Clean
    );
    assert!(world.reservations.records.is_empty());
    assert!(matches!(
        world.tools.values().next().unwrap().state,
        SharedToolState::Docked { .. }
    ));
    world.validate_invariants().unwrap();
}

#[test]
fn facility_capacity_is_claimed_while_en_route_and_released_on_interrupt() {
    let mut world = facilities();
    let now = world.now();
    assert!(
        world
            .try_start_personal_option(
                &worker_id("w-1"),
                PersonalActivityKind::EatMeal,
                now,
                "test"
            )
            .unwrap()
    );
    let facility = &world.stations[&station_id("a-cafeteria")];
    assert!(facility.facility_occupants.is_empty());
    assert_eq!(world.reservations.facility_tokens[&facility.id].len(), 1);
    assert!(world.can_start_personal_option(&worker_id("w-1"), PersonalActivityKind::EatMeal));
    assert!(!world.can_start_personal_option(&worker_id("w-2"), PersonalActivityKind::EatMeal));
    let hash = world.state_hash();
    assert!(
        !world
            .try_start_personal_option(
                &worker_id("w-2"),
                PersonalActivityKind::EatMeal,
                now,
                "test"
            )
            .unwrap()
    );
    assert_eq!(
        world.state_hash(),
        hash,
        "failed claim must not consume IDs or mutate state"
    );
    while world.stations[&station_id("a-cafeteria")]
        .facility_occupants
        .is_empty()
    {
        world.advance_next_event().unwrap().unwrap();
    }
    assert_eq!(
        world.stations[&station_id("a-cafeteria")]
            .facility_occupants
            .len(),
        1
    );
    assert_eq!(
        world
            .try_interrupt_job(
                &worker_id("w-1"),
                JobCondition::InterruptForced,
                world.now()
            )
            .unwrap(),
        InterruptOutcome::Interrupted
    );
    assert!(
        world.stations[&station_id("a-cafeteria")]
            .facility_occupants
            .is_empty()
    );
    assert!(world.reservations.records.is_empty());
    assert!(
        world
            .try_start_personal_option(
                &worker_id("w-2"),
                PersonalActivityKind::EatMeal,
                world.now(),
                "test"
            )
            .unwrap()
    );
    world.validate_invariants().unwrap();
}

#[test]
fn personal_target_selection_tries_reachable_alternatives_and_nearest_distance() {
    let mut world = facilities();
    let mut near = world.stations[&station_id("a-cafeteria")].clone();
    near.id = station_id("z-cafeteria");
    near.footprint = vec![GridPos::new(3, 4)];
    near.entry_pos = GridPos::new(3, 3);
    world.stations.insert(near.id.clone(), near);
    let mut map = world.active_map().clone();
    map.tiles[2 * map.width as usize + 4] = TileKind::Wall;
    let footprints: Vec<_> = world
        .stations
        .values()
        .flat_map(|s| s.footprint.iter().copied())
        .collect();
    world.grid = GridMap::build(&map, &footprints).unwrap();
    world.map_override = Some(map);
    assert!(
        world
            .try_start_personal_option(
                &worker_id("w-1"),
                PersonalActivityKind::EatMeal,
                world.now(),
                "test"
            )
            .unwrap()
    );
    assert_eq!(
        world.assignments.values().next().unwrap().kind,
        WorkRequestKind::Personal {
            activity: PersonalActivityKind::EatMeal,
            target_station_id: Some(station_id("z-cafeteria")),
        }
    );
    world.validate_invariants().unwrap();
}

#[test]
fn restore_rejects_invalid_driver_cursor_and_orphan_live_reservations() {
    let world = World::new(scenario()).unwrap();
    let mut snapshot = world.snapshot().unwrap();
    snapshot
        .state
        .assignments
        .values_mut()
        .next()
        .unwrap()
        .driver
        .cursor = usize::MAX;
    snapshot.expected_state_hash =
        StateHash::from_canonical_bytes(&serde_json::to_vec(&snapshot.state).unwrap());
    assert!(World::restore(snapshot).is_err());
    let mut snapshot = world.snapshot().unwrap();
    let token = snapshot.state.id_counters.alloc_reservation();
    snapshot.state.reservations.records.insert(
        token,
        crate::resources::ReservationRecord {
            token,
            owner: ReservationOwner::Assignment {
                id: AssignmentId(9999),
            },
            target: ReservationTarget::MaterialShelf {
                material_id: MaterialId::new("prep_kit").unwrap(),
                qty: 1,
            },
            created_at_ms: SimTime::ZERO,
        },
    );
    snapshot.expected_state_hash =
        StateHash::from_canonical_bytes(&serde_json::to_vec(&snapshot.state).unwrap());
    assert!(World::restore(snapshot).is_err());
}

#[test]
fn unreachable_uncommitted_toil_ends_incompletable_and_releases_claims() {
    let mut source = scenario();
    source.work_selection_mode = WorkSelectionMode::Managed;
    source.workers[0].start_pos = GridPos::new(3, 1);
    let mut world = World::new(source).unwrap();
    assign(
        &mut world,
        TaskId::AdvanceOrder {
            order_id: OrderId(1),
            stage_index: 0,
        },
    );
    let id = world.workers[&worker_id("w-1")].assignment_id.unwrap();
    // Inject a destination failure at a replan boundary before physical pickup.
    // Normal map commands reject this change; the driver must still fail safely.
    world.workers.get_mut(&worker_id("w-1")).unwrap().motion = None;
    let mut map = world.active_map().clone();
    map.tiles[map.width as usize + 2] = TileKind::Wall;
    let footprints: Vec<_> = world
        .stations
        .values()
        .flat_map(|s| s.footprint.iter().copied())
        .collect();
    world.grid = GridMap::build(&map, &footprints).unwrap();
    world.advance_assignment_sync(id, world.now()).unwrap();
    assert!(world.assignments.is_empty());
    assert!(world.reservations.records.is_empty());
    assert!(
        world
            .audit_log
            .iter()
            .any(|event| event.kind == AuditEventKind::JobEnded
                && event.detail_zh.contains("Incompletable"))
    );
    assert_eq!(
        world.materials.values().next().unwrap().issued_unconsumed,
        0
    );
}

#[test]
fn room_speed_uses_exact_integer_ceiling_and_rejects_unsafe_durations() {
    use super::stage::scaled_manual_ms;
    assert_eq!(scaled_manual_ms(100, 1000).unwrap(), 100);
    assert_eq!(scaled_manual_ms(100, 100).unwrap(), 1000);
    assert_eq!(scaled_manual_ms(100, 3000).unwrap(), 34);
    assert_eq!(scaled_manual_ms(1, 10_000).unwrap(), 1);
    assert!(scaled_manual_ms(crate::time::MAX_SAFE_SIM_TIME_MS, 1).is_err());
}

#[test]
fn neutral_room_effects_preserve_subsecond_manual_work() {
    for (apply, speed, expected) in [
        (false, 1000, 100),
        (true, 1000, 100),
        (true, 100, 1000),
        (true, 3000, 34),
    ] {
        let mut source = scenario();
        source.day_cycle = Some(crate::scenario::DayCycleConfig {
            ms_per_game_hour: 60_000,
            start_hour: 8,
            apply_room_speed_effects: apply,
        });
        source.workers[0].initial_schedule = Some(vec![TimeAssignment::Work; 24]);
        source.recipes[0].stages[0].manual_ms = 100;
        source.room_tuning.dedicated_speed_permille = speed;
        source.room_tuning.contaminated_speed_permille = speed;
        let mut world = World::new(source).unwrap();
        world.advance_to(SimTime(4_000)).unwrap();
        let operation = world
            .operations
            .values()
            .find(|op| op.kind == OperationKind::ManualStage)
            .expect("manual operation begins after four movement steps");
        assert_eq!(
            operation.total_duration_ms, expected,
            "apply={apply}, speed={speed}"
        );
        assert_eq!(operation.remaining_ms, expected);
        world.validate_invariants().unwrap();
    }
}
