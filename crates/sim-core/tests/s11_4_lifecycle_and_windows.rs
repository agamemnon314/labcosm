use sim_core::{
    AtomicTaskSpec, BatchDemand, BatchProcessMode, Command, CommandOutcome, CostSpec, FacilityRole,
    FacilitySpec, FacilityTarget, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec,
    PrecedenceEdge, PrecedenceKind, ReagentAmount, RoomRect, SCENARIO_SCHEMA_S11,
    SNAPSHOT_SCHEMA_V8, SampleDef, SampleFlowSpec, SampleId, SampleLocation, ScenarioDef, SimTick,
    SkillMask, StationBatchSpec, StationDef, StationHoldPolicy, StationId, StorageSlotDef,
    StorageSlotId, TaskGraphDef, TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec,
    TypedReagentSupplyDef, WindowPolicy, WorkerDef, WorkerId, World, WorldView,
};

fn base_single_worker_scenario(id: &str) -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 12,
            height: 6,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 2 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: StationDef {
            id: StationId(1),
            name: "Station-1".to_owned(),
            footprint_pos: GridPos { x: 5, y: 1 },
            interaction_pos: GridPos { x: 5, y: 2 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 4,
            ..StationDef::default()
        },
        extra_stations: Vec::new(),
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: None,
        ..ScenarioDef::default()
    }
}

fn unbound_node(
    id: u64,
    work_ticks: u64,
    release_tick: u64,
    priority: i32,
    interrupt_policy: InterruptPolicy,
    fixed_cost_milli: i64,
) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Unbound-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound { work_pos: None },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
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
                release_tick: SimTick(release_tick),
                due_tick: None,
                interrupt_policy,
            },
            cost: CostSpec {
                fixed_cost_milli,
                priority,
                ..CostSpec::default()
            },
        }),
    }
}

fn anchor_zero_worker_node(id: u64, auto_ticks: u64) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Anchor-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound { work_pos: None },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 0,
                required_skills: SkillMask::NONE,
                attention_permille: 0,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 0,
                auto_ticks,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec::default(),
        }),
    }
}

fn atomic_node(view: &WorldView, id: TaskId) -> &TaskNodeView {
    view.task_graph
        .nodes
        .iter()
        .find(|n| matches!(n, TaskNodeView::Atomic { id: nid, .. } if *nid == id))
        .expect("atomic task view exists")
}

#[test]
fn s11_4_01_preempt_resume_preserves_first_start_window_and_enforces_end_deadline() {
    // Part A: T1 legally starts at t=2 (start window max_lag=5 from T0 start at t=0),
    // is preempted at t=4, remains Suspended at t=6 (>5!) and resumes at t=8 to complete at t=12.
    let mut s_ok = base_single_worker_scenario("s11_4_01_ok");
    s_ok.task_graph = Some(TaskGraphDef {
        nodes: vec![
            anchor_zero_worker_node(10, 2),
            unbound_node(1, 6, 2, 0, InterruptPolicy::PreemptResume, 1_000),
        ],
        edges: vec![PrecedenceEdge {
            from: TaskId(10),
            to: TaskId(1),
            kind: PrecedenceKind::StartToStart,
            min_lag: 0,
            max_lag: Some(5),
            window_policy: WindowPolicy::HardExpire,
        }],
    });
    let mut world = World::new(s_ok).unwrap();
    world.advance_to(SimTick(4)).unwrap();
    let res = world.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![unbound_node(
                1,
                4,
                4,
                2,
                InterruptPolicy::NonPreemptive,
                200,
            )],
            edges: Vec::new(),
        },
    });
    assert!(matches!(res, CommandOutcome::TaskGraphEnqueued { .. }));

    world.advance_to(SimTick(6)).unwrap();
    world.validate_invariants().unwrap();
    assert!(matches!(
        atomic_node(&world.view(), TaskId(1)),
        TaskNodeView::Atomic {
            status: TaskStatus::Suspended {
                last_worker_id: WorkerId(1),
                suspended_tick: SimTick(4),
                work_progress_ticks: 2,
            },
            started_tick: Some(SimTick(2)),
            ..
        }
    ));

    world.advance_to(SimTick(12)).unwrap();
    let v12 = world.view();
    assert!(matches!(
        atomic_node(&v12, TaskId(1)),
        TaskNodeView::Atomic {
            status: TaskStatus::Completed {
                completed_tick: SimTick(12),
                ..
            },
            started_tick: Some(SimTick(2)),
            work_progress_ticks: 2,
            ..
        }
    ));
    if let TaskNodeView::Atomic { accrued_cost, .. } = atomic_node(&v12, TaskId(1)) {
        assert_eq!(accrued_cost.fixed_cost_milli, 1_000);
    }

    // Part B: Adding hard StartToEnd max_lag=10 from T0 (latest end t=10) still expires Suspended T1 at t=7 (7 + 4 > 10).
    let mut s_end = base_single_worker_scenario("s11_4_01_end_expire");
    s_end.task_graph = Some(TaskGraphDef {
        nodes: vec![
            anchor_zero_worker_node(10, 2),
            unbound_node(1, 6, 2, 0, InterruptPolicy::PreemptResume, 1_000),
        ],
        edges: vec![
            PrecedenceEdge {
                from: TaskId(10),
                to: TaskId(1),
                kind: PrecedenceKind::StartToStart,
                min_lag: 0,
                max_lag: Some(5),
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(10),
                to: TaskId(1),
                kind: PrecedenceKind::StartToEnd,
                min_lag: 0,
                max_lag: Some(10),
                window_policy: WindowPolicy::HardExpire,
            },
        ],
    });
    let mut w_end = World::new(s_end).unwrap();
    w_end.advance_to(SimTick(4)).unwrap();
    w_end.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![unbound_node(
                1,
                4,
                4,
                5,
                InterruptPolicy::NonPreemptive,
                200,
            )],
            edges: Vec::new(),
        },
    });
    w_end.advance_to(SimTick(7)).unwrap();
    w_end.validate_invariants().unwrap();
    assert!(matches!(
        atomic_node(&w_end.view(), TaskId(1)),
        TaskNodeView::Atomic {
            status: TaskStatus::Expired {
                kind: PrecedenceKind::StartToEnd,
                ..
            },
            ..
        }
    ));
}

#[test]
fn s11_4_02_job_lease_bidirectional_reagent_station_and_sample_handover_invariants() {
    let mut scenario = base_single_worker_scenario("s11_4_02");
    scenario.storage_slots.push(StorageSlotDef {
        id: StorageSlotId(1),
        name: "Rack-1".to_owned(),
        pos: GridPos { x: 2, y: 1 },
        interaction_pos: GridPos { x: 2, y: 2 },
        ..StorageSlotDef::default()
    });
    scenario.samples.push(SampleDef {
        id: SampleId(1),
        name: "SMP-1".to_owned(),
        home_slot: StorageSlotId(1),
        ..SampleDef::default()
    });
    scenario.reagents.push(TypedReagentSupplyDef {
        id: sim_core::ReagentId(1),
        name: "Buffer".to_owned(),
        stock_pos: GridPos { x: 1, y: 1 },
        interaction_pos: GridPos { x: 1, y: 2 },
        initial_stock: 5,
        unit_cost_milli: 100,
        ..TypedReagentSupplyDef::default()
    });
    scenario.task_graph = Some(TaskGraphDef {
        nodes: vec![TaskNodeDef::Atomic {
            id: TaskId(1),
            name: "ReagentSampleRun".to_owned(),
            parent_id: None,
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(1),
                    },
                    hold_policy: StationHoldPolicy::ReleaseOnEnd,
                    ..FacilitySpec::default()
                },
                personnel: PersonnelSpec {
                    worker_count: 1,
                    required_skills: SkillMask::ALL,
                    attention_permille: 400,
                },
                material: MaterialSpec {
                    consumes: vec![ReagentAmount {
                        reagent_id: sim_core::ReagentId(1),
                        amount: 2,
                    }],
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(1),
                        source_station: None,
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 2,
                    auto_ticks: 3,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec::default(),
            }),
        }],
        edges: Vec::new(),
    });

    let mut world = World::new(scenario).unwrap();
    // At t=0: instant PickupReagent decrements reserved_in_stock AND lease.reserved_reagents synchronously!
    let v0 = world.view();
    assert_eq!(v0.reagent_catalog[0].reserved_in_stock, 0);
    assert_eq!(v0.reagent_catalog[0].carried_unconsumed, 2);
    assert_eq!(v0.reagent_catalog[0].in_stock, 3);

    let mut saw_mid_unload_free_station = false;
    let mut mid_load_snap = None;
    for t in 1..=25 {
        world.step_tick();
        world.validate_invariants().unwrap();
        let v = world.view();
        if t == 2 {
            mid_load_snap = Some(world.save_snapshot_json().unwrap());
        }
        if matches!(
            v.workers[0].cur_toil_kind.as_deref(),
            Some("goto_home_slot")
        ) {
            assert!(v.reservations.is_empty());
            saw_mid_unload_free_station = true;
        }
    }
    assert!(saw_mid_unload_free_station);
    assert_eq!(world.view().completed_count, 1);

    // Tamper snapshot lease.station -> null while reservation exists -> rejected by load_snapshot_json
    let valid = mid_load_snap.unwrap();
    assert!(valid.contains(SNAPSHOT_SCHEMA_V8));
    let tampered = valid.replacen("\"station\": 1", "\"station\": null", 1);
    assert_ne!(tampered, valid);
    assert!(World::load_snapshot_json(&tampered).is_err());

    // Tamper snapshot lease.reserved_reagents while reserved_in_stock == 0 -> rejected by conservation check
    let tampered_reag = valid.replacen(
        "\"reserved_reagents\": []",
        "\"reserved_reagents\": [{\"reagent_id\": 1, \"amount\": 1}]",
        1,
    );
    assert_ne!(tampered_reag, valid);
    assert!(World::load_snapshot_json(&tampered_reag).is_err());
}

#[test]
fn s11_4_03_partial_staged_batch_and_tray_cancel_recovers_both_staged_and_carried_samples() {
    let mut scenario = base_single_worker_scenario("s11_4_03");
    scenario.room.width = 14;
    scenario.worker.pos = GridPos { x: 1, y: 3 };
    scenario.worker.tray_capacity = 2;
    scenario.station = StationDef {
        id: StationId(1),
        name: "Centrifuge-4".to_owned(),
        footprint_pos: GridPos { x: 10, y: 1 },
        interaction_pos: GridPos { x: 10, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::ParallelBatch,
            capacity_units: 4,
            max_cycles_before_cip: 0,
            family_setup_ticks: 0,
        },
        ..StationDef::default()
    };
    let mut nodes = Vec::new();
    for i in 1..=4u32 {
        scenario.storage_slots.push(StorageSlotDef {
            id: StorageSlotId(i),
            name: format!("Slot-{i}"),
            pos: GridPos {
                x: (i as i32) + 1,
                y: 2,
            },
            interaction_pos: GridPos {
                x: (i as i32) + 1,
                y: 3,
            },
            ..StorageSlotDef::default()
        });
        scenario.samples.push(SampleDef {
            id: SampleId(i),
            name: format!("SMP-{i}"),
            home_slot: StorageSlotId(i),
            ..SampleDef::default()
        });
        nodes.push(TaskNodeDef::Atomic {
            id: TaskId(u64::from(i)),
            name: format!("BatchItem-{i}"),
            parent_id: None,
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(1),
                    },
                    role: FacilityRole::Process,
                    family_id: None,
                    hold_policy: StationHoldPolicy::ReleaseOnEnd,
                    batch: BatchDemand {
                        units: 1,
                        min_batch_units: 4,
                        max_wait_ticks: None,
                    },
                },
                personnel: PersonnelSpec::default(),
                material: MaterialSpec {
                    consumes: Vec::new(),
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(i),
                        source_station: None,
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 2,
                    auto_ticks: 4,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec::default(),
            }),
        });
    }
    scenario.task_graph = Some(TaskGraphDef {
        nodes,
        edges: Vec::new(),
    });

    let mut world = World::new(scenario).unwrap();
    let mut triggered_partial_cancel = false;
    for _ in 0..40 {
        world.step_tick();
        world.validate_invariants().unwrap();
        let v = world.view();
        let staged = v
            .samples
            .iter()
            .filter(|s| {
                s.location
                    == SampleLocation::InsideStation {
                        station_id: StationId(1),
                    }
            })
            .count();
        let carried = v.workers[0].carried_samples.len();
        if staged == 2 && carried >= 1 {
            let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
            assert!(matches!(outcome, CommandOutcome::CancelRequested { .. }));
            triggered_partial_cancel = true;
            break;
        }
    }
    assert!(
        triggered_partial_cancel,
        "expected chunk-1 staged InsideStation and chunk-2 carried in CarryTray"
    );

    for _ in 0..80 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }

    let end = world.view();
    assert_eq!(end.cancelled_count, 4);
    assert!(!end.stations[0].is_busy);
    assert!(end.stations[0].output_samples.is_empty());
    for i in 0..4 {
        assert!(matches!(end.tasks[i].status, TaskStatus::Cancelled { .. }));
        assert_eq!(
            end.samples[i].location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(i as u32 + 1)
            }
        );
        assert_eq!(end.samples[i].owner_task, None);
    }
}
