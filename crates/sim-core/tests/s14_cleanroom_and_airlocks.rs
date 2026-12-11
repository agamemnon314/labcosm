use sim_core::{
    AtomicTaskSpec, Command, CommandOutcome, CostSpec, DoorDef, DoorId, DoorKind,
    EquipmentArchetype, FacilityRole, FacilitySpec, FacilityTarget, FootprintSize, GridPos,
    InterruptPolicy, MaterialSpec, PersonnelSpec, RoomId, RoomRect, RoomZoneDef, RoomZoneKind,
    SCENARIO_SCHEMA_S14, ScenarioDef, ScenarioError, SimTick, SkillMask, StationBatchSpec,
    StationDef, StationId, TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef, TaskStatus,
    TimeSpec, WorkerDef, WorkerId, WorkerRole, World,
};
use std::fs;
use std::path::PathBuf;

fn worker(id: u32, pos: GridPos) -> WorkerDef {
    WorkerDef {
        training: Default::default(),
        id: WorkerId(id),
        name: format!("W{id}"),
        role: WorkerRole::ProcessEngineer,
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    }
}

fn station(id: u32, footprint: GridPos, spot: GridPos) -> StationDef {
    StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(id),
        name: format!("ST{id}"),
        archetype: EquipmentArchetype::Bioreactor,
        footprint_pos: footprint,
        footprint_size: FootprintSize::ONE,
        interaction_pos: spot,
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    }
}

fn process_node(id: u64, station_id: u32, work_ticks: u64, priority: i32) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Proc-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                role: FacilityRole::Process,
                target: FacilityTarget::Station {
                    station_id: StationId(station_id),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::ALL,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                priority,
                ..CostSpec::default()
            },
        }),
    }
}

fn two_room_airlock_scenario(airlock_cost: u16, include_lower_door: bool) -> ScenarioDef {
    let mut obstacles: Vec<GridPos> = (0..5)
        .filter(|&y| y != 1 && !(include_lower_door && y == 3))
        .map(|y| GridPos { x: 4, y })
        .collect();
    if !include_lower_door {
        obstacles.sort_by_key(|p| (p.y, p.x));
    }
    let mut doors = vec![DoorDef {
        interlock: None,
        max_occupants: 1,
        id: DoorId(1),
        name: "DR-Airlock".to_owned(),
        pos: GridPos { x: 4, y: 1 },
        kind: DoorKind::Airlock,
        traversal_ticks: Some(airlock_cost),
    }];
    if include_lower_door {
        doors.push(DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(2),
            name: "DR-Std".to_owned(),
            pos: GridPos { x: 4, y: 3 },
            kind: DoorKind::StandardDoor,
            traversal_ticks: Some(1),
        });
    }
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S14.to_owned(),
        id: "s14-01".to_owned(),
        title: "S14 Airlock Route Test".to_owned(),
        room: RoomRect {
            width: 9,
            height: 5,
        },
        worker: worker(1, GridPos { x: 1, y: 1 }),
        extra_workers: Vec::new(),
        station: station(1, GridPos { x: 7, y: 1 }, GridPos { x: 6, y: 1 }),
        extra_stations: Vec::new(),
        obstacles,
        doors,
        room_zones: vec![
            RoomZoneDef {
                furnishings: Vec::new(),
                floor_markings: Vec::new(),
                id: RoomId(1),
                name: "Left".to_owned(),
                seed_pos: GridPos { x: 1, y: 1 },
                kind: RoomZoneKind::GeneralLab,
                initial_cleanliness_permille: 1000,
                min_cleanliness_permille: None,
                shed_per_tick_permille: None,
            },
            RoomZoneDef {
                furnishings: Vec::new(),
                floor_markings: Vec::new(),
                id: RoomId(2),
                name: "Right".to_owned(),
                seed_pos: GridPos { x: 6, y: 1 },
                kind: RoomZoneKind::GeneralLab,
                initial_cleanliness_permille: 1000,
                min_cleanliness_permille: None,
                shed_per_tick_permille: None,
            },
        ],
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![process_node(1, 1, 1, 10)],
            edges: Vec::new(),
        }),
        dispatch_policy: Default::default(),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        ..Default::default()
    }
}

#[test]
fn s14_01_airlock_traversal_ticks_and_weighted_astar_route_selection() {
    // Route A: top airlock (4,1) cost=6 => 4 + 6 = 10 ticks; bottom standard door (4,3) cost=1 => 9 ticks.
    let mut world_detour = World::new(two_room_airlock_scenario(6, true)).unwrap();
    let mut visited_detour = Vec::new();
    for _ in 0..15 {
        world_detour.step_tick();
        visited_detour.push(world_detour.view().worker.pos);
    }
    assert!(visited_detour.contains(&GridPos { x: 4, y: 3 }));
    assert!(!visited_detour.contains(&GridPos { x: 4, y: 1 }));

    // Single corridor with 3-tick airlock at (4,1): verify dwell ticks 2 -> 1 -> 0 and door auto-close.
    let mut world_airlock = World::new(two_room_airlock_scenario(3, false)).unwrap();
    let mut dwell_counts = Vec::new();
    let mut open_at_tick = Vec::new();
    for t in 1..=9 {
        world_airlock.step_tick();
        let v = world_airlock.view();
        if v.worker.pos == (GridPos { x: 4, y: 1 }) {
            dwell_counts.push((t, v.worker.airlock_ticks_left));
        }
        open_at_tick.push((t, v.doors[0].is_open));
    }
    assert_eq!(dwell_counts, vec![(3, 2), (4, 1), (5, 0)]);
    assert!(open_at_tick.iter().any(|&(t, open)| t == 3 && open));
    assert!(open_at_tick.iter().any(|&(t, open)| t == 5 && open));
    assert!(open_at_tick.iter().any(|&(t, open)| t == 8 && !open));
    assert!(matches!(
        world_airlock.view().tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(8),
            ..
        }
    ));
}

fn cleanroom_block_scenario() -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S14.to_owned(),
        id: "s14-02".to_owned(),
        title: "S14 Cleanroom Gate & Sanitize".to_owned(),
        room: RoomRect {
            width: 7,
            height: 5,
        },
        worker: worker(1, GridPos { x: 1, y: 2 }),
        extra_workers: Vec::new(),
        station: station(1, GridPos { x: 3, y: 1 }, GridPos { x: 3, y: 2 }),
        extra_stations: Vec::new(),
        obstacles: (0..5).map(|y| GridPos { x: 4, y }).collect(),
        doors: Vec::new(),
        room_zones: vec![RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(1),
            name: "GradeB".to_owned(),
            seed_pos: GridPos { x: 1, y: 1 },
            kind: RoomZoneKind::CleanroomGradeB,
            initial_cleanliness_permille: 820,
            min_cleanliness_permille: Some(800),
            shed_per_tick_permille: Some(20),
        }],
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![process_node(1, 1, 2, 100), process_node(2, 1, 1, 50)],
            edges: Vec::new(),
        }),
        dispatch_policy: Default::default(),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        ..Default::default()
    }
}

#[test]
fn s14_02_cleanliness_shedding_blocks_grade_b_process_until_room_sanitize_completes() {
    let mut world = World::new(cleanroom_block_scenario()).unwrap();
    let _ = world.advance_to(SimTick(6)).unwrap();
    let v = world.view();
    assert!(matches!(
        v.tasks.iter().find(|t| t.id == TaskId(1)).unwrap().status,
        TaskStatus::Completed { .. }
    ));
    assert_eq!(v.rooms[0].cleanliness_permille, 780);
    assert!(v.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::RoomCleanlinessTooLow {
                    room_id: RoomId(1),
                    current_permille: 780,
                    required_permille: 800,
                }
            )
    }));
    let out = world.apply_command(Command::EnqueueRoomSanitize {
        room_id: RoomId(1),
        duration_ticks: Some(2),
        assigned_worker: None,
    });
    assert!(matches!(out, CommandOutcome::TaskEnqueued { .. }));
    let _ = world.advance_to(SimTick(20)).unwrap();
    let v_after = world.view();
    // Sanitize restored cleanliness to 1000‰, then Task 2 (1 tick process, 20‰ shed) ran to 980‰.
    assert_eq!(v_after.rooms[0].cleanliness_permille, 980);
    assert!(matches!(
        v_after
            .tasks
            .iter()
            .find(|t| t.id == TaskId(2))
            .unwrap()
            .status,
        TaskStatus::Completed { .. }
    ));
}

#[test]
fn s14_03_enclosed_room_flood_fill_and_breach_detection_counterexamples() {
    // (a) Remove a partition wall cell without placing a door -> RM1 & RM2 merge => error.
    let mut sc_leak = two_room_airlock_scenario(3, false);
    sc_leak.obstacles.push(GridPos { x: 4, y: 2 });
    sc_leak.obstacles.retain(|&p| p != (GridPos { x: 4, y: 2 }));
    sc_leak.obstacles.retain(|&p| p != (GridPos { x: 4, y: 0 }));
    assert!(matches!(
        World::new(sc_leak),
        Err(ScenarioError::DuplicateRoomZoneSeed { .. })
    ));

    // (b) Door overlapping an obstacle is rejected.
    let mut sc_bad_door = two_room_airlock_scenario(3, false);
    sc_bad_door.doors[0].pos = GridPos { x: 4, y: 0 };
    assert!(matches!(
        World::new(sc_bad_door),
        Err(ScenarioError::DoorOverlap { .. })
    ));

    // (c) Flagship 4-room map yields exact disjoint interiors covering stations & storages.
    let flagship = World::new(ScenarioDef::s14_cleanroom_airlock_lab_default()).unwrap();
    let fv = flagship.view();
    assert_eq!(fv.rooms.len(), 4);
    assert_eq!(fv.doors.len(), 3);
    let mut all_cells = std::collections::BTreeSet::new();
    for rm in &fv.rooms {
        assert_eq!(rm.cell_count as usize, rm.cells.len());
        for &c in &rm.cells {
            assert!(all_cells.insert((c.x, c.y)), "duplicate cell {c:?}");
        }
    }
    assert!(fv.rooms[0].cells.contains(&GridPos { x: 2, y: 1 }));
    assert!(fv.rooms[1].cells.contains(&GridPos { x: 8, y: 2 }));
    assert!(fv.rooms[2].cells.contains(&GridPos { x: 1, y: 8 }));
    assert!(fv.rooms[3].cells.contains(&GridPos { x: 9, y: 7 }));
}

#[test]
fn s14_04_mid_airlock_and_dirty_room_snapshot_v3_roundtrip_and_tamper_reject() {
    let mut world = World::new(two_room_airlock_scenario(3, false)).unwrap();
    world.advance_to(SimTick(4)).unwrap();
    let mid = world.view();
    assert_eq!(mid.worker.pos, GridPos { x: 4, y: 1 });
    assert_eq!(mid.worker.airlock_ticks_left, 1);

    let snap = world.save_snapshot_json().unwrap();
    let mut restored = World::load_snapshot_json(&snap).unwrap();
    assert_eq!(world.state_digest(), restored.state_digest());
    for _ in 0..8 {
        world.step_tick();
        restored.step_tick();
        assert_eq!(world.state_digest(), restored.state_digest());
    }

    // Tamper cleanliness > 1000 in flagship snapshot and assert rejection.
    let mut f_world = World::new(ScenarioDef::s14_cleanroom_airlock_lab_default()).unwrap();
    f_world.advance_to(SimTick(5)).unwrap();
    let f_snap = f_world.save_snapshot_json().unwrap();
    let mut val: serde_json::Value = serde_json::from_str(&f_snap).unwrap();
    val["world"]["environment"]["rooms"][0]["cleanliness_permille"] = serde_json::json!(1500);
    let tampered = serde_json::to_string(&val).unwrap();
    assert!(World::load_snapshot_json(&tampered).is_err());
}

#[test]
fn s14_05_flagship_s14_json_parity_replay_and_golden_invariance() {
    let scenario_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/s14_cleanroom_airlock_lab.json");
    let expected = ScenarioDef::s14_cleanroom_airlock_lab_default();
    if std::env::var("PD_BLESS_S14_SCENARIO").as_deref() == Ok("1") {
        let mut json = serde_json::to_string_pretty(&expected).expect("serialize s14");
        json.push('\n');
        fs::write(&scenario_path, json).expect("write s14 scenario json");
    }
    let raw = fs::read_to_string(&scenario_path).expect("read s14_cleanroom_airlock_lab.json");
    let loaded: ScenarioDef = serde_json::from_str(&raw).expect("parse s14 json");
    assert_eq!(loaded, expected);

    let mut w1 = World::new(loaded.clone()).unwrap();
    let mut w2 = World::new(loaded).unwrap();
    let mut airlock_dwell_ticks = Vec::new();
    for t in 1..=55 {
        w1.step_tick();
        w2.step_tick();
        assert_eq!(w1.state_digest(), w2.state_digest());
        let v = w1.view();
        if v.workers
            .iter()
            .any(|w| w.airlock_ticks_left > 0 && w.pos == (GridPos { x: 6, y: 3 }))
        {
            airlock_dwell_ticks.push(t);
        }
    }
    assert!(
        !airlock_dwell_ticks.is_empty(),
        "expected worker crossing DR1 airlock (6,3)"
    );
    let fin = w1.view();
    assert_eq!(fin.tasks.len(), 7);
    for t in &fin.tasks {
        assert!(
            matches!(t.status, TaskStatus::Completed { .. }),
            "expected {} completed, got {:?}",
            t.id,
            t.status
        );
    }
    assert!(fin.rooms[0].cleanliness_permille >= fin.rooms[0].min_cleanliness_permille);
}
