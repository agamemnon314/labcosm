use sim_core::{
    AtomicTaskSpec, ContainerKind, CostSpec, EquipmentArchetype, FacilitySpec, FacilityTarget,
    FootprintSize, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec, RoomRect,
    SCENARIO_SCHEMA_S13, SNAPSHOT_SCHEMA_V8, ScenarioDef, ScenarioError, SimTick, SkillMask,
    StationBatchSpec, StationDef, StationId, StorageCondition, StorageSlotDef, StorageSlotId,
    TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef, TaskStatus, TimeSpec, WorkerDef, WorkerId,
    WorkerRole, World,
};
use std::fs;
use std::path::PathBuf;

fn make_worker(id: u32, pos: GridPos, role: WorkerRole) -> WorkerDef {
    WorkerDef {
        training: Default::default(),
        id: WorkerId(id),
        name: format!("W{id}"),
        role,
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    }
}

fn make_multicell_station(
    id: u32,
    archetype: EquipmentArchetype,
    footprint_pos: GridPos,
    footprint_size: FootprintSize,
    interaction_pos: GridPos,
    extra_interaction_pos: Vec<GridPos>,
) -> StationDef {
    StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(id),
        name: format!("ST{id}"),
        archetype,
        footprint_pos,
        footprint_size,
        interaction_pos,
        extra_interaction_pos,
        default_check_duration_ticks: 3,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    }
}

fn make_station_task(
    id: u64,
    station_id: u32,
    worker_count: u8,
    work_ticks: u64,
    priority: i32,
) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Task-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(station_id),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count,
                required_skills: SkillMask::ALL,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks,
                auto_ticks: 0,
                unload_ticks: 1,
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

fn base_s13_scenario(
    id: &str,
    room: RoomRect,
    workers: Vec<WorkerDef>,
    stations: Vec<StationDef>,
    obstacles: Vec<GridPos>,
    nodes: Vec<TaskNodeDef>,
) -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S13.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room,
        worker: workers[0].clone(),
        extra_workers: workers[1..].to_vec(),
        station: stations[0].clone(),
        extra_stations: stations[1..].to_vec(),
        obstacles,
        task_graph: Some(TaskGraphDef {
            nodes,
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    }
}

#[test]
fn s13_01_multicell_footprint_blocks_interior_and_detours_astar() {
    let st = make_multicell_station(
        1,
        EquipmentArchetype::Bioreactor,
        GridPos { x: 3, y: 2 },
        FootprintSize::new(2, 2),
        GridPos { x: 5, y: 2 },
        Vec::new(),
    );
    let sc = base_s13_scenario(
        "s13_01",
        RoomRect {
            width: 10,
            height: 6,
        },
        vec![make_worker(
            1,
            GridPos { x: 2, y: 2 },
            WorkerRole::ProcessEngineer,
        )],
        vec![st],
        Vec::new(),
        vec![make_station_task(1, 1, 1, 3, 10)],
    );
    let mut world = World::new(sc).expect("valid s13_01");
    let v0 = world.view();
    assert_eq!(v0.station.archetype, EquipmentArchetype::Bioreactor);
    assert_eq!(v0.station.footprint_size, FootprintSize::new(2, 2));
    assert!(v0.station.contains_footprint_cell(GridPos { x: 4, y: 3 }));
    assert!(!v0.station.contains_footprint_cell(GridPos { x: 5, y: 2 }));
    assert_eq!(v0.worker.role, WorkerRole::ProcessEngineer);

    // Direct horizontal path (2,2)->(3,2)->(4,2)->(5,2) is 3 steps and blocked by 2x2 footprint;
    // shortest detour above (2,2)->(2,1)->(3,1)->(4,1)->(5,1)->(5,2) is 5 steps.
    assert_eq!(v0.worker.path_remaining.len(), 5);
    world.advance_to(SimTick(5)).expect("arrive at t=5");
    assert_eq!(world.view().worker.pos, GridPos { x: 5, y: 2 });
    world.advance_to(SimTick(8)).expect("complete at t=8");
    let end = world.view();
    assert_eq!(end.completions.len(), 1);
    assert_eq!(end.completions[0].walk_ticks, 5);
    assert_eq!(end.completions[0].completed_tick, SimTick(8));
}

#[test]
fn s13_02_dual_interaction_spots_coop_distinct_cells_and_barrier() {
    let st = make_multicell_station(
        1,
        EquipmentArchetype::Bioreactor,
        GridPos { x: 3, y: 2 },
        FootprintSize::new(2, 2),
        GridPos { x: 3, y: 4 },
        vec![GridPos { x: 4, y: 4 }],
    );
    let sc = base_s13_scenario(
        "s13_02",
        RoomRect {
            width: 10,
            height: 7,
        },
        vec![
            make_worker(1, GridPos { x: 3, y: 5 }, WorkerRole::ProcessEngineer),
            make_worker(
                2,
                GridPos { x: 7, y: 4 },
                WorkerRole::PurificationSpecialist,
            ),
        ],
        vec![st],
        Vec::new(),
        vec![make_station_task(1, 1, 2, 4, 20)],
    );
    let mut world = World::new(sc).expect("valid s13_02");
    world.advance_to(SimTick(1)).expect("t=1");
    let v1 = world.view();
    assert_eq!(v1.workers[0].pos, GridPos { x: 3, y: 4 });
    assert_eq!(v1.workers[1].pos, GridPos { x: 6, y: 4 });
    assert_eq!(v1.workers[0].ticks_remaining, 4);

    world.advance_to(SimTick(3)).expect("t=3");
    let v3 = world.view();
    assert_eq!(v3.workers[0].pos, GridPos { x: 3, y: 4 });
    assert_eq!(v3.workers[1].pos, GridPos { x: 4, y: 4 });

    world.advance_to(SimTick(7)).expect("t=7");
    let v7 = world.view();
    assert!(matches!(
        v7.tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(7),
            ..
        }
    ));
    assert!(v7.reservations.is_empty());
    assert_eq!(v7.workers[0].pos, GridPos { x: 3, y: 4 });
    assert_eq!(v7.workers[1].pos, GridPos { x: 4, y: 4 });
}

#[test]
fn s13_03_unreachable_secondary_interaction_spot_prevents_partial_coop_claim() {
    let st = make_multicell_station(
        1,
        EquipmentArchetype::Bioreactor,
        GridPos { x: 3, y: 2 },
        FootprintSize::new(2, 2),
        GridPos { x: 3, y: 4 },
        vec![GridPos { x: 5, y: 2 }],
    );
    // Wall off secondary port (5,2): (4,2) is footprint; (5,1), (6,2), (5,3) are obstacles.
    let obstacles = vec![
        GridPos { x: 5, y: 1 },
        GridPos { x: 6, y: 2 },
        GridPos { x: 5, y: 3 },
    ];
    let sc = base_s13_scenario(
        "s13_03",
        RoomRect {
            width: 10,
            height: 7,
        },
        vec![
            make_worker(1, GridPos { x: 2, y: 4 }, WorkerRole::ProcessEngineer),
            make_worker(2, GridPos { x: 3, y: 5 }, WorkerRole::LabTechnician),
        ],
        vec![st],
        obstacles,
        vec![
            make_station_task(1, 1, 2, 3, 100),
            make_station_task(2, 1, 1, 2, 10),
        ],
    );
    let mut world = World::new(sc).expect("valid s13_03");
    let v0 = world.view();
    assert!(matches!(v0.tasks[0].status, TaskStatus::Pending));

    world.advance_to(SimTick(5)).expect("single task completes");
    let v5 = world.view();
    assert!(matches!(v5.tasks[0].status, TaskStatus::Pending));
    assert!(matches!(v5.tasks[1].status, TaskStatus::Completed { .. }));
    assert!(
        v5.task_blocks.iter().any(|b| {
            b.task_id == TaskId(1) && matches!(b.reason, TaskBlockReason::Unreachable)
        })
    );
}

#[test]
fn s13_04a_validation_rejects_multicell_overlaps_and_bad_sizes() {
    let bad_size = base_s13_scenario(
        "bad-size",
        RoomRect {
            width: 8,
            height: 6,
        },
        vec![make_worker(
            1,
            GridPos { x: 1, y: 1 },
            WorkerRole::Generalist,
        )],
        vec![make_multicell_station(
            1,
            EquipmentArchetype::Bioreactor,
            GridPos { x: 3, y: 2 },
            FootprintSize::new(0, 2),
            GridPos { x: 3, y: 4 },
            Vec::new(),
        )],
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(
        bad_size.validate(),
        Err(ScenarioError::InvalidFootprintSize { .. })
    ));

    let overlap_stations = base_s13_scenario(
        "overlap-stations",
        RoomRect {
            width: 10,
            height: 7,
        },
        vec![make_worker(
            1,
            GridPos { x: 1, y: 1 },
            WorkerRole::Generalist,
        )],
        vec![
            make_multicell_station(
                1,
                EquipmentArchetype::Bioreactor,
                GridPos { x: 3, y: 2 },
                FootprintSize::new(2, 2),
                GridPos { x: 3, y: 4 },
                Vec::new(),
            ),
            make_multicell_station(
                2,
                EquipmentArchetype::ChromatographySkid,
                GridPos { x: 4, y: 3 },
                FootprintSize::new(2, 1),
                GridPos { x: 5, y: 4 },
                Vec::new(),
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(
        overlap_stations.validate(),
        Err(ScenarioError::StationFootprintOverlap { .. })
    ));

    let extra_spot_hits_station2 = base_s13_scenario(
        "extra-spot-overlap",
        RoomRect {
            width: 10,
            height: 7,
        },
        vec![make_worker(
            1,
            GridPos { x: 1, y: 1 },
            WorkerRole::Generalist,
        )],
        vec![
            make_multicell_station(
                1,
                EquipmentArchetype::Bioreactor,
                GridPos { x: 2, y: 2 },
                FootprintSize::new(2, 2),
                GridPos { x: 2, y: 4 },
                vec![GridPos { x: 5, y: 2 }],
            ),
            make_multicell_station(
                2,
                EquipmentArchetype::ChromatographySkid,
                GridPos { x: 4, y: 2 },
                FootprintSize::new(2, 1),
                GridPos { x: 4, y: 3 },
                Vec::new(),
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(
        extra_spot_hits_station2.validate(),
        Err(ScenarioError::StationAndInteractionOverlap { .. })
    ));
}

#[test]
fn s13_04b_validation_rejects_duplicate_spots_slot_overlap_and_bad_snapshot() {
    let dup_spot = base_s13_scenario(
        "dup-spot",
        RoomRect {
            width: 8,
            height: 6,
        },
        vec![make_worker(
            1,
            GridPos { x: 1, y: 1 },
            WorkerRole::Generalist,
        )],
        vec![make_multicell_station(
            1,
            EquipmentArchetype::Bioreactor,
            GridPos { x: 3, y: 2 },
            FootprintSize::new(2, 2),
            GridPos { x: 3, y: 4 },
            vec![GridPos { x: 3, y: 4 }],
        )],
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(
        dup_spot.validate(),
        Err(ScenarioError::DuplicateInteractionSpot { .. })
    ));

    let mut slot_on_cell = base_s13_scenario(
        "slot-on-nonanchor",
        RoomRect {
            width: 8,
            height: 6,
        },
        vec![make_worker(
            1,
            GridPos { x: 1, y: 1 },
            WorkerRole::Generalist,
        )],
        vec![make_multicell_station(
            1,
            EquipmentArchetype::Bioreactor,
            GridPos { x: 3, y: 2 },
            FootprintSize::new(2, 2),
            GridPos { x: 3, y: 4 },
            Vec::new(),
        )],
        Vec::new(),
        Vec::new(),
    );
    slot_on_cell.storage_slots.push(StorageSlotDef {
        room_supplied: false,
        transfer_ticks: 1,
        id: StorageSlotId(1),
        name: "BadSlot".to_owned(),
        pos: GridPos { x: 4, y: 3 },
        interaction_pos: GridPos { x: 5, y: 3 },
        storage_condition: StorageCondition::Ambient,
    });
    assert!(matches!(
        slot_on_cell.validate(),
        Err(ScenarioError::EntityOnObstacle { .. })
    ));

    // Tampered snapshot with width=0 must be rejected.
    let valid_world = World::new(ScenarioDef::s13_multicell_bioreactor_lab_default()).unwrap();
    let snap = valid_world.save_snapshot_json().unwrap();
    let tampered = snap.replacen(r#""width": 2,"#, r#""width": 0,"#, 1);
    assert_ne!(snap, tampered);
    assert!(World::load_snapshot_json(&tampered).is_err());
}

#[test]
fn s13_05_flagship_snapshot_replay_and_json_parity() {
    let json_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/s13_multicell_bioreactor_lab.json");
    let raw = fs::read_to_string(&json_path).expect("read s13 flagship json");
    let from_json: ScenarioDef = serde_json::from_str(&raw).expect("parse s13 flagship json");
    assert_eq!(
        from_json,
        ScenarioDef::s13_multicell_bioreactor_lab_default()
    );

    let mut continuous = World::new(from_json.clone()).expect("valid s13 world");
    let v0 = continuous.view();
    assert_eq!(v0.stations[0].archetype, EquipmentArchetype::Bioreactor);
    assert_eq!(v0.stations[0].footprint_size, FootprintSize::new(2, 2));
    assert_eq!(
        v0.stations[1].archetype,
        EquipmentArchetype::ChromatographySkid
    );
    assert_eq!(v0.stations[1].footprint_size, FootprintSize::new(2, 1));
    assert_eq!(v0.samples[0].container, ContainerKind::WellPlate96);
    assert_eq!(v0.samples[0].storage_condition, StorageCondition::Cold4C);

    continuous.advance_to(SimTick(3)).expect("t=3");
    let snap_t3 = continuous.save_snapshot_json().expect("save t=3");
    assert!(snap_t3.contains(SNAPSHOT_SCHEMA_V8));
    let mut restored_t3 = World::load_snapshot_json(&snap_t3).expect("load t=3");

    continuous.advance_to(SimTick(80)).expect("end t=80");
    restored_t3.advance_to(SimTick(80)).expect("restored t=80");

    let vc = continuous.view();
    assert!(
        vc.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
    );
    assert_eq!(vc.reagent_catalog[0].in_stock, 4);
    assert_eq!(vc.reagent_catalog[0].total_consumed, 2);
    assert_eq!(vc.reagent_catalog[1].in_stock, 3);
    assert_eq!(vc.reagent_catalog[1].total_consumed, 1);
    assert_eq!(continuous.state_digest(), restored_t3.state_digest());

    let replayed =
        World::replay(from_json, continuous.command_log(), SimTick(80)).expect("replay s13");
    assert_eq!(replayed.state_digest(), continuous.state_digest());
}
