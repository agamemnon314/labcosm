use sim_core::{
    AtomicTaskSpec, Command, CommandOutcome, CostSpec, DispatchPolicy, FacilitySpec,
    FacilityTarget, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec, ReagentAmount,
    ReagentId, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, SimTick, SkillMask, StationBatchSpec,
    StationDef, StationId, TaskGraphDef, TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec,
    TypedReagentSupplyDef, WorkerDef, WorkerId, World,
};

fn make_worker(id: u32, pos: GridPos) -> WorkerDef {
    WorkerDef {
        id: WorkerId(id),
        name: format!("W{id}"),
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ..WorkerDef::default()
    }
}

fn make_station(id: u32, foot: GridPos, inter: GridPos) -> StationDef {
    StationDef {
        id: StationId(id),
        name: format!("ST{id}"),
        footprint_pos: foot,
        interaction_pos: inter,
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
        ..StationDef::default()
    }
}

fn atomic_station_task(
    id: u64,
    station_id: u32,
    worker_count: u8,
    work_ticks: u64,
    release_tick: u64,
    priority: i32,
    interrupt_policy: InterruptPolicy,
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
                required_skills: SkillMask::NONE,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks,
                auto_ticks: 0,
                unload_ticks: 1,
                release_tick: SimTick(release_tick),
                due_tick: None,
                interrupt_policy,
            },
            cost: CostSpec {
                priority,
                ..CostSpec::default()
            },
        }),
    }
}

fn base_scenario(
    id: &str,
    workers: Vec<WorkerDef>,
    stations: Vec<StationDef>,
    reagents: Vec<TypedReagentSupplyDef>,
    nodes: Vec<TaskNodeDef>,
) -> ScenarioDef {
    let mut w_iter = workers.into_iter();
    let worker = w_iter.next().expect("primary worker");
    let extra_workers = w_iter.collect();
    let mut s_iter = stations.into_iter();
    let station = s_iter.next().expect("primary station");
    let extra_stations = s_iter.collect();
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 10,
            height: 6,
        },
        worker,
        extra_workers,
        station,
        extra_stations,
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents,
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes,
            edges: Vec::new(),
        }),
        dispatch_policy: DispatchPolicy::default(),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        doors: Vec::new(),
        room_zones: Vec::new(),
        ..Default::default()
    }
}

#[test]
fn s12_01_coop_arrival_barrier_and_simultaneous_completion() {
    let make_world = |w1_pos: GridPos, w2_pos: GridPos| {
        let mut t1 = atomic_station_task(1, 1, 2, 4, 0, 100, InterruptPolicy::NonPreemptive);
        if let TaskNodeDef::Atomic { spec, .. } = &mut t1 {
            spec.cost = CostSpec {
                fixed_cost_milli: 100,
                facility_rate_milli_per_tick: 10,
                labor_rate_milli_per_tick: 5,
                tardiness_penalty_milli_per_tick: 0,
                priority: 100,
            };
        }
        let sc = base_scenario(
            "s12-01",
            vec![make_worker(1, w1_pos), make_worker(2, w2_pos)],
            vec![make_station(
                1,
                GridPos { x: 1, y: 1 },
                GridPos { x: 1, y: 2 },
            )],
            Vec::new(),
            vec![t1],
        );
        World::new(sc).expect("valid world")
    };

    let mut world = make_world(GridPos { x: 1, y: 2 }, GridPos { x: 4, y: 2 });
    let v0 = world.view();
    assert!(matches!(
        &v0.tasks[0].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(1),
            co_workers,
            ..
        } if co_workers.len() == 1 && co_workers[0].0 == WorkerId(2)
    ));
    assert_eq!(v0.reservations.len(), 2);

    // Ticks 1..=3: W1 stays frozen at the barrier while W2 walks 3 tiles.
    for tick in 1..=3 {
        world.step_tick();
        let v = world.view();
        assert_eq!(
            v.workers[0].ticks_remaining, 4,
            "W1 must freeze at barrier on tick {tick}"
        );
        assert!(matches!(v.tasks[0].status, TaskStatus::InProgress { .. }));
    }

    // Ticks 4..=6: Both decrement work ticks in lockstep.
    for (idx, tick) in (4..=6).enumerate() {
        world.step_tick();
        let v = world.view();
        let expected_rem = 3 - idx as u64;
        assert_eq!(v.workers[0].ticks_remaining, expected_rem, "tick {tick}");
        assert_eq!(v.workers[1].ticks_remaining, expected_rem, "tick {tick}");
    }

    // Tick 7: Simultaneous gang completion + exact integer cost check.
    world.step_tick();
    let v7 = world.view();
    assert!(matches!(
        v7.tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(7),
            ..
        }
    ));
    assert!(!v7.workers[0].busy && !v7.workers[1].busy);
    assert!(v7.reservations.is_empty());
    assert_eq!(v7.cost_summary.fixed_cost_milli, 100);
    assert_eq!(v7.cost_summary.facility_cost_milli, 70);
    assert_eq!(v7.cost_summary.labor_cost_milli, 70);
    assert_eq!(v7.cost_summary.total_milli(), 240);
    let TaskNodeView::Atomic { accrued_cost, .. } = &v7.task_graph.nodes[0] else {
        panic!("expected atomic node view");
    };
    assert_eq!(accrued_cost.total_milli(), 240);

    // Order-independent symmetry check: reverse worker starting coordinates.
    let mut mirror = make_world(GridPos { x: 4, y: 2 }, GridPos { x: 1, y: 2 });
    mirror.advance_to(SimTick(7)).expect("advance mirror");
    let vm = mirror.view();
    assert!(matches!(
        vm.tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(7),
            ..
        }
    ));
    assert_eq!(vm.cost_summary.total_milli(), 240);
}

#[test]
fn s12_02_coop_all_or_nothing_gang_claim_no_deadlock_and_busy_w1_bypass() {
    // Part A: counterexample against partial reservation deadlock.
    let w1 = make_worker(1, GridPos { x: 1, y: 2 });
    let w2 = make_worker(2, GridPos { x: 4, y: 2 });
    let st1 = make_station(1, GridPos { x: 1, y: 1 }, GridPos { x: 1, y: 2 });
    let st2 = make_station(2, GridPos { x: 4, y: 1 }, GridPos { x: 4, y: 2 });
    let mut t_init = atomic_station_task(1, 2, 1, 4, 0, 600, InterruptPolicy::NonPreemptive);
    if let TaskNodeDef::Atomic {
        assigned_worker, ..
    } = &mut t_init
    {
        *assigned_worker = Some(WorkerId(2));
    }
    let t_coop = atomic_station_task(2, 1, 2, 2, 0, 500, InterruptPolicy::NonPreemptive);
    let t_solo = atomic_station_task(3, 1, 1, 2, 0, 50, InterruptPolicy::NonPreemptive);

    let mut world = World::new(base_scenario(
        "s12-02-deadlock",
        vec![w1, w2],
        vec![st1, st2],
        Vec::new(),
        vec![t_init, t_coop, t_solo],
    ))
    .expect("valid world");

    // At t=0, W2 is committed to non-preemptive T1; W1 must run T3 instead of starving on half-claimed T2.
    let v0 = world.view();
    assert!(matches!(
        v0.tasks[0].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(2),
            ..
        }
    ));
    assert!(matches!(v0.tasks[1].status, TaskStatus::Pending));
    assert!(matches!(
        v0.tasks[2].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(1),
            ..
        }
    ));

    // By t=4, W1 finished T3 (at t=2) and W2 finished T1 (at t=4); both atomically claim T2 at t=4.
    world.advance_to(SimTick(4)).expect("advance to 4");
    let v4 = world.view();
    assert!(matches!(
        &v4.tasks[1].status,
        TaskStatus::InProgress { co_workers, .. } if co_workers.len() == 1
    ));
    world.advance_to(SimTick(9)).expect("advance to 9");
    let v9 = world.view();
    assert!(
        v9.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
    );

    // Part B: busy workers[0] (W1) must never block {W2, W3} from launching a 2-worker coop task.
    let workers = vec![
        make_worker(1, GridPos { x: 1, y: 2 }),
        make_worker(2, GridPos { x: 2, y: 2 }),
        make_worker(3, GridPos { x: 2, y: 3 }),
    ];
    let stations = vec![
        make_station(1, GridPos { x: 1, y: 1 }, GridPos { x: 1, y: 2 }),
        make_station(2, GridPos { x: 2, y: 1 }, GridPos { x: 2, y: 2 }),
    ];
    let mut t_w1_busy = atomic_station_task(1, 1, 1, 5, 0, 300, InterruptPolicy::NonPreemptive);
    if let TaskNodeDef::Atomic {
        assigned_worker, ..
    } = &mut t_w1_busy
    {
        *assigned_worker = Some(WorkerId(1));
    }
    let t_coop_23 = atomic_station_task(2, 2, 2, 3, 0, 200, InterruptPolicy::NonPreemptive);
    let world_b = World::new(base_scenario(
        "s12-02-bypass",
        workers,
        stations,
        Vec::new(),
        vec![t_w1_busy, t_coop_23],
    ))
    .expect("valid world");
    let vb = world_b.view();
    assert!(matches!(
        &vb.tasks[1].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(2),
            co_workers,
            ..
        } if co_workers.len() == 1 && co_workers[0].0 == WorkerId(3)
    ));
}

#[test]
fn s12_03_coop_mid_execution_cancel_and_reagent_safe_return() {
    // Part A: no-reagent cooperative cancel releases both workers and station immediately.
    let sc_a = base_scenario(
        "s12-03-a",
        vec![
            make_worker(1, GridPos { x: 1, y: 2 }),
            make_worker(2, GridPos { x: 2, y: 2 }),
        ],
        vec![make_station(
            1,
            GridPos { x: 1, y: 1 },
            GridPos { x: 1, y: 2 },
        )],
        Vec::new(),
        vec![atomic_station_task(
            1,
            1,
            2,
            5,
            0,
            100,
            InterruptPolicy::NonPreemptive,
        )],
    );
    let mut world_a = World::new(sc_a).expect("valid world");
    world_a.advance_to(SimTick(2)).expect("advance");
    let out = world_a.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(out, CommandOutcome::Cancelled { .. }));
    let va = world_a.view();
    assert!(!va.workers[0].busy && !va.workers[1].busy);
    assert!(va.reservations.is_empty());

    // Part B: reagent cooperative cancel after pickup frees co-worker/station while lead performs SafeReturn.
    let mut t1 = atomic_station_task(1, 1, 2, 4, 0, 100, InterruptPolicy::NonPreemptive);
    if let TaskNodeDef::Atomic { spec, .. } = &mut t1 {
        spec.material.consumes = vec![ReagentAmount {
            reagent_id: ReagentId(1),
            amount: 1,
        }];
    }
    let sc_b = base_scenario(
        "s12-03-b",
        vec![
            make_worker(1, GridPos { x: 2, y: 2 }),
            make_worker(2, GridPos { x: 5, y: 2 }),
        ],
        vec![make_station(
            1,
            GridPos { x: 1, y: 1 },
            GridPos { x: 1, y: 2 },
        )],
        vec![TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "Buffer".to_owned(),
            stock_pos: GridPos { x: 3, y: 3 },
            interaction_pos: GridPos { x: 3, y: 2 },
            initial_stock: 3,
            unit_cost_milli: 100,
            ..TypedReagentSupplyDef::default()
        }],
        vec![t1],
    );
    let mut world_b = World::new(sc_b).expect("valid world");
    // t=1: W1 reaches RG1 (3,2) & picks it up; t=2: W1 walks back to (2,2) while carrying RG1.
    world_b.advance_to(SimTick(2)).expect("pickup + step back");
    assert_eq!(world_b.view().reagent_catalog[0].carried_unconsumed, 1);

    let out_b = world_b.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(out_b, CommandOutcome::CancelRequested { .. }));
    let vb_mid = world_b.view();
    assert!(
        !vb_mid.workers[1].busy,
        "co-worker must release immediately"
    );
    assert!(vb_mid.workers[0].busy, "lead must carry out SafeReturn");
    assert!(vb_mid.reservations.is_empty());
    assert!(matches!(
        vb_mid.tasks[0].status,
        TaskStatus::Cancelling { .. }
    ));

    world_b.advance_to(SimTick(10)).expect("finish safe return");
    let vb_end = world_b.view();
    assert!(matches!(
        vb_end.tasks[0].status,
        TaskStatus::Cancelled { .. }
    ));
    assert!(!vb_end.workers[0].busy);
    assert_eq!(vb_end.reagent_catalog[0].in_stock, 3);
    assert_eq!(vb_end.reagent_catalog[0].carried_unconsumed, 0);
}
