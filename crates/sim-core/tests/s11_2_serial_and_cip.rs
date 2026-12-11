use sim_core::{
    AtomicTaskSpec, AvailabilityMode, BatchDemand, BatchProcessMode, Command, CostSpec,
    FacilityRole, FacilitySpec, FacilityTarget, FamilyId, GridPos, InterruptPolicy, MachineState,
    MaterialSpec, PersonnelSpec, RoomRect, SCENARIO_SCHEMA_S11, SampleDef, SampleFlowSpec,
    SampleId, ScenarioDef, SimTick, SkillMask, StationBatchSpec, StationDef, StationHoldPolicy,
    StationId, StorageSlotDef, StorageSlotId, TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef,
    TaskNodeView, TaskStatus, TimeSpec, WorkerDef, WorkerId, World, WorldView,
};

fn atomic_status(view: &WorldView, tid: u64) -> TaskStatus {
    view.task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic { id, status, .. } if id.0 == tid => Some(status.clone()),
            _ => None,
        })
        .expect("expected atomic node")
}

fn batch_base_scenario(
    id: &str,
    workers: Vec<WorkerDef>,
    stations: Vec<StationDef>,
    slots: Vec<StorageSlotDef>,
    samples: Vec<SampleDef>,
    graph: TaskGraphDef,
) -> ScenarioDef {
    let mut st_it = stations.into_iter();
    let station = st_it.next().unwrap();
    let extra_stations = st_it.collect();
    let mut w_it = workers.into_iter();
    let worker = w_it.next().unwrap();
    let extra_workers = w_it.collect();
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 8,
            height: 6,
        },
        worker,
        extra_workers,
        station,
        extra_stations,
        obstacles: Vec::new(),
        storage_slots: slots,
        samples,
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(graph),
        ..ScenarioDef::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn batch_task(
    id: u64,
    station_id: u32,
    family_id: Option<u32>,
    role: FacilityRole,
    work_ticks: u64,
    auto_ticks: u64,
    release_tick: u64,
    sample_flow: SampleFlowSpec,
) -> TaskNodeDef {
    let hold_policy = match sample_flow {
        SampleFlowSpec::Single { .. } => StationHoldPolicy::HoldUntilOutputCleared,
        SampleFlowSpec::None => StationHoldPolicy::ReleaseOnEnd,
    };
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
                hold_policy,
                family_id: family_id.map(FamilyId),
                role,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec {
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow,
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks,
                auto_ticks,
                unload_ticks: 1,
                release_tick: SimTick(release_tick),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec::default(),
        }),
    }
}

fn build_serial_test_world(avail: AvailabilityMode) -> World {
    let workers = vec![
        WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 3, y: 2 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        WorkerDef {
            id: WorkerId(2),
            name: "W2".to_owned(),
            pos: GridPos { x: 5, y: 2 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
    ];
    let stations = vec![
        StationDef {
            id: StationId(1),
            name: "HPLC".to_owned(),
            footprint_pos: GridPos { x: 3, y: 1 },
            interaction_pos: GridPos { x: 3, y: 2 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 3,
            batch_spec: StationBatchSpec {
                mode: BatchProcessMode::SerialBatch {
                    availability: avail,
                },
                capacity_units: 4,
                max_cycles_before_cip: 0,
                family_setup_ticks: 3,
            },
            ..StationDef::default()
        },
        StationDef {
            id: StationId(2),
            name: "Collector".to_owned(),
            footprint_pos: GridPos { x: 5, y: 1 },
            interaction_pos: GridPos { x: 5, y: 2 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 2,
            ..StationDef::default()
        },
    ];
    let slots = vec![
        StorageSlotDef {
            id: StorageSlotId(1),
            name: "S1".to_owned(),
            pos: GridPos { x: 3, y: 3 },
            interaction_pos: GridPos { x: 3, y: 2 },
            ..StorageSlotDef::default()
        },
        StorageSlotDef {
            id: StorageSlotId(2),
            name: "S2".to_owned(),
            pos: GridPos { x: 3, y: 4 },
            interaction_pos: GridPos { x: 3, y: 2 },
            ..StorageSlotDef::default()
        },
    ];
    let samples = vec![
        SampleDef {
            id: SampleId(1),
            name: "SMP1".to_owned(),
            home_slot: StorageSlotId(1),
            ..SampleDef::default()
        },
        SampleDef {
            id: SampleId(2),
            name: "SMP2".to_owned(),
            home_slot: StorageSlotId(2),
            ..SampleDef::default()
        },
    ];
    let graph = TaskGraphDef {
        nodes: vec![
            batch_task(
                1,
                1,
                Some(1),
                FacilityRole::Process,
                1,
                2,
                0,
                SampleFlowSpec::Single {
                    sample_id: SampleId(1),
                    source_station: None,
                    followup: None,
                },
            ),
            batch_task(
                2,
                1,
                Some(1),
                FacilityRole::Process,
                1,
                3,
                0,
                SampleFlowSpec::Single {
                    sample_id: SampleId(2),
                    source_station: None,
                    followup: None,
                },
            ),
            batch_task(
                3,
                1,
                Some(1),
                FacilityRole::Process,
                1,
                2,
                12,
                SampleFlowSpec::None,
            ),
        ],
        edges: Vec::new(),
    };
    World::new(batch_base_scenario(
        "sbatch_mode",
        workers,
        stations,
        slots,
        samples,
        graph,
    ))
    .unwrap()
}

#[test]
fn s11_2_03_sbatch_item_vs_batch_availability_and_shared_family_setup() {
    let mut w_item = build_serial_test_world(AvailabilityMode::ItemAvailability);
    w_item.advance_to(SimTick(6)).unwrap();
    let v6_item = w_item.view();
    assert!(v6_item.station.output_samples.contains(&SampleId(1)));
    assert!(matches!(
        atomic_status(&v6_item, 1),
        TaskStatus::AwaitingUnload {
            ready_tick: SimTick(6),
            ..
        } | TaskStatus::InProgress { .. }
    ));
    assert!(matches!(
        atomic_status(&v6_item, 2),
        TaskStatus::AutonomousRunning { .. }
    ));

    let mut w_batch = build_serial_test_world(AvailabilityMode::BatchAvailability);
    w_batch.advance_to(SimTick(6)).unwrap();
    let v6_batch = w_batch.view();
    assert!(matches!(
        atomic_status(&v6_batch, 1),
        TaskStatus::AutonomousRunning { .. }
    ));
    assert!(v6_batch.station.output_samples.is_empty());

    w_batch.advance_to(SimTick(9)).unwrap();
    let v9_batch = w_batch.view();
    assert!(v9_batch.station.output_samples.contains(&SampleId(1)));
    assert!(v9_batch.station.output_samples.contains(&SampleId(2)));

    // ItemAvailability T3 skips family_setup_ticks=3 (1 setup + 2 auto = 3t from t=12 -> t=15)
    w_item.advance_to(SimTick(15)).unwrap();
    assert!(matches!(
        atomic_status(&w_item.view(), 3),
        TaskStatus::Completed {
            completed_tick: SimTick(15),
            ..
        }
    ));
}

#[test]
fn s11_2_04_max_cycles_cip_and_cross_family_changeover() {
    let worker = WorkerDef {
        id: WorkerId(1),
        name: "W1".to_owned(),
        pos: GridPos { x: 3, y: 2 },
        skills: SkillMask::ALL,
        ..WorkerDef::default()
    };
    let station = StationDef {
        id: StationId(1),
        name: "Column".to_owned(),
        footprint_pos: GridPos { x: 3, y: 1 },
        interaction_pos: GridPos { x: 3, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::Single,
            capacity_units: 1,
            max_cycles_before_cip: 2,
            family_setup_ticks: 0,
        },
        ..StationDef::default()
    };
    let graph = TaskGraphDef {
        nodes: vec![
            batch_task(
                1,
                1,
                Some(1),
                FacilityRole::Process,
                2,
                0,
                0,
                SampleFlowSpec::None,
            ),
            batch_task(
                2,
                1,
                Some(2),
                FacilityRole::Process,
                2,
                0,
                0,
                SampleFlowSpec::None,
            ),
        ],
        edges: Vec::new(),
    };
    let mut w = World::new(batch_base_scenario(
        "cip_changeover",
        vec![worker],
        vec![station],
        Vec::new(),
        Vec::new(),
        graph,
    ))
    .unwrap();
    w.advance_to(SimTick(2)).unwrap();
    let v2 = w.view();
    assert!(matches!(
        v2.station.machine_state,
        MachineState::Configured {
            family_id: FamilyId(1),
            cycles_used: 1,
            max_cycles: 2
        }
    ));
    assert!(v2.task_blocks.iter().any(|b| matches!(
        b.reason,
        TaskBlockReason::MachineNeedsChangeover {
            current_family: FamilyId(1),
            required_family: FamilyId(2),
            ..
        }
    )));

    w.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![
                batch_task(
                    10,
                    1,
                    Some(1),
                    FacilityRole::Process,
                    2,
                    0,
                    0,
                    SampleFlowSpec::None,
                ),
                batch_task(
                    11,
                    1,
                    Some(1),
                    FacilityRole::Process,
                    2,
                    0,
                    5,
                    SampleFlowSpec::None,
                ),
            ],
            edges: Vec::new(),
        },
    });
    w.advance_to(SimTick(5)).unwrap();
    let v5 = w.view();
    assert!(matches!(
        v5.station.machine_state,
        MachineState::DirtyNeedsCip {
            last_family: FamilyId(1),
            cycles_used: 2
        }
    ));

    let cip_out = w.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![batch_task(
                12,
                1,
                None,
                FacilityRole::CleanInPlace,
                2,
                0,
                0,
                SampleFlowSpec::None,
            )],
            edges: Vec::new(),
        },
    });
    let cip_tid = match cip_out {
        sim_core::CommandOutcome::TaskGraphEnqueued { task_ids, .. } => task_ids[0].0,
        other => panic!("unexpected enqueue outcome: {other:?}"),
    };
    w.advance_to(SimTick(7)).unwrap();
    assert!(matches!(
        atomic_status(&w.view(), cip_tid),
        TaskStatus::Completed { .. }
    ));
    w.advance_to(SimTick(9)).unwrap();
    assert_eq!(w.view().completed_count, 4);

    w.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![batch_task(
                13,
                1,
                None,
                FacilityRole::CleanInPlace,
                2,
                0,
                0,
                SampleFlowSpec::None,
            )],
            edges: Vec::new(),
        },
    });
    w.advance_to(SimTick(15)).unwrap();
    assert_eq!(w.view().completed_count, 6);
}
