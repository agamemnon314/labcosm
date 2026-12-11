use sim_core::{
    AtomicTaskSpec, BatchDemand, BatchProcessMode, CostSpec, FacilityRole, FacilitySpec,
    FacilityTarget, FamilyId, GridPos, InterruptPolicy, MachineState, MaterialSpec, PersonnelSpec,
    RoomRect, SCENARIO_SCHEMA_S11, SNAPSHOT_SCHEMA_V8, SampleDef, SampleFlowSpec, SampleId,
    ScenarioDef, SimTick, SkillMask, SnapshotError, StationBatchSpec, StationDef,
    StationHoldPolicy, StationId, StorageSlotDef, StorageSlotId, TaskBlockReason, TaskGraphDef,
    TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec, WorkerDef, WorkerId, World, WorldView,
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
    batch: BatchDemand,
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
                batch,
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

#[test]
fn s11_2_01_pbatch_mbs_tw_partial_timeout_and_midrun_lock_and_sync_completion() {
    let worker = WorkerDef {
        id: WorkerId(1),
        name: "W1".to_owned(),
        pos: GridPos { x: 3, y: 2 },
        skills: SkillMask::ALL,
        ..WorkerDef::default()
    };
    let station = StationDef {
        id: StationId(1),
        name: "Centrifuge".to_owned(),
        footprint_pos: GridPos { x: 3, y: 1 },
        interaction_pos: GridPos { x: 3, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::ParallelBatch,
            capacity_units: 2,
            max_cycles_before_cip: 0,
            family_setup_ticks: 0,
        },
        ..StationDef::default()
    };
    verify_pbatch_timeout(&worker, &station);
    verify_pbatch_sync_and_lock(&worker, &station);
}

fn verify_pbatch_timeout(worker: &WorkerDef, station: &StationDef) {
    let slot = StorageSlotDef {
        id: StorageSlotId(1),
        name: "Slot1".to_owned(),
        pos: GridPos { x: 3, y: 3 },
        interaction_pos: GridPos { x: 3, y: 2 },
        ..StorageSlotDef::default()
    };
    let samples = vec![SampleDef {
        id: SampleId(1),
        name: "SMP1".to_owned(),
        home_slot: StorageSlotId(1),
        ..SampleDef::default()
    }];
    let graph = TaskGraphDef {
        nodes: vec![batch_task(
            1,
            1,
            Some(1),
            FacilityRole::Process,
            1,
            4,
            0,
            BatchDemand {
                units: 1,
                min_batch_units: 2,
                max_wait_ticks: Some(3),
            },
            SampleFlowSpec::Single {
                sample_id: SampleId(1),
                source_station: None,
                followup: None,
            },
        )],
        edges: Vec::new(),
    };
    let mut w = World::new(batch_base_scenario(
        "mbs_tw_timeout",
        vec![worker.clone()],
        vec![station.clone()],
        vec![slot],
        samples,
        graph,
    ))
    .unwrap();

    w.advance_to(SimTick(2)).unwrap();
    let v2 = w.view();
    assert!(matches!(atomic_status(&v2, 1), TaskStatus::Pending));
    assert!(v2.task_blocks.iter().any(|b| matches!(
        b.reason,
        TaskBlockReason::WaitingBatchFormation {
            ready_units: 1,
            min_units: 2,
            earliest_dispatch_tick: Some(SimTick(3)),
            ..
        }
    )));

    w.advance_to(SimTick(3)).unwrap();
    assert!(matches!(
        atomic_status(&w.view(), 1),
        TaskStatus::InProgress { .. }
    ));
    w.advance_to(SimTick(9)).unwrap();
    assert!(matches!(
        atomic_status(&w.view(), 1),
        TaskStatus::Completed {
            completed_tick: SimTick(9),
            ..
        }
    ));
}

fn verify_pbatch_sync_and_lock(worker: &WorkerDef, station: &StationDef) {
    let slots = vec![
        StorageSlotDef {
            id: StorageSlotId(1),
            name: "Slot1".to_owned(),
            pos: GridPos { x: 3, y: 3 },
            interaction_pos: GridPos { x: 3, y: 2 },
            ..StorageSlotDef::default()
        },
        StorageSlotDef {
            id: StorageSlotId(2),
            name: "Slot2".to_owned(),
            pos: GridPos { x: 3, y: 4 },
            interaction_pos: GridPos { x: 3, y: 2 },
            ..StorageSlotDef::default()
        },
        StorageSlotDef {
            id: StorageSlotId(3),
            name: "Slot3".to_owned(),
            pos: GridPos { x: 3, y: 5 },
            interaction_pos: GridPos { x: 3, y: 2 },
            ..StorageSlotDef::default()
        },
    ];
    let samples2 = vec![
        SampleDef {
            id: SampleId(1),
            name: "S1".to_owned(),
            home_slot: StorageSlotId(1),
            ..SampleDef::default()
        },
        SampleDef {
            id: SampleId(2),
            name: "S2".to_owned(),
            home_slot: StorageSlotId(2),
            ..SampleDef::default()
        },
        SampleDef {
            id: SampleId(3),
            name: "S3".to_owned(),
            home_slot: StorageSlotId(3),
            ..SampleDef::default()
        },
    ];
    let graph2 = TaskGraphDef {
        nodes: vec![
            batch_task(
                1,
                1,
                Some(1),
                FacilityRole::Process,
                1,
                3,
                0,
                BatchDemand {
                    units: 1,
                    min_batch_units: 2,
                    max_wait_ticks: None,
                },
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
                5,
                0,
                BatchDemand {
                    units: 1,
                    min_batch_units: 2,
                    max_wait_ticks: None,
                },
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
                2,
                BatchDemand {
                    units: 1,
                    min_batch_units: 1,
                    max_wait_ticks: None,
                },
                SampleFlowSpec::Single {
                    sample_id: SampleId(3),
                    source_station: None,
                    followup: None,
                },
            ),
        ],
        edges: Vec::new(),
    };
    let mut w2 = World::new(batch_base_scenario(
        "pbatch_sync",
        vec![worker.clone()],
        vec![station.clone()],
        slots,
        samples2,
        graph2,
    ))
    .unwrap();
    w2.advance_to(SimTick(4)).unwrap();
    let v4 = w2.view();
    assert!(matches!(
        atomic_status(&v4, 1),
        TaskStatus::AutonomousRunning { .. }
    ));
    assert!(matches!(
        atomic_status(&v4, 2),
        TaskStatus::AutonomousRunning { .. }
    ));
    assert!(matches!(atomic_status(&v4, 3), TaskStatus::Pending));
    assert!(v4.station.output_samples.is_empty());

    w2.advance_to(SimTick(6)).unwrap();
    let v6 = w2.view();
    assert!(v6.station.output_samples.contains(&SampleId(1)));
    assert!(v6.station.output_samples.contains(&SampleId(2)));
    assert!(matches!(atomic_status(&v6, 3), TaskStatus::Pending));

    w2.advance_to(SimTick(15)).unwrap();
    assert_eq!(w2.view().completed_count, 3);
}

#[test]
fn s11_2_02_incompatible_families_never_mix_in_pbatch() {
    let worker = WorkerDef {
        id: WorkerId(1),
        name: "W1".to_owned(),
        pos: GridPos { x: 3, y: 2 },
        skills: SkillMask::ALL,
        ..WorkerDef::default()
    };
    let station = StationDef {
        id: StationId(1),
        name: "Centrifuge".to_owned(),
        footprint_pos: GridPos { x: 3, y: 1 },
        interaction_pos: GridPos { x: 3, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::ParallelBatch,
            capacity_units: 2,
            max_cycles_before_cip: 0,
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
                1,
                3,
                0,
                BatchDemand {
                    units: 1,
                    min_batch_units: 2,
                    max_wait_ticks: None,
                },
                SampleFlowSpec::None,
            ),
            batch_task(
                2,
                1,
                Some(2),
                FacilityRole::Process,
                1,
                3,
                0,
                BatchDemand {
                    units: 1,
                    min_batch_units: 2,
                    max_wait_ticks: None,
                },
                SampleFlowSpec::None,
            ),
        ],
        edges: Vec::new(),
    };
    let mut w = World::new(batch_base_scenario(
        "incompatible_families",
        vec![worker],
        vec![station],
        Vec::new(),
        Vec::new(),
        graph,
    ))
    .unwrap();
    w.advance_to(SimTick(10)).unwrap();
    let v = w.view();
    assert!(matches!(atomic_status(&v, 1), TaskStatus::Pending));
    assert!(matches!(atomic_status(&v, 2), TaskStatus::Pending));
    assert!(v.station.active_batch.is_none());
    assert_eq!(v.task_blocks.len(), 2);
}

#[test]
fn s11_2_05_mid_batch_snapshot_v3_roundtrip_and_tamper_rejection() {
    let from_json: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/s11_2_batch_and_cip.json")).unwrap();
    assert_eq!(from_json, ScenarioDef::s11_2_batch_and_cip_default());

    let mut continuous = World::new(from_json).unwrap();
    continuous.advance_to(SimTick(19)).unwrap();
    assert!(continuous.view().station.active_batch.is_some());

    let snap = continuous.save_snapshot_json().unwrap();
    assert!(snap.contains(SNAPSHOT_SCHEMA_V8));

    let mut restored = World::load_snapshot_json(&snap).unwrap();
    continuous.advance_to(SimTick(90)).unwrap();
    restored.advance_to(SimTick(90)).unwrap();
    assert_eq!(continuous.state_digest(), restored.state_digest());
    assert_eq!(restored.view().completed_count, 5);
    assert!(matches!(
        restored.view().stations[1].machine_state,
        MachineState::CleanReady
    ));

    // Tampered snapshot exceeding station capacity_units must reject cleanly
    let s8 = World::new(ScenarioDef::s8_default()).unwrap();
    let s8_snap = s8.save_snapshot_json().unwrap();
    let mut tampered: serde_json::Value = serde_json::from_str(&s8_snap).unwrap();
    tampered["world"]["samples"] = serde_json::json!([
        {
            "id": 1, "name": "A", "home_slot": 1,
            "location": { "kind": "station_output", "station_id": 1 },
            "owner_task": null, "completed_stations": []
        },
        {
            "id": 2, "name": "B", "home_slot": 1,
            "location": { "kind": "station_output", "station_id": 1 },
            "owner_task": null, "completed_stations": []
        }
    ]);
    let mut live = s8.clone();
    let err = live
        .try_replace_from_snapshot_json(&serde_json::to_string(&tampered).unwrap())
        .unwrap_err();
    assert!(matches!(err, SnapshotError::InvalidState(_)));
    assert_eq!(live, s8);
}
