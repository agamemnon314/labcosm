use sim_core::{
    Command, Scenario, SimTime, Snapshot, StateHash, World,
    event::{EventPayload, ScheduledEvent},
    jobs::{Operation, OperationKind},
};

fn running_world() -> (World, Operation) {
    let scenario: Scenario =
        serde_json::from_str(include_str!("../../../scenarios/single_order.json")).unwrap();
    let mut world = World::new(scenario).unwrap();
    for _ in 0..100 {
        let state = world.snapshot().unwrap().state;
        if let Some(operation) = state
            .operations
            .values()
            .find(|operation| operation.kind == OperationKind::ManualStage)
        {
            return (world, operation.clone());
        }
        world.advance_next_event().unwrap().expect("pending work");
    }
    panic!("fixture must reach a real manual operation");
}

fn deadline(operation: &Operation) -> SimTime {
    operation
        .segment_started_at_ms
        .checked_add_ms(operation.remaining_ms)
        .unwrap()
}

fn completion(snapshot: &Snapshot, operation: &Operation) -> ScheduledEvent {
    snapshot
        .state
        .event_queue
        .iter()
        .find(|event| {
            event.time_ms == deadline(operation)
                && matches!(event.payload, EventPayload::OperationCompleted {
                    operation_id, generation,
                } if operation_id == operation.id && generation == operation.generation)
        })
        .expect("executing operation has its current completion event")
        .clone()
}

fn add_event(snapshot: &mut Snapshot, mut event: ScheduledEvent) {
    event.event_sequence = snapshot.state.next_event_sequence;
    snapshot.state.next_event_sequence += 1;
    snapshot.state.event_queue.push(event);
}

fn rehash(snapshot: &mut Snapshot) {
    snapshot.state.event_queue.sort();
    snapshot.expected_state_hash =
        StateHash::from_canonical_bytes(&serde_json::to_vec(&snapshot.state).unwrap());
}

#[test]
fn restore_requires_the_current_completion_event_at_its_exact_deadline() {
    let (world, operation) = running_world();
    for wrong_time in [
        None,
        Some(SimTime(deadline(&operation).0 - 1)),
        Some(SimTime(deadline(&operation).0 + 1)),
    ] {
        let mut snapshot = world.snapshot().unwrap();
        let current = completion(&snapshot, &operation);
        snapshot
            .state
            .event_queue
            .retain(|event| event.event_sequence != current.event_sequence);
        if let Some(time) = wrong_time {
            let mut wrong = current;
            wrong.time_ms = time;
            add_event(&mut snapshot, wrong);
        }
        rehash(&mut snapshot);
        let error = World::restore(snapshot).unwrap_err();
        assert!(
            error.message.contains("completion event"),
            "a recomputed hash cannot make missing or mistimed continuation valid: {}",
            error.message
        );
    }
}

#[test]
fn same_generation_early_late_and_duplicate_events_cannot_change_execution() {
    let (mut control, operation) = running_world();
    let end = deadline(&operation);
    let early = SimTime(control.now().0 + operation.remaining_ms / 2);
    let late = SimTime(end.0 + operation.remaining_ms / 2);
    let mut snapshot = control.snapshot().unwrap();
    let current = completion(&snapshot, &operation);
    for at in [early, end, late] {
        let mut duplicate = current.clone();
        duplicate.time_ms = at;
        add_event(&mut snapshot, duplicate);
    }
    rehash(&mut snapshot);
    let mut world = World::restore(snapshot).unwrap();
    assert_eq!(
        world.view().summary.next_effective_event_ms,
        Some(end),
        "an early event with the right generation is still stale"
    );

    world.advance_to(early).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.operations[&operation.id],
        operation
    );
    world.advance_to(SimTime(end.0 - 1)).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.operations[&operation.id],
        operation
    );
    world.advance_to(end).unwrap();
    assert!(
        !world
            .snapshot()
            .unwrap()
            .state
            .operations
            .contains_key(&operation.id)
    );

    world.advance_to(late).unwrap();
    control.advance_to(late).unwrap();
    let actual = world.snapshot().unwrap().state;
    let expected = control.snapshot().unwrap().state;
    assert_eq!(actual.operations, expected.operations);
    assert_eq!(actual.assignments, expected.assignments);
    assert_eq!(actual.samples, expected.samples);
    assert_eq!(actual.materials, expected.materials);
    assert_eq!(actual.reservations, expected.reservations);
    world.advance_to(SimTime(200_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn paused_operation_restores_without_a_completion_and_repair_preserves_remaining_work() {
    let (mut world, original) = running_world();
    let elapsed = original.total_duration_ms / 4;
    world.advance_to(SimTime(world.now().0 + elapsed)).unwrap();
    let pause_time = world.now();
    let station = original.station_id.clone().unwrap();
    assert!(
        world
            .apply_command_now(Command::InjectFault {
                station_id: station.clone(),
                auto_repair_after_ms: None,
                reason: None,
            })
            .unwrap()
            .accepted
    );
    let mut snapshot = world.snapshot().unwrap();
    let paused = snapshot.state.operations[&original.id].clone();
    assert!(paused.paused_by_fault);
    assert_eq!(paused.remaining_ms, original.total_duration_ms - elapsed);
    assert_ne!(paused.generation, original.generation);
    snapshot.state.event_queue.retain(|event| {
        !matches!(event.payload,
        EventPayload::OperationCompleted { operation_id, .. } if operation_id == original.id)
    });
    rehash(&mut snapshot);
    let mut world = World::restore(snapshot).unwrap();
    let repair_time = SimTime(deadline(&original).0 + elapsed);
    world.advance_to(repair_time).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.operations[&original.id],
        paused
    );
    assert!(
        world
            .apply_command_now(Command::RepairStation {
                station_id: station
            })
            .unwrap()
            .accepted
    );
    let snapshot = world.snapshot().unwrap();
    let resumed = snapshot.state.operations[&original.id].clone();
    assert!(!resumed.paused_by_fault);
    assert_ne!(resumed.generation, paused.generation);
    assert_eq!(resumed.remaining_ms, paused.remaining_ms);
    let expected_end = SimTime(deadline(&original).0 + repair_time.saturating_sub(pause_time));
    assert_eq!(deadline(&resumed), expected_end);
    assert_eq!(completion(&snapshot, &resumed).time_ms, expected_end);

    world.advance_to(SimTime(expected_end.0 - 1)).unwrap();
    assert!(
        world
            .snapshot()
            .unwrap()
            .state
            .operations
            .contains_key(&original.id)
    );
    world.advance_to(expected_end).unwrap();
    let state = world.snapshot().unwrap().state;
    assert!(!state.operations.contains_key(&original.id));
    let automatic = state
        .operations
        .values()
        .find(|op| op.kind == OperationKind::AutoStage)
        .unwrap();
    assert_eq!(automatic.segment_started_at_ms, expected_end);
    world.advance_to(SimTime(200_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn restore_rejects_inconsistent_operation_clocks_even_with_a_valid_hash() {
    let (world, original) = running_world();
    for defect in [
        "remaining_exceeds_total",
        "empty_duration",
        "future_segment",
        "expired",
        "unsafe_deadline",
    ] {
        let mut snapshot = world.snapshot().unwrap();
        let now = snapshot.state.now_ms;
        let operation = snapshot.state.operations.get_mut(&original.id).unwrap();
        match defect {
            "remaining_exceeds_total" => operation.remaining_ms = operation.total_duration_ms + 1,
            "empty_duration" => {
                operation.total_duration_ms = 0;
                operation.remaining_ms = 0;
            }
            "future_segment" => operation.segment_started_at_ms = SimTime(now.0 + 1),
            "expired" => {
                operation.segment_started_at_ms = now;
                operation.remaining_ms = 0;
            }
            "unsafe_deadline" => {
                operation.total_duration_ms = sim_core::time::MAX_SAFE_SIM_TIME_MS;
                operation.remaining_ms = operation.total_duration_ms;
            }
            _ => unreachable!(),
        }
        rehash(&mut snapshot);
        assert!(World::restore(snapshot).is_err(), "accepted {defect}");
    }
}
