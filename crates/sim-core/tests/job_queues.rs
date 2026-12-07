use sim_core::{
    Command, GridPos, MaterialId, OrderId, Scenario, SimTime, StationId, TaskId, TimeAssignment,
    WorkSelectionMode, WorkerId, World,
    dispatch::MAX_QUEUED_JOBS,
    jobs::{JobCondition, WorkRequestKind},
};

fn worker() -> WorkerId {
    WorkerId::new("w-1").unwrap()
}
fn station(id: &str) -> StationId {
    StationId::new(id).unwrap()
}
fn task(order: u64) -> TaskId {
    TaskId::AdvanceOrder {
        order_id: OrderId(order),
        stage_index: 0,
    }
}

fn scenario(count: usize, stock: u64) -> Scenario {
    let mut source: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/single_order.json")).unwrap();
    source.work_selection_mode = WorkSelectionMode::Managed;
    let order = source.initial_orders[0].clone();
    source.initial_orders = (1..=count)
        .map(|index| {
            let mut order = order.clone();
            order.order_code = format!("QUEUE-{index}");
            order
        })
        .collect();
    source.materials[0].initial_stock = stock;
    source
}

fn parallel_stations(mut source: Scenario) -> Scenario {
    let prep = source
        .stations
        .iter()
        .find(|s| s.id == station("prep-1"))
        .unwrap()
        .clone();
    for (id, footprint, entry) in [
        ("prep-2", GridPos::new(6, 4), GridPos::new(5, 4)),
        ("prep-3", GridPos::new(3, 4), GridPos::new(3, 3)),
    ] {
        let mut station = prep.clone();
        station.id = StationId::new(id).unwrap();
        station.footprint = vec![footprint];
        station.entry_pos = entry;
        source.stations.push(station);
    }
    source
}

fn accept(world: &mut World, command: Command) {
    let outcome = world.apply_command_now(command).unwrap();
    assert!(
        outcome.accepted,
        "{}: {}",
        outcome.reason_code, outcome.message_zh
    );
}

fn enqueue(world: &mut World, order: u64, target: Option<&str>) {
    accept(
        world,
        Command::EnqueueTask {
            worker_id: worker(),
            task_id: task(order),
            target_station_id: target.map(station),
        },
    );
}

#[test]
fn enqueue_preserves_current_job_and_starts_heads_in_fifo_order() {
    let mut world = World::new(parallel_stations(scenario(3, 3))).unwrap();
    accept(
        &mut world,
        Command::AssignTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: Some(station("prep-1")),
        },
    );
    let before = world.snapshot().unwrap().state;
    enqueue(&mut world, 2, Some("prep-2"));
    enqueue(&mut world, 3, Some("prep-3"));
    let queued = world.snapshot().unwrap().state;
    assert_eq!(queued.assignments, before.assignments);
    assert_eq!(queued.reservations, before.reservations);
    assert_eq!(queued.materials, before.materials);
    assert_eq!(queued.id_counters, before.id_counters);
    assert_eq!(
        world.view().work_queues[&worker()]
            .iter()
            .map(|d| d.task_id.clone())
            .collect::<Vec<_>>(),
        vec![task(2), task(3)]
    );
    world.advance_to(SimTime(9_000)).unwrap();
    let state = world.snapshot().unwrap().state;
    let current = &state.assignments[&state.workers[&worker()].assignment_id.unwrap()];
    assert!(matches!(
        current.kind,
        WorkRequestKind::AdvanceSampleStage {
            order_id: OrderId(2),
            ..
        }
    ));
    assert_eq!(world.view().work_queues[&worker()][0].task_id, task(3));
    world.validate_invariants().unwrap();
}

#[test]
fn blocked_queue_head_owns_no_physical_resources_and_cannot_be_skipped() {
    let mut world = World::new(scenario(2, 0)).unwrap();
    let before = world.snapshot().unwrap().state;
    enqueue(&mut world, 1, None);
    enqueue(&mut world, 2, None);
    world.advance_to(SimTime(10_000)).unwrap();
    let blocked = world.snapshot().unwrap().state;
    assert_eq!(blocked.id_counters, before.id_counters);
    assert!(blocked.assignments.is_empty());
    assert!(blocked.reservations.records.is_empty());
    assert_eq!(world.view().work_queues[&worker()].len(), 2);
    accept(
        &mut world,
        Command::RestockMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 1,
        },
    );
    let current = world
        .snapshot()
        .unwrap()
        .state
        .assignments
        .values()
        .next()
        .unwrap()
        .kind
        .clone();
    assert!(matches!(
        current,
        WorkRequestKind::AdvanceSampleStage {
            order_id: OrderId(1),
            ..
        }
    ));
    assert_eq!(world.view().work_queues[&worker()][0].task_id, task(2));
}

#[test]
fn clearing_pending_queue_never_cancels_the_current_physical_commitment() {
    let mut world = World::new(scenario(2, 2)).unwrap();
    accept(
        &mut world,
        Command::AssignTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: None,
        },
    );
    enqueue(&mut world, 2, None);
    let before = world.snapshot().unwrap().state;
    accept(
        &mut world,
        Command::ClearWorkerDirective {
            worker_id: worker(),
        },
    );
    let after = world.snapshot().unwrap().state;
    assert!(world.view().work_queues.is_empty());
    assert_eq!(after.assignments, before.assignments);
    assert_eq!(after.reservations, before.reservations);
    assert_eq!(after.materials, before.materials);
    assert_eq!(after.id_counters, before.id_counters);
    assert!(after.workers[&worker()].carried_sample.is_some());
    world.validate_invariants().unwrap();
}

#[test]
fn queued_target_removed_before_claim_is_pruned_without_allocating() {
    let mut source = parallel_stations(scenario(1, 0));
    source.workers[0].initially_active = false;
    let mut world = World::new(source).unwrap();
    enqueue(&mut world, 1, Some("prep-2"));
    let before = world.snapshot().unwrap().state;
    accept(
        &mut world,
        Command::DemolishStation {
            station_id: station("prep-2"),
        },
    );
    let after = world.snapshot().unwrap().state;
    assert!(world.view().work_queues.is_empty());
    assert!(after.reservations.records.is_empty());
    assert_eq!(after.id_counters, before.id_counters);
    assert_eq!(after.materials, before.materials);
    assert_eq!(
        world.discover_tasks()[0].id,
        task(1),
        "unclaimed demand survives a target disappearing"
    );
    world.validate_invariants().unwrap();
}

#[test]
fn queue_rejects_duplicate_and_overflow_without_mutating_existing_entries() {
    let mut world = World::new(scenario(MAX_QUEUED_JOBS + 1, 0)).unwrap();
    for order in 1..=MAX_QUEUED_JOBS as u64 {
        enqueue(&mut world, order, None);
    }
    let before = world.snapshot().unwrap().state;
    let duplicate = world
        .apply_command_now(Command::EnqueueTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: None,
        })
        .unwrap();
    assert!(!duplicate.accepted);
    assert_eq!(duplicate.reason_code, "TASK_ALREADY_QUEUED");
    let overflow = world
        .apply_command_now(Command::EnqueueTask {
            worker_id: worker(),
            task_id: task(MAX_QUEUED_JOBS as u64 + 1),
            target_station_id: None,
        })
        .unwrap();
    assert!(!overflow.accepted);
    assert_eq!(overflow.reason_code, "QUEUE_FULL");
    let after = world.snapshot().unwrap().state;
    assert_eq!(before.work_queues, after.work_queues);
    assert_eq!(before.id_counters, after.id_counters);
    assert_eq!(before.reservations, after.reservations);
}

#[test]
fn explicit_interrupt_releases_precommit_claims_and_defers_committed_cargo() {
    let mut source = scenario(1, 1);
    source.workers[0].start_pos = GridPos::new(3, 1);
    let mut world = World::new(source).unwrap();
    accept(
        &mut world,
        Command::AssignTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: None,
        },
    );
    let interrupted = world
        .apply_command_now(Command::InterruptWorkerJob {
            worker_id: worker(),
        })
        .unwrap();
    assert!(interrupted.accepted);
    assert_eq!(interrupted.reason_code, "OK");
    let state = world.snapshot().unwrap().state;
    assert!(state.assignments.is_empty());
    assert!(state.reservations.records.is_empty());
    assert_eq!(
        state
            .materials
            .values()
            .next()
            .unwrap()
            .shelf_available_total,
        1
    );
    accept(
        &mut world,
        Command::AssignTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: None,
        },
    );
    world.advance_to(SimTime(1_000)).unwrap();
    let before = world.snapshot().unwrap().state;
    let deferred = world
        .apply_command_now(Command::InterruptWorkerJob {
            worker_id: worker(),
        })
        .unwrap();
    assert!(deferred.accepted);
    assert_eq!(deferred.reason_code, "DEFERRED");
    let after = world.snapshot().unwrap().state;
    assert_eq!(after.assignments, before.assignments);
    assert_eq!(after.reservations, before.reservations);
    assert_eq!(
        after.workers[&worker()].carried_sample,
        before.workers[&worker()].carried_sample
    );
    assert_eq!(
        after.pending_job_interruptions[&worker()],
        JobCondition::InterruptForced
    );
    world.advance_to(SimTime(30_000)).unwrap();
    assert!(world.view().pending_job_interruptions.is_empty());
    world.validate_invariants().unwrap();
}

#[test]
fn queues_and_deferred_interruption_are_snapshot_and_command_replay_state() {
    let mut source = parallel_stations(scenario(3, 3));
    source.workers[0].start_pos = GridPos::new(3, 1);
    let mut world = World::new(source.clone()).unwrap();
    accept(
        &mut world,
        Command::AssignTask {
            worker_id: worker(),
            task_id: task(1),
            target_station_id: Some(station("prep-1")),
        },
    );
    enqueue(&mut world, 2, Some("prep-2"));
    enqueue(&mut world, 3, Some("prep-3"));
    world.advance_to(SimTime(1_000)).unwrap();
    let deferred = world
        .apply_command_now(Command::InterruptWorkerJob {
            worker_id: worker(),
        })
        .unwrap();
    assert_eq!(deferred.reason_code, "DEFERRED");
    let mut restored = World::restore(world.snapshot().unwrap()).unwrap();
    assert_eq!(restored.state_hash(), world.state_hash());
    world.advance_to(SimTime(100_000)).unwrap();
    restored.advance_to(SimTime(100_000)).unwrap();
    assert_eq!(restored.state_hash(), world.state_hash());
    assert!(world.view().work_queues.is_empty());
    assert!(world.view().pending_job_interruptions.is_empty());
    let (replayed, _) =
        World::replay_from_scenario(source, &world.command_log(), SimTime(100_000)).unwrap();
    assert_eq!(replayed.state_hash(), world.state_hash());
}

#[test]
fn necessary_activity_is_not_restarted_by_periodic_thought_but_forced_cancel_keeps_recovery() {
    let mut source: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/pd_campus_v3.json")).unwrap();
    source.initial_orders.clear();
    source.work_selection_mode = WorkSelectionMode::Managed;
    source.workers.retain(|w| w.id.as_str() == "w-lin");
    source.workers[0].initial_schedule = Some(vec![TimeAssignment::Work; 24]);
    source.needs_tuning.initial.food = 0;
    source.needs_tuning.initial.rest = 0;
    let id = source.workers[0].id.clone();
    let mut world = World::new(source).unwrap();
    for _ in 0..100 {
        if world.view().workers[0].step_kind.as_deref() == Some("performing_eat") {
            break;
        }
        world.advance_next_event().unwrap().unwrap();
    }
    assert_eq!(
        world.view().workers[0].step_kind.as_deref(),
        Some("performing_eat")
    );
    let original = world.snapshot().unwrap().state.workers[&id]
        .assignment_id
        .unwrap();
    world.advance_to(SimTime(world.now().0 + 8_000)).unwrap();
    let before = world.view();
    let needs = before.workers[0].needs.as_ref().unwrap();
    assert!(
        needs.food > 150 && needs.rest < 150,
        "food crosses its urgency threshold while rest remains urgent"
    );
    assert_eq!(
        before.workers[0].assignment_id,
        Some(original),
        "optional thought must let the current meal finish"
    );
    let outcome = world
        .apply_command_now(Command::InterruptWorkerJob {
            worker_id: id.clone(),
        })
        .unwrap();
    assert!(outcome.accepted);
    assert_eq!(outcome.reason_code, "OK");
    let after = world.view();
    let after_needs = after.workers[0].needs.as_ref().unwrap();
    assert_ne!(after.workers[0].assignment_id, Some(original));
    assert_eq!(
        (needs.food, needs.rest, needs.joy, needs.bladder),
        (
            after_needs.food,
            after_needs.rest,
            after_needs.joy,
            after_needs.bladder
        )
    );
    world.validate_invariants().unwrap();
}
