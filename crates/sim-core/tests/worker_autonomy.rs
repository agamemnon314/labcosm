use sim_core::{
    AuthorityLevel, Command, MaterialId, OrderId, OrderPriority, RecipeId, Scenario, SimTime,
    StateHash, StationId, TaskId, TaskStatus, TimeAssignment, WorkCategory, WorkSelectionMode,
    WorkerId, World,
    dispatch::RETURN_TO_WORK_WINDOW_MS,
    jobs::{AssignmentStep, WorkRequestKind},
    spatial::{GridPos, TileKind},
    think_tree::{AttendanceState, PersonalActivityKind},
};

fn scenario(name: &str, mode: WorkSelectionMode) -> Scenario {
    let path = format!("{}/../../scenarios/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let mut result: Scenario =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    result.work_selection_mode = mode;
    result
}

fn worker(id: &str) -> WorkerId {
    WorkerId::new(id).unwrap()
}

fn station(id: &str) -> StationId {
    StationId::new(id).unwrap()
}

fn stage(order: u64, stage_index: usize) -> TaskId {
    TaskId::AdvanceOrder {
        order_id: OrderId(order),
        stage_index,
    }
}

fn assign(world: &mut World, worker_id: &str, task_id: TaskId, target: Option<&str>) {
    let outcome = world
        .apply_command_checked(
            Command::AssignTask {
                worker_id: worker(worker_id),
                task_id,
                target_station_id: target.map(station),
            },
            AuthorityLevel::AgentPolicy,
        )
        .unwrap();
    assert!(
        outcome.accepted,
        "{}: {}",
        outcome.reason_code, outcome.message_zh
    );
}

fn accept(world: &mut World, command: Command) {
    let outcome = world.apply_command_now(command).unwrap();
    assert!(
        outcome.accepted,
        "{}: {}",
        outcome.reason_code, outcome.message_zh
    );
}

/// Target precise admission states without relying on a long incidental gameplay trajectory.
fn edit_snapshot(world: &World, edit: impl FnOnce(&mut sim_core::Snapshot)) -> World {
    let mut snapshot = world.snapshot().unwrap();
    edit(&mut snapshot);
    snapshot.expected_state_hash =
        StateHash::from_canonical_bytes(&serde_json::to_vec(&snapshot.state).unwrap());
    World::restore(snapshot).unwrap()
}

fn two_workers(mode: WorkSelectionMode) -> Scenario {
    let mut s = scenario("single_order", mode);
    let mut second = s.workers[0].clone();
    second.id = worker("w-2");
    second.start_pos = GridPos::new(3, 1);
    s.workers.push(second);
    s
}

#[test]
fn managed_mode_leaves_a_real_decision_window_and_autonomy_can_finish() {
    let mut world = World::new(scenario("single_order", WorkSelectionMode::Managed)).unwrap();
    world.advance_to(SimTime(10_000)).unwrap();
    let before = world.snapshot().unwrap();
    assert!(before.state.assignments.is_empty());
    assert!(before.state.reservations.records.is_empty());
    assert_eq!(world.discover_tasks()[0].id, stage(1, 0));

    accept(
        &mut world,
        Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Autonomous,
        },
    );
    assert!(world.view().workers[0].assignment_id.is_some());
    world.advance_to(SimTime(100_000)).unwrap();
    assert!(world.view().summary.all_orders_completed);
    assert!(world.view().summary.lab_settled_and_clean);
    assert!(world.discover_tasks().is_empty());
}

#[test]
fn autonomous_selection_is_per_worker_instead_of_the_global_greedy_minimum() {
    let mut s = two_workers(WorkSelectionMode::Greedy);
    s.workers[0].id = worker("a-far");
    s.workers[0].start_pos = GridPos::new(5, 1);
    s.workers[1].id = worker("z-near");
    s.workers[1].start_pos = GridPos::new(2, 1);
    let greedy = World::new(s.clone()).unwrap();
    s.work_selection_mode = WorkSelectionMode::Autonomous;
    let autonomous = World::new(s).unwrap();

    let owner = |world: &World| {
        world
            .snapshot()
            .unwrap()
            .state
            .assignments
            .values()
            .next()
            .unwrap()
            .worker_id
            .clone()
    };
    assert_eq!(owner(&greedy), worker("z-near"));
    assert_eq!(owner(&autonomous), worker("a-far"));
    greedy.validate_invariants().unwrap();
    autonomous.validate_invariants().unwrap();
}

#[test]
fn per_worker_policy_can_mix_managed_and_autonomous_work() {
    let mut s = two_workers(WorkSelectionMode::Managed);
    s.worker_work_modes
        .insert(worker("w-2"), WorkSelectionMode::Autonomous);
    let mut world = World::new(s).unwrap();
    let committed = world.snapshot().unwrap().state.assignments;
    assert_eq!(committed.len(), 1);
    assert_eq!(committed.values().next().unwrap().worker_id, worker("w-2"));

    accept(
        &mut world,
        Command::SetWorkerWorkMode {
            worker_id: worker("w-2"),
            mode: None,
        },
    );
    assert_eq!(world.snapshot().unwrap().state.assignments, committed);
    world.advance_to(SimTime(30_000)).unwrap();
    assert!(
        world
            .view()
            .workers
            .iter()
            .all(|w| w.assignment_id.is_none())
    );
    assert!(!world.view().summary.all_orders_completed);
    assert_eq!(world.discover_tasks()[0].id, stage(1, 1));
}

#[test]
fn blocked_task_identity_and_observation_are_independent_of_resource_availability() {
    let mut s = scenario("single_order", WorkSelectionMode::Managed);
    s.materials[0].initial_stock = 0;
    let mut world = World::new(s).unwrap();
    let initial = world.discover_tasks();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].id, stage(1, 0));
    assert_eq!(initial[0].status, TaskStatus::Blocked);
    assert!(!initial[0].blocking_reasons.is_empty());

    let hash = world.state_hash();
    for _ in 0..100 {
        assert_eq!(world.discover_tasks(), initial);
        let _ = world.view();
    }
    assert_eq!(world.state_hash(), hash);

    accept(
        &mut world,
        Command::RestockMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 1,
        },
    );
    let ready = world.discover_tasks();
    assert_eq!(ready[0].id, initial[0].id);
    assert_eq!(ready[0].status, TaskStatus::Available);
    assert!(
        world
            .snapshot()
            .unwrap()
            .state
            .reservations
            .records
            .is_empty()
    );
}

#[test]
fn pending_directive_waits_without_reserving_and_survives_restore_and_replay() {
    let mut s = scenario("single_order", WorkSelectionMode::Managed);
    s.materials[0].initial_stock = 0;
    let mut world = World::new(s.clone()).unwrap();
    assign(&mut world, "w-1", stage(1, 0), Some("prep-1"));
    assert!(
        world
            .snapshot()
            .unwrap()
            .state
            .reservations
            .records
            .is_empty()
    );
    assert_eq!(world.view().work_directives.len(), 1);
    assert_eq!(world.discover_tasks()[0].directed_to, Some(worker("w-1")));

    world.advance_to(SimTime(2_000)).unwrap();
    let mut restored = World::restore(world.snapshot().unwrap()).unwrap();
    assert_eq!(restored.state_hash(), world.state_hash());
    let delivery = Command::RestockMaterial {
        material_id: MaterialId::new("prep_kit").unwrap(),
        quantity: 1,
    };
    accept(&mut world, delivery.clone());
    accept(&mut restored, delivery);
    assert!(world.view().work_directives.is_empty());
    assert!(world.view().workers[0].assignment_id.is_some());
    world.advance_to(SimTime(40_000)).unwrap();
    restored.advance_to(SimTime(40_000)).unwrap();
    assert_eq!(restored.state_hash(), world.state_hash());

    let log = world.command_log();
    let (replayed, _) = World::replay_from_scenario(s, &log, SimTime(40_000)).unwrap();
    assert_eq!(replayed.state_hash(), world.state_hash());
}

#[test]
fn invalid_directives_cannot_allocate_or_reserve_resources() {
    let base = scenario("single_order", WorkSelectionMode::Managed);
    let cases = [
        (base.clone(), "missing", stage(1, 0), Some("prep-1")),
        (base.clone(), "w-1", stage(1, 99), Some("prep-1")),
        (base.clone(), "w-1", stage(1, 0), Some("archive-1")),
        (base.clone(), "w-1", stage(1, 0), Some("missing")),
        (
            {
                let mut s = base;
                s.workers[0].preferences.insert(WorkCategory::Prep, 0);
                s
            },
            "w-1",
            stage(1, 0),
            Some("prep-1"),
        ),
    ];
    for (s, worker_id, task_id, target) in cases {
        let mut world = World::new(s).unwrap();
        let before = world.snapshot().unwrap().state;
        let outcome = world
            .apply_command_checked(
                Command::AssignTask {
                    worker_id: worker(worker_id),
                    task_id,
                    target_station_id: target.map(station),
                },
                AuthorityLevel::AgentPolicy,
            )
            .unwrap();
        assert!(!outcome.accepted, "invalid directive accepted: {outcome:?}");
        let after = world.snapshot().unwrap().state;
        assert_eq!(after.id_counters, before.id_counters);
        assert_eq!(after.reservations, before.reservations);
        assert_eq!(after.materials, before.materials);
        assert_eq!(after.assignments, before.assignments);
        assert!(world.view().work_directives.is_empty());
    }
}

#[test]
fn duplicate_task_claims_do_not_duplicate_samples_materials_or_capacity() {
    let mut world = World::new(two_workers(WorkSelectionMode::Managed)).unwrap();
    assign(&mut world, "w-1", stage(1, 0), None);
    let before = world.snapshot().unwrap().state;
    let second = world
        .apply_command_now(Command::AssignTask {
            worker_id: worker("w-2"),
            task_id: stage(1, 0),
            target_station_id: None,
        })
        .unwrap();
    assert!(!second.accepted);
    let after = world.snapshot().unwrap().state;
    assert_eq!(after.id_counters, before.id_counters);
    assert_eq!(after.reservations, before.reservations);
    assert_eq!(after.assignments.len(), 1);
    assert_eq!(after.materials, before.materials);
    assert!(after.workers[&worker("w-2")].assignment_id.is_none());
    world.validate_invariants().unwrap();
}

#[test]
fn pending_directive_can_be_cleared_without_committing_work() {
    let mut s = scenario("single_order", WorkSelectionMode::Managed);
    s.materials[0].initial_stock = 0;
    let mut world = World::new(s).unwrap();
    assign(&mut world, "w-1", stage(1, 0), None);
    accept(
        &mut world,
        Command::ClearWorkerDirective {
            worker_id: worker("w-1"),
        },
    );
    accept(
        &mut world,
        Command::RestockMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 1,
        },
    );
    assert!(world.view().work_directives.is_empty());
    assert!(world.view().workers[0].assignment_id.is_none());
    assert!(
        world
            .snapshot()
            .unwrap()
            .state
            .reservations
            .records
            .is_empty()
    );
}

#[test]
fn switching_policy_preserves_carried_samples_and_unattended_operation() {
    let mut world = World::new(scenario("single_order", WorkSelectionMode::Autonomous)).unwrap();
    let carrying = world.view().workers[0].carried_sample;
    assert!(carrying.is_some());
    accept(
        &mut world,
        Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Managed,
        },
    );
    assert_eq!(world.view().workers[0].carried_sample, carrying);
    world.advance_to(SimTime(9_000)).unwrap();
    let v = world.view();
    assert!(v.workers[0].assignment_id.is_none());
    assert_eq!(
        v.stations
            .iter()
            .find(|s| s.id == station("prep-1"))
            .unwrap()
            .slot_kind,
        "auto_running"
    );
    let running = world.discover_tasks();
    assert_eq!(running[0].status, TaskStatus::Running);
    assert_eq!(running[0].claimed_by, None);

    world.advance_to(SimTime(19_000)).unwrap();
    assert_eq!(world.discover_tasks()[0].id, stage(1, 1));
    assert!(world.view().workers[0].assignment_id.is_none());
    assign(&mut world, "w-1", stage(1, 1), Some("archive-1"));
    world.advance_to(SimTime(26_000)).unwrap();
    assert!(world.view().summary.all_orders_completed);
    assert!(world.view().workers[0].assignment_id.is_none());
    world.validate_invariants().unwrap();
}

#[test]
fn cleaning_task_identity_covers_tool_return_and_changes_for_the_next_cycle() {
    let mut world = World::new(scenario("single_order", WorkSelectionMode::Autonomous)).unwrap();
    world.advance_to(SimTime(19_000)).unwrap();
    accept(
        &mut world,
        Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Managed,
        },
    );
    let first_id = world
        .discover_tasks()
        .into_iter()
        .find(|task| matches!(task.id, TaskId::CleanStation { .. }))
        .unwrap()
        .id;
    world.advance_to(SimTime(26_000)).unwrap();
    assign(&mut world, "w-1", first_id.clone(), None);
    world.advance_to(SimTime(37_000)).unwrap();
    assert_eq!(world.discover_tasks()[0].id, first_id);
    assert_eq!(world.view().tools[0].state_kind, "checked_out");
    assert!(
        world
            .snapshot()
            .unwrap()
            .state
            .reservations
            .station_tokens
            .contains_key(&station("prep-1"))
    );
    world.advance_to(SimTime(38_000)).unwrap();
    assert!(world.discover_tasks().is_empty());
    let finished = world.snapshot().unwrap().state;
    assert!(finished.assignments.is_empty());
    assert!(finished.operations.is_empty());
    assert!(finished.reservations.worker_tokens.is_empty());
    assert!(finished.reservations.sample_tokens.is_empty());
    assert!(finished.reservations.station_tokens.is_empty());
    assert!(finished.reservations.tool_tokens.is_empty());
    assert!(
        finished
            .materials
            .values()
            .all(|ledger| { ledger.reserved_total() == 0 && ledger.issued_unconsumed == 0 })
    );
    world.validate_invariants().unwrap();

    accept(
        &mut world,
        Command::AddOrder {
            order_code: Some("SECOND-CYCLE".into()),
            recipe_id: RecipeId::new("rcp-single").unwrap(),
            priority: OrderPriority::Normal,
        },
    );
    accept(
        &mut world,
        Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Autonomous,
        },
    );
    for _ in 0..100 {
        if let Some(task) = world
            .discover_tasks()
            .into_iter()
            .find(|task| matches!(task.id, TaskId::CleanStation { .. }))
        {
            assert_ne!(task.id, first_id);
            let stale = world
                .apply_command_now(Command::AssignTask {
                    worker_id: worker("w-1"),
                    task_id: first_id,
                    target_station_id: None,
                })
                .unwrap();
            assert!(!stale.accepted);
            return;
        }
        assert!(world.advance_next_event().unwrap().is_some());
    }
    panic!("second cleaning cycle did not become visible");
}

#[test]
fn manager_directive_waits_for_attendance_and_cannot_override_urgent_needs() {
    let s = scenario("pd_campus_v3", WorkSelectionMode::Managed);
    let mut offsite = World::new(s.clone()).unwrap();
    assign(&mut offsite, "w-su", stage(1, 0), Some("buf-1"));
    let state = offsite.snapshot().unwrap().state;
    assert_eq!(
        state.workers[&worker("w-su")]
            .colony
            .as_ref()
            .unwrap()
            .attendance,
        AttendanceState::OffSite
    );
    assert!(state.workers[&worker("w-su")].assignment_id.is_none());
    assert!(state.reservations.sample_tokens.is_empty());
    assert_eq!(offsite.view().work_directives.len(), 1);

    let base = World::new(s).unwrap();
    let mut hungry = edit_snapshot(&base, |snapshot| {
        let col = snapshot
            .state
            .workers
            .get_mut(&worker("w-lin"))
            .unwrap()
            .colony
            .as_mut()
            .unwrap();
        col.food_pm_ms = 0;
    });
    assign(&mut hungry, "w-lin", stage(1, 0), Some("buf-1"));
    let state = hungry.snapshot().unwrap().state;
    let assignment = &state.assignments[&state.workers[&worker("w-lin")].assignment_id.unwrap()];
    assert!(matches!(
        assignment.kind,
        WorkRequestKind::Personal {
            activity: PersonalActivityKind::EatMeal,
            ..
        }
    ));
    assert!(state.reservations.sample_tokens.is_empty());
    assert_eq!(hungry.view().work_directives.len(), 1);
}

#[test]
fn unreachable_directive_never_acquires_resources() {
    let base = World::new(scenario("single_order", WorkSelectionMode::Managed)).unwrap();
    let mut world = edit_snapshot(&base, |snapshot| {
        let mut map = snapshot.scenario.map.clone();
        map.tiles[map.width as usize * 2 + 1] = TileKind::Wall;
        map.tiles[map.width as usize * 2 + 3] = TileKind::Wall;
        snapshot.state.map_override = Some(map);
    });
    let before = world.snapshot().unwrap().state;
    let _outcome = world
        .apply_command_now(Command::AssignTask {
            worker_id: worker("w-1"),
            task_id: stage(1, 0),
            target_station_id: Some(station("prep-1")),
        })
        .unwrap();
    let after = world.snapshot().unwrap().state;
    assert_eq!(after.id_counters, before.id_counters);
    assert_eq!(after.reservations, before.reservations);
    assert_eq!(after.materials, before.materials);
    assert!(after.assignments.is_empty());
}

#[test]
fn new_policy_and_arbitration_state_are_chunk_invariant_and_snapshot_complete() {
    let mut s = scenario("pd_campus_v3", WorkSelectionMode::Autonomous);
    for material in &mut s.materials {
        material.initial_stock = 30;
    }
    s.worker_work_modes
        .insert(worker("w-lin"), WorkSelectionMode::Managed);
    s.worker_work_modes
        .insert(worker("w-chen"), WorkSelectionMode::Greedy);
    let mut direct = World::new(s.clone()).unwrap();
    let mut chunked = World::new(s).unwrap();
    let horizon = 480_000;
    direct.advance_to(SimTime(horizon)).unwrap();
    for t in (997..horizon).step_by(997) {
        chunked.advance_to(SimTime(t)).unwrap();
        let _ = chunked.discover_tasks();
        let _ = chunked.view();
    }
    chunked.advance_to(SimTime(horizon)).unwrap();
    assert_eq!(direct.state_hash(), chunked.state_hash());
    assert_eq!(direct.view(), chunked.view());

    let mut restored = World::restore(chunked.snapshot().unwrap()).unwrap();
    direct.advance_to(SimTime(3_120_000)).unwrap();
    restored.advance_to(SimTime(3_120_000)).unwrap();
    assert_eq!(restored.state_hash(), direct.state_hash());
    assert!(direct.view().summary.all_orders_completed);
    assert!(
        direct.discover_tasks().is_empty(),
        "{:?}",
        direct.discover_tasks()
    );
    let finished = direct.snapshot().unwrap().state;
    assert!(
        finished
            .assignments
            .values()
            .all(|assignment| { matches!(assignment.kind, WorkRequestKind::Personal { .. }) })
    );
    assert!(
        finished
            .stations
            .values()
            .filter(|station| station.kind.is_processing())
            .all(|station| {
                matches!(
                    station.cleanliness,
                    sim_core::lab::StationCleanliness::Clean
                ) && matches!(station.slot, sim_core::lab::ProcessSlot::Empty)
            })
    );
}

#[test]
fn return_request_preserves_earned_recovery_and_expires_without_work() {
    let mut source = scenario("pd_campus_v3", WorkSelectionMode::Managed);
    source.initial_orders.clear();
    source.workers.retain(|w| w.id == worker("w-shen"));
    source.workers[0].initial_schedule = Some(vec![TimeAssignment::Joy; 24]);
    source.needs_tuning.initial.joy = 0;
    let mut world = World::new(source).unwrap();
    for _ in 0..100 {
        if world.view().workers[0].step_kind.as_deref() == Some("performing_slack") {
            break;
        }
        world.advance_next_event().unwrap().unwrap();
    }
    assert_eq!(
        world.view().workers[0].step_kind.as_deref(),
        Some("performing_slack")
    );
    world.advance_to(SimTime(world.now().0 + 1_000)).unwrap();
    let before = world.view().workers[0].clone();
    assert!(before.is_slacking);
    assert!(
        before.needs.as_ref().unwrap().joy > 0,
        "recreation restores joy while executing"
    );
    accept(
        &mut world,
        Command::RequestWorkerReturn {
            worker_id: worker("w-shen"),
        },
    );
    let after = world.view().workers[0].clone();
    assert!(!after.is_slacking);
    let a = before.needs.as_ref().unwrap();
    let b = after.needs.as_ref().unwrap();
    assert_eq!(
        (a.food, a.rest, a.joy, a.bladder),
        (b.food, b.rest, b.joy, b.bladder)
    );
    let expires = SimTime(world.now().0 + RETURN_TO_WORK_WINDOW_MS);
    assert_eq!(
        world.view().return_to_work_until[&worker("w-shen")],
        expires
    );
    let mut restored = World::restore(world.snapshot().unwrap()).unwrap();
    world.advance_to(SimTime(expires.0 - 1)).unwrap();
    assert!(!world.view().workers[0].is_slacking);
    world.advance_to(expires).unwrap();
    assert!(world.view().return_to_work_until.is_empty());
    // Expiry permits the next choice; it does not tear down a currently executing idle toil.
    for _ in 0..30 {
        if world.view().workers[0].is_slacking {
            break;
        }
        world.advance_next_event().unwrap().unwrap();
        assert!(world.now().0 <= expires.0 + 10_000);
    }
    assert!(world.view().workers[0].is_slacking);
    restored.advance_to(world.now()).unwrap();
    assert_eq!(world.state_hash(), restored.state_hash());
    world.validate_invariants().unwrap();
}

#[test]
fn mode_changes_during_manual_work_do_not_cancel_an_operation() {
    let mut world = World::new(scenario("single_order", WorkSelectionMode::Autonomous)).unwrap();
    world.advance_to(SimTime(5_000)).unwrap();
    let before = world.snapshot().unwrap().state;
    assert!(matches!(
        before.assignments.values().next().unwrap().step(),
        AssignmentStep::PerformingManualStage { .. }
    ));
    accept(
        &mut world,
        Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Managed,
        },
    );
    let after = world.snapshot().unwrap().state;
    assert_eq!(after.operations, before.operations);
    assert_eq!(after.assignments, before.assignments);
    assert_eq!(after.reservations, before.reservations);
    world.advance_to(SimTime(9_000)).unwrap();
    assert!(world.view().workers[0].assignment_id.is_none());
    assert_eq!(
        world
            .view()
            .stations
            .iter()
            .find(|s| s.id == station("prep-1"))
            .unwrap()
            .slot_kind,
        "auto_running"
    );
}

#[test]
fn busy_worker_keeps_next_directive_until_the_current_commitment_releases() {
    let mut s = scenario("single_order", WorkSelectionMode::Managed);
    let mut second_prep = s
        .stations
        .iter()
        .find(|st| st.id == station("prep-1"))
        .unwrap()
        .clone();
    second_prep.id = station("prep-2");
    second_prep.footprint = vec![GridPos::new(6, 4)];
    second_prep.entry_pos = GridPos::new(5, 4);
    s.stations.push(second_prep);
    let mut world = World::new(s).unwrap();
    assign(&mut world, "w-1", stage(1, 0), Some("prep-1"));
    accept(
        &mut world,
        Command::AddOrder {
            order_code: Some("NEXT-WHEN-FREE".into()),
            recipe_id: RecipeId::new("rcp-single").unwrap(),
            priority: OrderPriority::Normal,
        },
    );
    let before = world.snapshot().unwrap().state;
    assign(&mut world, "w-1", stage(2, 0), Some("prep-2"));
    let queued = world.snapshot().unwrap().state;
    assert_eq!(queued.assignments, before.assignments);
    assert_eq!(queued.reservations, before.reservations);
    assert_eq!(queued.materials, before.materials);
    assert_eq!(queued.id_counters, before.id_counters);
    assert_eq!(world.view().work_directives.len(), 1);

    world.advance_to(SimTime(9_000)).unwrap();
    assert!(world.view().work_directives.is_empty());
    let state = world.snapshot().unwrap().state;
    let assignment = &state.assignments[&state.workers[&worker("w-1")].assignment_id.unwrap()];
    assert!(matches!(
        assignment.kind,
        WorkRequestKind::AdvanceSampleStage {
            order_id: OrderId(2),
            ..
        }
    ));
    assert!(
        state
            .reservations
            .station_tokens
            .contains_key(&station("prep-1"))
    );
    assert!(
        state
            .reservations
            .station_tokens
            .contains_key(&station("prep-2"))
    );
    world.validate_invariants().unwrap();
}

#[test]
fn return_request_cannot_interrupt_urgent_personal_care() {
    let base = World::new(scenario("pd_campus_v3", WorkSelectionMode::Managed)).unwrap();
    let mut world = edit_snapshot(&base, |snapshot| {
        let colony = snapshot
            .state
            .workers
            .get_mut(&worker("w-lin"))
            .unwrap()
            .colony
            .as_mut()
            .unwrap();
        colony.food_pm_ms = 0;
    });
    assign(&mut world, "w-lin", stage(1, 0), Some("buf-1"));
    let before = world.snapshot().unwrap().state;
    let assignment_id = before.workers[&worker("w-lin")].assignment_id.unwrap();
    assert!(matches!(
        before.assignments[&assignment_id].kind,
        WorkRequestKind::Personal {
            activity: PersonalActivityKind::EatMeal,
            ..
        }
    ));
    let _outcome = world
        .apply_command_now(Command::RequestWorkerReturn {
            worker_id: worker("w-lin"),
        })
        .unwrap();
    let after = world.snapshot().unwrap().state;
    assert_eq!(
        after.assignments[&assignment_id],
        before.assignments[&assignment_id]
    );
    assert_eq!(after.reservations, before.reservations);
    assert_eq!(
        after.workers[&worker("w-lin")].colony,
        before.workers[&worker("w-lin")].colony
    );
    assert!(after.reservations.sample_tokens.is_empty());
    world.validate_invariants().unwrap();
}

#[test]
fn inactive_worker_with_urgent_needs_does_not_break_dispatch() {
    let mut s = scenario("pd_campus_v3", WorkSelectionMode::Managed);
    s.initial_orders.clear();
    let base = World::new(s).unwrap();
    let mut world = edit_snapshot(&base, |snapshot| {
        let colony = snapshot
            .state
            .workers
            .get_mut(&worker("w-lin"))
            .unwrap()
            .colony
            .as_mut()
            .unwrap();
        colony.food_pm_ms = 0;
    });
    accept(
        &mut world,
        Command::SetWorkerActive {
            worker_id: worker("w-lin"),
            active: false,
        },
    );
    let state = world.snapshot().unwrap().state;
    let assignment_id = state.workers[&worker("w-lin")].assignment_id.unwrap();
    assert!(matches!(
        state.assignments[&assignment_id].kind,
        WorkRequestKind::Personal {
            activity: PersonalActivityKind::EatMeal,
            ..
        }
    ));
    world.advance_to(SimTime(30_000)).unwrap();
    world.validate_invariants().unwrap();
}

#[test]
fn missing_need_job_falls_through_consistently_for_every_work_mode() {
    let mut source = scenario("pd_campus_v3", WorkSelectionMode::Managed);
    source.workers.retain(|w| w.id == worker("w-lin"));
    source
        .stations
        .retain(|station| station.kind != sim_core::StationKind::Cafeteria);
    source.needs_tuning.initial.food = 0;
    for mode in [
        WorkSelectionMode::Greedy,
        WorkSelectionMode::Autonomous,
        WorkSelectionMode::Managed,
    ] {
        let mut source = source.clone();
        source.work_selection_mode = mode;
        let mut world = World::new(source).unwrap();
        if mode == WorkSelectionMode::Managed {
            assign(&mut world, "w-lin", stage(1, 0), Some("buf-1"));
        }
        // A pre-existing idle action may finish first, but no unavailable food
        // giver may permanently veto an otherwise valid assigned/work job.
        for _ in 0..100 {
            let has_lab = world
                .snapshot()
                .unwrap()
                .state
                .assignments
                .values()
                .any(|a| matches!(a.kind, WorkRequestKind::AdvanceSampleStage { .. }));
            if has_lab {
                break;
            }
            world.advance_next_event().unwrap().unwrap();
            assert!(world.now().0 <= 20_000, "{mode:?} stranded the worker");
        }
        let state = world.snapshot().unwrap().state;
        let id = state.workers[&worker("w-lin")].assignment_id.unwrap();
        assert!(
            matches!(
                state.assignments[&id].kind,
                WorkRequestKind::AdvanceSampleStage { .. }
            ),
            "{mode:?}"
        );
        assert!(!state.reservations.station_tokens.is_empty());
        assert!(world.view().work_directives.is_empty());
        world.validate_invariants().unwrap();
    }
}
