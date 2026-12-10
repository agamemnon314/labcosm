use sim_core::{
    AtomicTaskSpec, BatchProcessMode, Command, CommandOutcome, CostSpec, DispatchPolicy,
    FacilityRole, FacilitySpec, FacilityTarget, FamilyId, GridPos, InterruptPolicy, MachineState,
    MaterialSpec, PersonnelSpec, PrecedenceEdge, PrecedenceKind, RoomRect, SCENARIO_SCHEMA_S11,
    SNAPSHOT_SCHEMA_V7, ScenarioDef, SimTick, SkillMask, StationBatchSpec, StationDef, StationId,
    TaskGraphDef, TaskId, TaskNodeDef, TaskNodeView, TimeSpec, WindowPolicy, WorkerDef, WorkerId,
    World,
};

fn base_s11_5_scenario(
    id: &str,
    max_cycles_before_cip: u32,
    policy: DispatchPolicy,
) -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 8,
            height: 6,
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
            name: "Reactor-1".to_owned(),
            footprint_pos: GridPos { x: 3, y: 0 },
            interaction_pos: GridPos { x: 3, y: 1 },
            default_check_duration_ticks: 2,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 2,
            batch_spec: StationBatchSpec {
                mode: BatchProcessMode::Single,
                capacity_units: 1,
                max_cycles_before_cip,
                family_setup_ticks: 0,
            },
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
        dispatch_policy: policy,
        sops: Vec::new(),
        batch_orders: Vec::new(),
        doors: Vec::new(),
        room_zones: Vec::new(),
        ..Default::default()
    }
}

fn unbound_node_with_parent(
    id: u64,
    parent_id: Option<TaskId>,
    work_ticks: u64,
    release_tick: u64,
    priority: i32,
    interrupt_policy: InterruptPolicy,
    fixed_cost_milli: i64,
) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Unbound-{id}"),
        parent_id,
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

fn unbound_node(
    id: u64,
    work_ticks: u64,
    release_tick: u64,
    priority: i32,
    interrupt_policy: InterruptPolicy,
    fixed_cost_milli: i64,
) -> TaskNodeDef {
    unbound_node_with_parent(
        id,
        None,
        work_ticks,
        release_tick,
        priority,
        interrupt_policy,
        fixed_cost_milli,
    )
}

fn station_node(
    id: u64,
    role: FacilityRole,
    family_id: Option<u32>,
    work_ticks: u64,
    release_tick: u64,
) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Station-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                role,
                family_id: family_id.map(FamilyId),
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec::default(),
            time: TimeSpec {
                work_ticks,
                release_tick: SimTick(release_tick),
                ..TimeSpec::default()
            },
            cost: CostSpec::default(),
        }),
    }
}

fn atomic_window(view: &sim_core::WorldView, id: TaskId) -> (Option<SimTick>, Option<SimTick>) {
    view.task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic {
                id: nid,
                started_tick,
                completed_tick,
                ..
            } if *nid == id => Some((*started_tick, *completed_tick)),
            _ => None,
        })
        .expect("task node exists")
}

#[test]
fn s11_5_01_fifo_vs_utility_vs_fixed_order_same_workload() {
    let graph = TaskGraphDef {
        nodes: vec![
            unbound_node(1, 6, 0, 0, InterruptPolicy::PreemptResume, 1000),
            unbound_node(2, 3, 2, 5, InterruptPolicy::NonPreemptive, 0),
            unbound_node(3, 3, 2, 1, InterruptPolicy::NonPreemptive, 0),
        ],
        edges: Vec::new(),
    };

    // 1) Fifo: non-preemptive T1 [0,6) -> T2 [6,9) -> T3 [9,12)
    let mut s_fifo = base_s11_5_scenario("s11_5_01_fifo", 0, DispatchPolicy::Fifo);
    s_fifo.task_graph = Some(graph.clone());
    let mut w_fifo = World::new(s_fifo).unwrap();
    w_fifo.advance_to(SimTick(12)).unwrap();
    let v_fifo = w_fifo.view();
    assert_eq!(
        atomic_window(&v_fifo, TaskId(1)),
        (Some(SimTick(0)), Some(SimTick(6)))
    );
    assert_eq!(
        atomic_window(&v_fifo, TaskId(2)),
        (Some(SimTick(6)), Some(SimTick(9)))
    );
    assert_eq!(
        atomic_window(&v_fifo, TaskId(3)),
        (Some(SimTick(9)), Some(SimTick(12)))
    );

    // 2) Utility: T1 [0,2) preempted by T2 (50k) [2,5), then T3 (10k) [5,8), then T1 resumes [8,12)
    let mut s_util = base_s11_5_scenario("s11_5_01_util", 0, DispatchPolicy::Utility);
    s_util.task_graph = Some(graph.clone());
    let mut w_util = World::new(s_util).unwrap();
    w_util.advance_to(SimTick(12)).unwrap();
    let v_util = w_util.view();
    assert_eq!(
        atomic_window(&v_util, TaskId(2)),
        (Some(SimTick(2)), Some(SimTick(5)))
    );
    assert_eq!(
        atomic_window(&v_util, TaskId(3)),
        (Some(SimTick(5)), Some(SimTick(8)))
    );
    assert_eq!(
        atomic_window(&v_util, TaskId(1)),
        (Some(SimTick(0)), Some(SimTick(12)))
    );
    assert_eq!(v_util.cost_summary.fixed_cost_milli, 1000);

    // 3) FixedOrder([3, 2, 1], allow_preempt: true): T3 wins at t=2 [2,5) -> T2 [5,8) -> T1 resumes [8,12)
    let mut s_fixed = base_s11_5_scenario(
        "s11_5_01_fixed",
        0,
        DispatchPolicy::FixedOrder {
            task_order: vec![TaskId(3), TaskId(2), TaskId(1)],
            allow_preempt: true,
        },
    );
    s_fixed.task_graph = Some(graph);
    let mut w_fixed = World::new(s_fixed).unwrap();
    w_fixed.advance_to(SimTick(12)).unwrap();
    let v_fixed = w_fixed.view();
    assert_eq!(
        atomic_window(&v_fixed, TaskId(3)),
        (Some(SimTick(2)), Some(SimTick(5)))
    );
    assert_eq!(
        atomic_window(&v_fixed, TaskId(2)),
        (Some(SimTick(5)), Some(SimTick(8)))
    );
    assert_eq!(
        atomic_window(&v_fixed, TaskId(1)),
        (Some(SimTick(0)), Some(SimTick(12)))
    );
    assert_eq!(v_fixed.cost_summary.fixed_cost_milli, 1000);
}

#[test]
fn s11_5_02_fixed_order_respects_hard_precedence_and_cip_constraints() {
    // External schedule puts downstream/dirty tasks first: [T4, T2, T3, T1].
    // Central arbitration must still enforce ES precedence + DirtyNeedsCip:
    // W1 walks (1,1)->(3,1) in 2 ticks: T1 runs [0,4), CIP T3 runs [4,6), T2 runs [6,8), T4 runs [8,10).
    let mut scenario = base_s11_5_scenario(
        "s11_5_02_constraints",
        1,
        DispatchPolicy::FixedOrder {
            task_order: vec![TaskId(4), TaskId(2), TaskId(3), TaskId(1)],
            allow_preempt: false,
        },
    );
    scenario.task_graph = Some(TaskGraphDef {
        nodes: vec![
            station_node(1, FacilityRole::Process, Some(1), 2, 0),
            station_node(2, FacilityRole::Process, Some(1), 2, 4),
            station_node(3, FacilityRole::CleanInPlace, None, 2, 4),
            unbound_node(4, 2, 0, 0, InterruptPolicy::NonPreemptive, 0),
        ],
        edges: vec![
            PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(2),
                to: TaskId(4),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
        ],
    });

    let mut world = World::new(scenario).unwrap();
    for _ in 0..12 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }
    let view = world.view();
    assert_eq!(
        atomic_window(&view, TaskId(1)),
        (Some(SimTick(0)), Some(SimTick(4)))
    );
    assert_eq!(
        atomic_window(&view, TaskId(3)),
        (Some(SimTick(4)), Some(SimTick(6)))
    );
    assert_eq!(
        atomic_window(&view, TaskId(2)),
        (Some(SimTick(6)), Some(SimTick(8)))
    );
    assert_eq!(
        atomic_window(&view, TaskId(4)),
        (Some(SimTick(8)), Some(SimTick(12)))
    );
    assert_eq!(view.completed_count, 4);
    assert!(matches!(
        view.station.machine_state,
        MachineState::DirtyNeedsCip { .. }
    ));
}

#[test]
fn s11_5_03_runtime_set_dispatch_policy_snapshot_and_replay() {
    let mut scenario = base_s11_5_scenario("s11_5_03_policy_replay", 0, DispatchPolicy::Fifo);
    scenario.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 6, 0, 0, InterruptPolicy::PreemptResume, 0),
            unbound_node(2, 2, 1, 0, InterruptPolicy::NonPreemptive, 0),
            unbound_node(3, 2, 1, 0, InterruptPolicy::NonPreemptive, 0),
        ],
        edges: Vec::new(),
    });

    let mut world = World::new(scenario.clone()).unwrap();
    world.advance_to(SimTick(2)).unwrap();
    let new_policy = DispatchPolicy::FixedOrder {
        task_order: vec![TaskId(3), TaskId(2), TaskId(1)],
        allow_preempt: true,
    };
    let out = world.apply_command(Command::SetDispatchPolicy {
        policy: new_policy.clone(),
    });
    assert_eq!(
        out,
        CommandOutcome::DispatchPolicyUpdated {
            policy: new_policy.clone()
        }
    );
    assert_eq!(world.dispatch_policy(), &new_policy);

    // Snapshot & restore at t=4 (right after T3 finished [2,4) and T2 started)
    world.advance_to(SimTick(4)).unwrap();
    let snap = world.save_snapshot_json().unwrap();
    assert!(snap.contains(SNAPSHOT_SCHEMA_V7));
    let mut restored = World::load_snapshot_json(&snap).unwrap();

    world.advance_to(SimTick(12)).unwrap();
    restored.advance_to(SimTick(12)).unwrap();
    assert_eq!(world.state_digest(), restored.state_digest());

    let replayed = World::replay(scenario, world.command_log(), SimTick(12)).unwrap();
    assert_eq!(world.state_digest(), replayed.state_digest());
    let view = replayed.view();
    assert_eq!(
        atomic_window(&view, TaskId(3)),
        (Some(SimTick(2)), Some(SimTick(4)))
    );
    assert_eq!(
        atomic_window(&view, TaskId(2)),
        (Some(SimTick(4)), Some(SimTick(6)))
    );
    assert_eq!(
        atomic_window(&view, TaskId(1)),
        (Some(SimTick(0)), Some(SimTick(10)))
    );
}

#[test]
fn s11_5_04_readyset_dirty_index_equivalence_under_dynamic_enqueue_cancel_expire() {
    let mut scenario = base_s11_5_scenario("s11_5_04_dynamic_dag", 0, DispatchPolicy::Utility);
    scenario.task_graph = Some(TaskGraphDef {
        nodes: vec![
            TaskNodeDef::Composite {
                id: TaskId(10),
                name: "Phase-A".to_owned(),
                parent_id: None,
                children: vec![TaskId(1), TaskId(2)],
                optional: false,
            },
            unbound_node_with_parent(
                1,
                Some(TaskId(10)),
                3,
                0,
                0,
                InterruptPolicy::NonPreemptive,
                0,
            ),
            unbound_node_with_parent(
                2,
                Some(TaskId(10)),
                3,
                2,
                0,
                InterruptPolicy::NonPreemptive,
                0,
            ),
            unbound_node(3, 2, 0, 1, InterruptPolicy::PreemptResume, 0),
            unbound_node(4, 2, 0, 4, InterruptPolicy::PreemptResume, 0),
        ],
        edges: vec![
            PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::EndToStart,
                min_lag: 2,
                max_lag: Some(2),
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(10),
                to: TaskId(3),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(3),
                to: TaskId(4),
                kind: PrecedenceKind::StartToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
        ],
    });

    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTick(3)).unwrap();
    // Dynamically merge another graph while T1 has finished and T2 is delayed by min_lag=2!
    let enq = world.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![
                unbound_node(1, 2, 10, 2, InterruptPolicy::NonPreemptive, 0),
                unbound_node(2, 2, 10, 0, InterruptPolicy::NonPreemptive, 0),
            ],
            edges: vec![PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::EndToStart,
                min_lag: 1,
                max_lag: Some(4),
                window_policy: WindowPolicy::HardExpire,
            }],
        },
    });
    assert!(matches!(enq, CommandOutcome::TaskGraphEnqueued { .. }));

    // Advance while cancelling a pending node mid-way and letting debug_assert_eq! verify ReadyIndex
    for t in 4..=30 {
        world.step_tick();
        if t == 6 {
            let _ = world.apply_command(Command::CancelTask {
                task_id: TaskId(12),
            });
        }
        world.validate_invariants().unwrap();
    }
    let end = world.view();
    assert!(
        end.completed_count >= 4,
        "expected >=4 completed, got {}; tasks={:?}; blocks={:?}; graph={:?}",
        end.completed_count,
        end.tasks
            .iter()
            .map(|t| (t.id, &t.status))
            .collect::<Vec<_>>(),
        end.task_blocks,
        end.task_graph.nodes
    );
}
