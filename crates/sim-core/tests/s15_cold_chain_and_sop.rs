use sim_core::{
    AtomicTaskSpec, BatchOrderDef, BatchOrderId, Command, CommandOutcome, CostSpec, DoorDef,
    DoorId, DoorKind, EquipmentArchetype, FacilityRole, FacilitySpec, FacilityTarget,
    FootprintSize, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec, PrecedenceEdge,
    PrecedenceKind, RejectReason, RoomId, RoomRect, RoomZoneDef, RoomZoneKind, SCENARIO_SCHEMA_S15,
    SampleDef, SampleFlowSpec, SampleId, SampleLocation, ScenarioDef, ScenarioError, SimTick,
    SkillMask, SopDef, SopEdgeDef, SopFacilityTarget, SopId, SopSampleMode, SopStepDef,
    StationBatchSpec, StationDef, StationHoldPolicy, StationId, StorageCondition, StorageSlotDef,
    StorageSlotId, TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef, TaskStatus, TimeSpec,
    WindowPolicy, WorkerDef, WorkerId, WorkerRole, World,
};
use std::{fs, path::PathBuf};
fn worker(id: u32, pos: GridPos) -> WorkerDef {
    WorkerDef {
        training: Default::default(),
        id: WorkerId(id),
        name: format!("W{id}"),
        role: WorkerRole::Generalist,
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    }
}
fn centrifuge(id: u32, pos: GridPos, spot: GridPos) -> StationDef {
    StationDef {
        equipment: sim_core::EquipmentCapabilities {
            chamber_condition: Some(StorageCondition::Cold4C),
            ..Default::default()
        },
        id: StationId(id),
        name: format!("CF{id}"),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: pos,
        footprint_size: FootprintSize::ONE,
        interaction_pos: spot,
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 3,
        ..Default::default()
    }
}
fn cold_sample(id: u32, slot: u32, cond: StorageCondition, limit: Option<u32>) -> SampleDef {
    SampleDef {
        quantity: None,
        id: SampleId(id),
        name: format!("SMP{id}"),
        home_slot: StorageSlotId(slot),
        container: sim_core::ContainerKind::CryoVial,
        storage_condition: cond,
        max_ambient_exposure_ticks: limit,
        container_protection: None,
    }
}
fn sample_task(
    id: u64,
    st_id: u32,
    smp_id: u32,
    src_st: Option<u32>,
    work_ticks: u64,
    auto_ticks: u64,
    release_tick: u64,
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
                role: FacilityRole::Process,
                target: FacilityTarget::Station {
                    station_id: StationId(st_id),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec {
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(smp_id),
                    source_station: src_st.map(StationId),
                    followup: None,
                },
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
fn cold_vs_frozen_scenario(
    cond: StorageCondition,
    slot_pos: GridPos,
    spot: GridPos,
) -> ScenarioDef {
    let obstacles = (0..5)
        .filter(|&y| y != 2)
        .map(|y| GridPos { x: 4, y })
        .collect();
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S15.to_owned(),
        id: "s15-01".to_owned(),
        title: "Cold vs Frozen".to_owned(),
        room: RoomRect {
            width: 9,
            height: 5,
        },
        worker: worker(1, GridPos { x: 1, y: 2 }),
        extra_workers: Vec::new(),
        station: centrifuge(1, GridPos { x: 7, y: 2 }, GridPos { x: 6, y: 2 }),
        extra_stations: Vec::new(),
        obstacles,
        doors: vec![DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(1),
            name: "DR1".to_owned(),
            pos: GridPos { x: 4, y: 2 },
            kind: DoorKind::StandardDoor,
            traversal_ticks: Some(1),
        }],
        room_zones: [
            (1, "Cold4C", 1, RoomZoneKind::ColdStorage4C),
            (2, "Lab", 6, RoomZoneKind::GeneralLab),
        ]
        .into_iter()
        .map(|(id, name, x, kind)| RoomZoneDef {
            id: RoomId(id),
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            name: name.to_owned(),
            seed_pos: GridPos { x, y: 1 },
            kind,
            initial_cleanliness_permille: 1000,
            min_cleanliness_permille: None,
            shed_per_tick_permille: None,
        })
        .collect(),
        storage_slots: vec![StorageSlotDef {
            room_supplied: false,
            transfer_ticks: 1,
            id: StorageSlotId(1),
            name: "Rack".to_owned(),
            pos: slot_pos,
            interaction_pos: spot,
            storage_condition: cond,
        }],
        samples: vec![cold_sample(1, 1, cond, Some(30))],
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![sample_task(1, 1, 1, None, 1, 3, 0)],
            edges: Vec::new(),
        }),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        dispatch_policy: Default::default(),
        ..Default::default()
    }
}
#[test]
fn s15_01_cold_room_vs_freezer_thermal_exposure_and_inside_station_protection() {
    let mut w_cold = World::new(cold_vs_frozen_scenario(
        StorageCondition::Cold4C,
        GridPos { x: 1, y: 4 },
        GridPos { x: 1, y: 3 },
    ))
    .unwrap();
    let mut w_froz = World::new(cold_vs_frozen_scenario(
        StorageCondition::FrozenMinus80,
        GridPos { x: 1, y: 4 },
        GridPos { x: 1, y: 3 },
    ))
    .unwrap();

    let mut cold_log = Vec::new();
    let mut froz_log = Vec::new();
    for t in 1..=20 {
        w_cold.step_tick();
        w_froz.step_tick();
        let sc = &w_cold.view().samples[0];
        let sf = &w_froz.view().samples[0];
        cold_log.push((t, sc.location, sc.ambient_exposure_ticks));
        froz_log.push((t, sf.location, sf.ambient_exposure_ticks));
    }

    assert_eq!(cold_log[2].2, 0);
    assert!(froz_log[2].2 > cold_log[2].2);

    // Only the declared chilled chamber protects the cold sample.
    let inside_cold: Vec<u32> = cold_log
        .iter()
        .filter(|(_, loc, _)| matches!(loc, SampleLocation::InsideStation { .. }))
        .map(|(_, _, e)| *e)
        .collect();
    assert!(inside_cold.len() >= 2);
    assert!(inside_cold.windows(2).all(|w| w[0] == w[1]));

    let fin_cold = w_cold.view().samples[0].ambient_exposure_ticks;
    let fin_froz = w_froz.view().samples[0].ambient_exposure_ticks;
    assert_eq!(
        w_cold.view().samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(w_cold.view().completed_count, 1);
    w_cold.advance_to(SimTick(25)).unwrap();
    assert_eq!(w_cold.view().samples[0].ambient_exposure_ticks, fin_cold);
    assert!(fin_froz > fin_cold);
}
#[test]
fn s15_02_thermal_compromise_blocks_downstream_claim_while_allowing_unload_and_cancel_recovery() {
    let sc = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S15.to_owned(),
        id: "s15-02".to_owned(),
        title: "Compromise & Unload".to_owned(),
        room: RoomRect {
            width: 7,
            height: 5,
        },
        worker: worker(1, GridPos { x: 1, y: 2 }),
        extra_workers: Vec::new(),
        station: centrifuge(1, GridPos { x: 3, y: 1 }, GridPos { x: 3, y: 2 }),
        extra_stations: vec![centrifuge(
            2,
            GridPos { x: 5, y: 1 },
            GridPos { x: 5, y: 2 },
        )],
        obstacles: Vec::new(),
        doors: Vec::new(),
        room_zones: Vec::new(),
        storage_slots: vec![StorageSlotDef {
            room_supplied: false,
            transfer_ticks: 1,
            id: StorageSlotId(1),
            name: "Freezer".to_owned(),
            pos: GridPos { x: 1, y: 3 },
            interaction_pos: GridPos { x: 1, y: 2 },
            storage_condition: StorageCondition::FrozenMinus80,
        }],
        samples: vec![cold_sample(1, 1, StorageCondition::FrozenMinus80, Some(4))],
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![
                sample_task(1, 1, 1, None, 1, 1, 0),
                sample_task(2, 2, 1, Some(1), 1, 1, 12),
            ],
            edges: vec![PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            }],
        }),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        dispatch_policy: Default::default(),
        ..Default::default()
    };

    let mut world = World::new(sc).unwrap();
    world.advance_to(SimTick(12)).unwrap();
    let v = world.view();
    assert!(v.samples[0].thermally_compromised);
    assert_eq!(
        v.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert!(v.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::SampleThermallyCompromised {
                    sample_id: SampleId(1),
                    ..
                }
            )
    }));

    // Cancelling blocked downstream Task 2 triggers SafeUnloadStrandedUpstream, returning SMP1 safely!
    let cancel_out = world.apply_command(Command::CancelTask { task_id: TaskId(2) });
    assert!(matches!(
        cancel_out,
        CommandOutcome::Cancelled { .. } | CommandOutcome::CancelRequested { .. }
    ));
    world.advance_to(SimTick(25)).unwrap();
    let after = world.view();
    assert_eq!(
        after.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert!(after.samples[0].thermally_compromised);
    assert!(!after.stations[0].is_busy);
}
fn minimal_sop_step(key: u32, target: SopFacilityTarget, sample_mode: SopSampleMode) -> SopStepDef {
    let has_sample = !matches!(sample_mode, SopSampleMode::None);
    SopStepDef {
        key,
        name: format!("Step-{key}"),
        role: FacilityRole::Process,
        target,
        family_id: None,
        personnel: PersonnelSpec::default(),
        sample_mode,
        consumes: Vec::new(),
        produces: Vec::new(),
        work_ticks: 1,
        auto_ticks: if has_sample { 2 } else { 0 },
        unload_ticks: if has_sample { 1 } else { 0 },
        hold_policy: StationHoldPolicy::ReleaseOnEnd,
        interrupt_policy: InterruptPolicy::NonPreemptive,
        cost: CostSpec::default(),
    }
}
fn sop_dual_centrifuge_scenario() -> ScenarioDef {
    let sop = SopDef {
        id: SopId(1),
        name: "Dual-CF SOP".to_owned(),
        sample_slots: 1,
        steps: vec![
            minimal_sop_step(
                1,
                SopFacilityTarget::Archetype {
                    archetype: EquipmentArchetype::Centrifuge,
                },
                SopSampleMode::FromStorage { sample_slot: 0 },
            ),
            minimal_sop_step(
                2,
                SopFacilityTarget::Stations {
                    station_ids: vec![StationId(3)],
                },
                SopSampleMode::None,
            ),
        ],
        edges: vec![SopEdgeDef {
            from_step: 1,
            to_step: 2,
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        }],
    };
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S15.to_owned(),
        id: "s15-03".to_owned(),
        title: "SOP Archetype Pooling".to_owned(),
        room: RoomRect {
            width: 8,
            height: 5,
        },
        worker: worker(1, GridPos { x: 1, y: 2 }),
        extra_workers: vec![worker(2, GridPos { x: 4, y: 2 })],
        station: centrifuge(1, GridPos { x: 2, y: 1 }, GridPos { x: 2, y: 2 }),
        extra_stations: vec![
            centrifuge(2, GridPos { x: 4, y: 1 }, GridPos { x: 4, y: 2 }),
            StationDef {
                physical_mode: None,
                required_skills: None,
                equipment: Default::default(),
                id: StationId(3),
                name: "Desk".to_owned(),
                archetype: EquipmentArchetype::ReportDesk,
                footprint_pos: GridPos { x: 6, y: 1 },
                footprint_size: FootprintSize::ONE,
                interaction_pos: GridPos { x: 6, y: 2 },
                extra_interaction_pos: Vec::new(),
                default_check_duration_ticks: 1,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 1,
                batch_spec: StationBatchSpec::default(),
            },
        ],
        obstacles: Vec::new(),
        doors: Vec::new(),
        room_zones: Vec::new(),
        storage_slots: vec![
            StorageSlotDef {
                room_supplied: false,
                transfer_ticks: 1,
                id: StorageSlotId(1),
                name: "S1".to_owned(),
                pos: GridPos { x: 1, y: 4 },
                interaction_pos: GridPos { x: 1, y: 3 },
                storage_condition: StorageCondition::Cold4C,
            },
            StorageSlotDef {
                room_supplied: false,
                transfer_ticks: 1,
                id: StorageSlotId(2),
                name: "S2".to_owned(),
                pos: GridPos { x: 3, y: 4 },
                interaction_pos: GridPos { x: 3, y: 3 },
                storage_condition: StorageCondition::Cold4C,
            },
        ],
        samples: vec![
            cold_sample(1, 1, StorageCondition::Cold4C, Some(50)),
            cold_sample(2, 2, StorageCondition::Cold4C, Some(50)),
        ],
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: None,
        sops: vec![sop],
        batch_orders: vec![
            BatchOrderDef {
                id: BatchOrderId(1),
                name: "Lot-1".to_owned(),
                sop_id: SopId(1),
                samples: vec![SampleId(1)],
                release_tick: SimTick(0),
                due_tick: None,
                priority_offset: 5,
            },
            BatchOrderDef {
                id: BatchOrderId(2),
                name: "Lot-2".to_owned(),
                sop_id: SopId(1),
                samples: vec![SampleId(2)],
                release_tick: SimTick(0),
                due_tick: None,
                priority_offset: 0,
            },
        ],
        dispatch_policy: Default::default(),
        institution: Default::default(),
        schedule_policy: Default::default(),
    }
}
#[test]
fn s15_03_sop_archetype_lowering_multi_order_instantiation_and_runtime_submit() {
    let sc = sop_dual_centrifuge_scenario();

    let mut bad_lim = sc.clone();
    bad_lim.samples[0].max_ambient_exposure_ticks = Some(0);
    assert!(matches!(
        World::new(bad_lim),
        Err(ScenarioError::InvalidAmbientExposure { .. })
    ));
    let mut bad_arch = sc.clone();
    bad_arch.sops[0].steps[1].target = SopFacilityTarget::Archetype {
        archetype: EquipmentArchetype::Bioreactor,
    };
    assert!(matches!(
        World::new(bad_arch),
        Err(ScenarioError::InvalidSopOrOrder { .. })
    ));

    let mut world = World::new(sc).unwrap();
    assert_eq!(world.view().batch_orders.len(), 2);
    assert_eq!(world.view().tasks.len(), 4);

    let rej_dup = world.apply_command(Command::SubmitBatchOrder {
        order: BatchOrderDef {
            id: BatchOrderId(1),
            name: "Dup".to_owned(),
            sop_id: SopId(1),
            samples: vec![SampleId(1)],
            release_tick: SimTick(0),
            due_tick: None,
            priority_offset: 0,
        },
    });
    assert!(matches!(
        rej_dup,
        CommandOutcome::Rejected {
            reason: RejectReason::DuplicateBatchOrder { .. }
        }
    ));
    let ok_dyn = world.apply_command(Command::SubmitBatchOrder {
        order: BatchOrderDef {
            id: BatchOrderId(3),
            name: "Lot-3".to_owned(),
            sop_id: SopId(1),
            samples: vec![SampleId(1)],
            release_tick: SimTick(14),
            due_tick: None,
            priority_offset: 0,
        },
    });
    assert!(matches!(ok_dyn, CommandOutcome::TaskGraphEnqueued { .. }));
    world.advance_to(SimTick(40)).unwrap();
    let fin = world.view();
    assert_eq!(fin.batch_orders.len(), 3);
    assert_eq!(fin.tasks.len(), 6);
    assert!(
        fin.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
    );
}
#[test]
fn s15_04_mid_exposure_and_dynamic_order_snapshot_v3_roundtrip_and_tamper_reject() {
    let mut world = World::new(ScenarioDef::s15_cold_chain_and_sop_lab_default()).unwrap();
    world.advance_to(SimTick(32)).unwrap();
    let mid = world.view();
    assert!(
        mid.samples
            .iter()
            .any(|s| s.ambient_exposure_ticks > 0 && !s.thermally_compromised)
    );
    let dyn_out = world.apply_command(Command::SubmitBatchOrder {
        order: BatchOrderDef {
            id: BatchOrderId(3),
            name: "LOT-2026C".to_owned(),
            sop_id: SopId(1),
            samples: vec![SampleId(1)],
            release_tick: SimTick(95),
            due_tick: None,
            priority_offset: 0,
        },
    });
    assert!(matches!(dyn_out, CommandOutcome::TaskGraphEnqueued { .. }));

    let snap = world.save_snapshot_json().unwrap();
    let mut restored = World::load_snapshot_json(&snap).unwrap();
    assert_eq!(world.state_digest(), restored.state_digest());
    for _ in 0..90 {
        world.step_tick();
        restored.step_tick();
        assert_eq!(world.state_digest(), restored.state_digest());
    }

    let mut val: serde_json::Value = serde_json::from_str(&snap).unwrap();
    val["world"]["samples"][0]["thermally_compromised"] = serde_json::json!(true);
    let tampered = serde_json::to_string(&val).unwrap();
    assert!(World::load_snapshot_json(&tampered).is_err());
}

#[test]
fn s15_05_flagship_s15_json_parity_replay_and_full_completion() {
    let scenario_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/s15_cold_chain_and_sop_lab.json");
    let expected = ScenarioDef::s15_cold_chain_and_sop_lab_default();
    if std::env::var("PD_BLESS_S15_SCENARIO").as_deref() == Ok("1") {
        let mut json = serde_json::to_string_pretty(&expected).expect("serialize s15");
        json.push('\n');
        fs::write(&scenario_path, json).expect("write s15 scenario json");
    }
    let raw = fs::read_to_string(&scenario_path).expect("read s15_cold_chain_and_sop_lab.json");
    let loaded: ScenarioDef = serde_json::from_str(&raw).expect("parse s15 json");
    assert_eq!(loaded, expected);
    assert!(loaded.task_graph.is_none());

    let mut w1 = World::new(loaded.clone()).unwrap();
    let mut w2 = World::new(loaded).unwrap();
    for _ in 1..=120 {
        w1.step_tick();
        w2.step_tick();
        assert_eq!(w1.state_digest(), w2.state_digest());
    }
    let fin = w1.view();
    assert_eq!(fin.sops.len(), 1);
    assert_eq!(fin.batch_orders.len(), 2);
    assert_eq!(fin.tasks.len(), 10);
    for t in &fin.tasks {
        assert!(
            matches!(t.status, TaskStatus::Completed { .. }),
            "expected {} completed, got {:?}",
            t.id,
            t.status
        );
    }
    for s in &fin.samples {
        assert!(
            !s.thermally_compromised,
            "sample {} breached cold chain",
            s.id
        );
        assert!(
            s.ambient_exposure_ticks > 0,
            "expected non-zero ambient exposure on {}",
            s.id
        );
    }
}
