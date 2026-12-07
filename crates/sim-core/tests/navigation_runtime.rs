use sim_core::{
    AuthorityLevel, Command, Scenario, SimTime, Snapshot, StateHash, TileEdit, WorkSelectionMode,
    WorkerId, World,
    event::{EventPayload, ScheduledEvent},
    spatial::{GridPos, MapDef, TileKind, WorkerMotion},
};

fn worker_id() -> WorkerId {
    WorkerId::new("w-1").unwrap()
}

/// A long, open route gives construction a genuine alternative after the
/// already-started segment. The worker carries a real sample/material commitment.
fn walking_world() -> World {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/single_order.json"
    ))
    .unwrap();
    let mut scenario: Scenario = serde_json::from_str(&raw).unwrap();
    let (width, height) = (10_u16, 8_u16);
    scenario.map = MapDef {
        width,
        height,
        tiles: (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    if x == 0 || x == width - 1 || y == 0 || y == height - 1 {
                        TileKind::Wall
                    } else {
                        TileKind::Floor
                    }
                })
            })
            .collect(),
        rooms: Vec::new(),
    };
    for station in &mut scenario.stations {
        let (footprint, entry) = match station.id.as_str() {
            "storage-1" => (GridPos::new(1, 1), GridPos::new(1, 2)),
            "prep-1" => (GridPos::new(8, 4), GridPos::new(7, 4)),
            "tool-dock-1" => (GridPos::new(1, 6), GridPos::new(2, 6)),
            "archive-1" => (GridPos::new(8, 6), GridPos::new(7, 6)),
            other => panic!("unexpected fixture station {other}"),
        };
        station.footprint = vec![footprint];
        station.entry_pos = entry;
    }
    scenario.workers[0].start_pos = GridPos::new(1, 2);
    scenario.work_selection_mode = WorkSelectionMode::Autonomous;
    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTime(1_500)).unwrap();
    let before = motion(&world);
    assert!(
        before.path_index >= 2,
        "the regression requires an already advanced route"
    );
    assert!(
        world.snapshot().unwrap().state.workers[&worker_id()]
            .carried_sample
            .is_some()
    );
    accept(&mut world, Command::SetGodMode { enabled: true });
    world
}

fn accept(world: &mut World, command: Command) {
    let result = world
        .apply_command_checked(command, AuthorityLevel::DirectorGodMode)
        .unwrap();
    assert!(
        result.accepted,
        "{}: {}",
        result.reason_code, result.message_zh
    );
}

fn motion(world: &World) -> WorkerMotion {
    world.snapshot().unwrap().state.workers[&worker_id()]
        .motion
        .clone()
        .unwrap()
}

fn current_arrival(world: &World) -> ScheduledEvent {
    let current = motion(world);
    world
        .snapshot()
        .unwrap()
        .state
        .event_queue
        .into_iter()
        .find(|event| {
            event.time_ms == current.arrives_at_ms
                && matches!(&event.payload, EventPayload::WorkerStepArrived {
                worker_id: id, motion_generation, toil_index, path_index, ..
            } if *id == worker_id() && *motion_generation == current.generation
                && *toil_index == current.toil_index && *path_index == current.path_index)
        })
        .expect("a live walk has an arrival matching its route revision")
}

fn detour(world: &mut World) -> GridPos {
    let old = motion(world);
    let blocked = old.path[old.path_index + 1];
    accept(
        world,
        Command::PaintTiles {
            edits: vec![TileEdit {
                pos: blocked,
                tile: TileKind::Wall,
            }],
            room_label_zh: None,
        },
    );
    blocked
}

fn rehash(snapshot: &mut Snapshot) {
    snapshot.state.event_queue.sort();
    snapshot.expected_state_hash =
        StateHash::from_canonical_bytes(&serde_json::to_vec(&snapshot.state).unwrap());
}

#[test]
fn construction_requeues_an_advanced_route_without_teleporting_or_delaying_its_segment() {
    let mut world = walking_world();
    let before = motion(&world);
    let blocked = detour(&mut world);
    let after = motion(&world);
    assert_eq!((after.from, after.to), (before.from, before.to));
    assert_eq!(
        (after.starts_at_ms, after.arrives_at_ms),
        (before.starts_at_ms, before.arrives_at_ms)
    );
    assert_eq!(after.toil_index, before.toil_index);
    assert_ne!(after.generation, before.generation);
    assert_eq!(after.path_index, 1);
    assert!(!after.path.contains(&blocked));
    assert_eq!(current_arrival(&world).time_ms, before.arrives_at_ms);

    world
        .advance_to(SimTime(before.arrives_at_ms.0 - 1))
        .unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.workers[&worker_id()].pos,
        before.from
    );
    world.advance_to(before.arrives_at_ms).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.workers[&worker_id()].pos,
        before.to
    );
    assert_eq!(motion(&world).starts_at_ms, before.arrives_at_ms);
    world.advance_to(SimTime(200_000)).unwrap();
    assert!(world.view().summary.all_orders_completed);
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn duplicate_old_route_wrong_toil_and_wrong_timestamp_events_cannot_move_a_worker() {
    let mut world = walking_world();
    let old_arrival = current_arrival(&world);
    detour(&mut world);
    let current = motion(&world);
    let current_event = current_arrival(&world);
    let mut snapshot = world.snapshot().unwrap();

    let mut too_early = current_event.clone();
    too_early.time_ms = SimTime(1_750);
    let mut wrong_toil = current_event.clone();
    if let EventPayload::WorkerStepArrived { toil_index, .. } = &mut wrong_toil.payload {
        *toil_index += 1;
    }
    // The actual old route event is also still present after the reroute. Add
    // duplicates of both it and the valid event to exercise handler idempotence.
    for mut event in [too_early, wrong_toil, old_arrival, current_event] {
        event.event_sequence = snapshot.state.next_event_sequence;
        snapshot.state.next_event_sequence += 1;
        snapshot.state.event_queue.push(event);
    }
    rehash(&mut snapshot);
    let mut world = World::restore(snapshot).unwrap();

    world.advance_to(SimTime(1_750)).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.workers[&worker_id()].pos,
        current.from
    );
    assert_eq!(
        motion(&world),
        current,
        "arrival timestamp must match, even with the right route ID"
    );
    world.advance_to(current.arrives_at_ms).unwrap();
    assert_eq!(
        world.snapshot().unwrap().state.workers[&worker_id()].pos,
        current.to
    );
    let next = motion(&world);
    assert_eq!(
        next.path_index, 2,
        "duplicates must not advance extra tiles"
    );
    assert_eq!(next.starts_at_ms, current.arrives_at_ms);
    assert_eq!(next.arrives_at_ms, SimTime(current.arrives_at_ms.0 + 1_000));
    world.advance_to(SimTime(200_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn a_rerouted_job_restores_with_identical_movement_and_completion_hashes() {
    let mut uninterrupted = walking_world();
    detour(&mut uninterrupted);
    let serialized = serde_json::to_string(&uninterrupted.snapshot().unwrap()).unwrap();
    let mut restored = World::restore(serde_json::from_str(&serialized).unwrap()).unwrap();
    assert_eq!(uninterrupted.state_hash(), restored.state_hash());
    assert_eq!(motion(&uninterrupted), motion(&restored));

    uninterrupted.advance_to(SimTime(20_000)).unwrap();
    for time in [1_501, 1_999, 2_000, 2_222, 8_000, 19_999, 20_000] {
        restored.advance_to(SimTime(time)).unwrap();
    }
    assert_eq!(uninterrupted.state_hash(), restored.state_hash());
    uninterrupted.advance_to(SimTime(200_000)).unwrap();
    for time in [21_000, 24_000, 40_000, 200_000] {
        restored.advance_to(SimTime(time)).unwrap();
    }
    assert_eq!(uninterrupted.state_hash(), restored.state_hash());
    assert!(restored.view().summary.lab_settled_and_clean);
}

#[test]
fn construction_cannot_replace_the_physical_segment_already_in_flight() {
    let mut world = walking_world();
    let before = motion(&world);
    let event_before = current_arrival(&world);
    let result = world
        .apply_command_checked(
            Command::PaintTiles {
                edits: vec![TileEdit {
                    pos: before.to,
                    tile: TileKind::Wall,
                }],
                room_label_zh: None,
            },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    assert!(!result.accepted);
    assert_eq!(result.reason_code, "OCCUPIED_BY_WORKER");
    assert_eq!(motion(&world), before);
    assert_eq!(current_arrival(&world), event_before);
    world.advance_to(SimTime(200_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn restore_rejects_a_walk_without_its_current_route_arrival() {
    let mut world = walking_world();
    detour(&mut world);
    let current = current_arrival(&world);
    let mut snapshot = world.snapshot().unwrap();
    snapshot
        .state
        .event_queue
        .retain(|event| event.event_sequence != current.event_sequence);
    rehash(&mut snapshot);
    let error = World::restore(snapshot)
        .expect_err("missing arrival must be detected before a worker can freeze");
    assert!(error.message.contains("arrival event"), "{}", error.message);
}
