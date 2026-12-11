use sim_core::{
    AtomicTaskSpec, BatchDemand, BatchProcessMode, Command, CommandOutcome, CostSpec, FacilityRole,
    FacilitySpec, FacilityTarget, FamilyId, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec,
    PrecedenceEdge, PrecedenceKind, RoomRect, SCENARIO_SCHEMA_S11, SampleDef, SampleFlowSpec,
    SampleId, SampleLocation, ScenarioDef, SimTick, SkillMask, StationBatchSpec, StationDef,
    StationHoldPolicy, StationId, StorageSlotDef, StorageSlotId, TaskGraphDef, TaskId, TaskNodeDef,
    TaskNodeView, TaskStatus, TimeSpec, WindowPolicy, WorkerDef, WorkerId, World,
};

fn find_atomic(
    view: &sim_core::WorldView,
    id: TaskId,
) -> (Option<SimTick>, Option<SimTick>, TaskStatus, u64, i64) {
    view.task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic {
                id: nid,
                started_tick,
                completed_tick,
                status,
                work_progress_ticks,
                accrued_cost,
                ..
            } if *nid == id => Some((
                *started_tick,
                *completed_tick,
                status.clone(),
                *work_progress_ticks,
                accrued_cost.fixed_cost_milli,
            )),
            _ => None,
        })
        .expect("expected atomic node in TaskGraphView")
}

fn carry_tray_scenario(tray_capacity: u32) -> ScenarioDef {
    let nodes: Vec<TaskNodeDef> = (1u64..=3)
        .map(|i| TaskNodeDef::Atomic {
            id: TaskId(i),
            name: format!("Centrifuge SMP{i}"),
            parent_id: None,
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(1),
                    },
                    hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                    family_id: Some(FamilyId(1)),
                    role: FacilityRole::Process,
                    batch: BatchDemand {
                        units: 1,
                        min_batch_units: 3,
                        max_wait_ticks: None,
                    },
                },
                personnel: PersonnelSpec::default(),
                material: MaterialSpec {
                    consumes: Vec::new(),
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(i as u32),
                        source_station: None,
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 1,
                    auto_ticks: 3,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec::default(),
            }),
        })
        .collect();
    let slots: Vec<StorageSlotDef> = (1u32..=3)
        .map(|i| StorageSlotDef {
            id: StorageSlotId(i),
            name: format!("Slot{i}"),
            pos: GridPos { x: i as i32, y: 5 },
            interaction_pos: GridPos { x: i as i32, y: 4 },
            ..StorageSlotDef::default()
        })
        .collect();
    let samples: Vec<SampleDef> = (1u32..=3)
        .map(|i| SampleDef {
            id: SampleId(i),
            name: format!("SMP{i}"),
            home_slot: StorageSlotId(i),
            ..SampleDef::default()
        })
        .collect();
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: format!("carry_tray_{tray_capacity}"),
        title: "CarryTray Sweep Test".to_owned(),
        room: RoomRect {
            width: 16,
            height: 7,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 4 },
            skills: SkillMask::ALL,
            tray_capacity,
            shift: None,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: StationDef {
            id: StationId(1),
            name: "Centrifuge".to_owned(),
            footprint_pos: GridPos { x: 13, y: 3 },
            interaction_pos: GridPos { x: 13, y: 4 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 3,
            batch_spec: StationBatchSpec {
                mode: BatchProcessMode::ParallelBatch,
                capacity_units: 3,
                max_cycles_before_cip: 0,
                family_setup_ticks: 0,
            },
            ..StationDef::default()
        },
        extra_stations: Vec::new(),
        obstacles: Vec::new(),
        storage_slots: slots,
        samples,
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes,
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    }
}

#[test]
fn s11_3_01_carry_tray_single_sweep_saves_round_trips_and_full_tray_cancel_returns_all_home() {
    let mut w_tray3 = World::new(carry_tray_scenario(3)).unwrap();
    let mut w_tray1 = World::new(carry_tray_scenario(1)).unwrap();

    // At t=2, tray_capacity=3 worker has swept all 3 samples in 1 walk [(1,4)->(2,4)->(3,4)]
    w_tray3.advance_to(SimTick(2)).unwrap();
    let v2 = w_tray3.view();
    assert_eq!(v2.workers[0].carried_samples.len(), 3);
    assert_eq!(v2.workers[0].tray_capacity, 3);

    // Mid-sweep cancel while holding all 3 tubes in tray cleanly returns all 3 home!
    let mut cancel_world = w_tray3.clone();
    assert!(matches!(
        cancel_world.apply_command(Command::CancelTask { task_id: TaskId(2) }),
        CommandOutcome::CancelRequested { .. }
    ));
    for _ in 0..30 {
        cancel_world.step_tick();
        cancel_world.validate_invariants().unwrap();
    }
    let c_end = cancel_world.view();
    assert!(c_end.workers[0].carried_samples.is_empty());
    for (idx, smp) in c_end.samples.iter().enumerate() {
        assert_eq!(
            smp.location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(idx as u32 + 1)
            }
        );
    }

    // Batch run starts at t=13 (2 sweep + 10 walk + 1 setup), finishes auto at t=16!
    w_tray3.advance_to(SimTick(16)).unwrap();
    let v16 = w_tray3.view();
    assert!(
        v16.samples
            .iter()
            .all(|s| matches!(s.location, SampleLocation::StationOutput { .. }))
    );

    // Compare against tray_capacity=1 (3 round-trips -> hasn't even finished auto run by t=30)
    w_tray1.advance_to(SimTick(30)).unwrap();
    assert!(
        !w_tray1
            .view()
            .samples
            .iter()
            .all(|s| matches!(s.location, SampleLocation::StationOutput { .. }))
    );
    w_tray1.advance_to(SimTick(150)).unwrap();
    assert!(
        w_tray1
            .view()
            .samples
            .iter()
            .all(|s| matches!(s.location, SampleLocation::StorageSlot { .. }))
    );
    assert_eq!(w_tray1.view().completed_count, 3);
}

fn unbound_spec_node(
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
                target: FacilityTarget::Unbound {
                    work_pos: Some(GridPos { x: 1, y: 1 }),
                },
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec::default(),
            time: TimeSpec {
                work_ticks,
                release_tick: SimTick(release_tick),
                interrupt_policy,
                ..TimeSpec::default()
            },
            cost: CostSpec {
                fixed_cost_milli,
                labor_rate_milli_per_tick: 50,
                priority,
                ..CostSpec::default()
            },
        }),
    }
}

#[test]
fn s11_3_02_utility_worker_mind_rescues_tight_max_lag_perishable_task_ahead_of_fifo() {
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: "utility_rescue".to_owned(),
        title: "Utility Perishable Slack Rescue".to_owned(),
        room: RoomRect {
            width: 6,
            height: 5,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 1 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: StationDef {
            id: StationId(1),
            name: "S1".to_owned(),
            footprint_pos: GridPos { x: 3, y: 1 },
            interaction_pos: GridPos { x: 3, y: 2 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 2,
            ..StationDef::default()
        },
        extra_stations: Vec::new(),
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![
                unbound_spec_node(1, 2, 0, 0, InterruptPolicy::NonPreemptive, 0),
                unbound_spec_node(2, 5, 2, 0, InterruptPolicy::NonPreemptive, 0),
                unbound_spec_node(3, 2, 2, 0, InterruptPolicy::NonPreemptive, 0),
            ],
            edges: vec![PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(3),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: Some(2),
                window_policy: WindowPolicy::HardExpire,
            }],
        }),
        ..ScenarioDef::default()
    };

    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTick(12)).unwrap();
    let end = world.view();
    // Utility WorkerMind runs perishable T3 at [2,4) ahead of lower-ID T2 [4,9)
    let (t3_s, t3_e, t3_st, _, _) = find_atomic(&end, TaskId(3));
    let (t2_s, t2_e, t2_st, _, _) = find_atomic(&end, TaskId(2));
    assert_eq!((t3_s, t3_e), (Some(SimTick(2)), Some(SimTick(4))));
    assert_eq!((t2_s, t2_e), (Some(SimTick(4)), Some(SimTick(9))));
    assert!(matches!(t3_st, TaskStatus::Completed { .. }));
    assert!(matches!(t2_st, TaskStatus::Completed { .. }));
    assert_eq!(end.completed_count, 3);
}

#[test]
fn s11_3_03_preempt_resume_suspends_on_urgent_arrival_and_resumes_remaining_ticks_once_fixed_cost()
{
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: "preempt_resume".to_owned(),
        title: "PreemptResume Cost & Progress".to_owned(),
        room: RoomRect {
            width: 6,
            height: 5,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 1 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: StationDef {
            id: StationId(1),
            name: "S1".to_owned(),
            footprint_pos: GridPos { x: 3, y: 1 },
            interaction_pos: GridPos { x: 3, y: 2 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 2,
            ..StationDef::default()
        },
        extra_stations: Vec::new(),
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![unbound_spec_node(
                1,
                10,
                0,
                -1,
                InterruptPolicy::PreemptResume,
                1000,
            )],
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    };

    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTick(4)).unwrap();
    assert!(matches!(
        find_atomic(&world.view(), TaskId(1)).2,
        TaskStatus::InProgress { .. }
    ));

    // At t=4, urgent priority=2 task arrives and preempts T1 cleanly!
    let outcome = world.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![unbound_spec_node(
                1,
                3,
                4,
                2,
                InterruptPolicy::NonPreemptive,
                200,
            )],
            edges: Vec::new(),
        },
    });
    assert!(matches!(outcome, CommandOutcome::TaskGraphEnqueued { .. }));

    let v4 = world.view();
    assert_eq!(v4.cancelled_count, 0);
    assert_eq!(find_atomic(&v4, TaskId(1)).3, 4);
    assert!(matches!(
        find_atomic(&v4, TaskId(2)).2,
        TaskStatus::InProgress { .. }
    ));

    // t=7: urgent T2 finishes [4,7); T1 resumes exact remaining 6 ticks [7,13)!
    world.advance_to(SimTick(7)).unwrap();
    assert!(matches!(
        find_atomic(&world.view(), TaskId(2)).2,
        TaskStatus::Completed {
            completed_tick: SimTick(7),
            ..
        }
    ));
    assert!(matches!(
        find_atomic(&world.view(), TaskId(1)).2,
        TaskStatus::InProgress { .. }
    ));

    world.advance_to(SimTick(13)).unwrap();
    let v13 = world.view();
    let (t1_s, t1_e, t1_st, t1_prog, t1_fixed) = find_atomic(&v13, TaskId(1));
    assert_eq!(
        (t1_s, t1_e, t1_prog, t1_fixed),
        (Some(SimTick(0)), Some(SimTick(13)), 4, 1000)
    );
    assert!(matches!(t1_st, TaskStatus::Completed { .. }));
    assert_eq!(v13.cancelled_count, 0);
}

#[test]
fn partial_work_survives_priority_preemption_and_snapshot() {
    let mut sc = ScenarioDef::s17_physical();
    sc.worker.pos = sc.station.interaction_pos;
    sc.worker.training.check_practice = Some(sim_core::Practice {
        xp: 1,
        threshold: 1.try_into().unwrap(),
        trained_rate: 1500.try_into().unwrap(),
    });
    let mut low = unbound_spec_node(1, 3, 0, -1, InterruptPolicy::PreemptResume, 0);
    if let TaskNodeDef::Atomic { spec, .. } = &mut low {
        spec.facility.target = FacilityTarget::Station {
            station_id: sc.station.id,
        };
    }
    let mut high = unbound_spec_node(2, 1, 1, 4, InterruptPolicy::NonPreemptive, 0);
    if let TaskNodeDef::Atomic { spec, .. } = &mut high {
        spec.facility.target = FacilityTarget::Unbound {
            work_pos: Some(sc.worker.pos),
        };
    }
    sc.task_graph = Some(TaskGraphDef {
        nodes: vec![low, high],
        edges: vec![],
    });
    let mut w = World::new(sc).unwrap();
    w.step_tick();
    assert!(matches!(
        find_atomic(&w.view(), TaskId(1)).2,
        TaskStatus::Suspended {
            work_progress_ticks: 1,
            ..
        }
    ));
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    w.advance_to(SimTick(3)).unwrap();
    assert!(matches!(
        find_atomic(&w.view(), TaskId(1)).2,
        TaskStatus::Completed {
            completed_tick: SimTick(3),
            ..
        }
    ));
    assert_eq!(
        w.training(WorkerId(1))
            .unwrap()
            .0
            .check_practice
            .unwrap()
            .xp,
        3
    );
}
