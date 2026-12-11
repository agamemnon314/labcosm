use sim_core::{
    AtomicTaskSpec, Command, CommandOutcome, CompositeStatus, CostSpec, FacilitySpec,
    FacilityTarget, GridPos, MaterialSpec, PersonnelSpec, PrecedenceEdge, PrecedenceKind,
    RejectReason, RoomRect, SCENARIO_SCHEMA_S11, SNAPSHOT_SCHEMA_V8, SampleLocation, ScenarioDef,
    ScenarioError, SimTick, SkillMask, StationDef, StationId, StorageSlotId, TaskBlockReason,
    TaskGraphDef, TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec, WindowPolicy, WorkerDef,
    WorkerId, World,
};

fn base_s11_scenario(id: &str, workers: Vec<WorkerDef>, stations: Vec<StationDef>) -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 8,
            height: 6,
        },
        worker: workers[0].clone(),
        extra_workers: workers[1..].to_vec(),
        station: stations[0].clone(),
        extra_stations: stations[1..].to_vec(),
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

fn unbound_node(id: u64, work_ticks: u64, release_tick: u64, cost: CostSpec) -> TaskNodeDef {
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
                ..Default::default()
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec::default(),
            time: TimeSpec {
                work_ticks,
                release_tick: SimTick(release_tick),
                ..Default::default()
            },
            cost,
        }),
    }
}

fn find_atomic(
    view: &sim_core::WorldView,
    id: TaskId,
) -> (Option<SimTick>, Option<SimTick>, TaskStatus) {
    view.task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic {
                id: nid,
                started_tick,
                completed_tick,
                status,
                ..
            } if *nid == id => Some((*started_tick, *completed_tick, status.clone())),
            _ => None,
        })
        .expect("expected atomic node in TaskGraphView")
}

#[test]
fn s11_1_01_stn_bellman_ford_rejects_negative_cycles_and_impossible_se_windows() {
    let workers = vec![WorkerDef {
        id: WorkerId(1),
        name: "W1".to_owned(),
        pos: GridPos { x: 1, y: 1 },
        skills: SkillMask::ALL,
        ..WorkerDef::default()
    }];
    let stations = vec![StationDef {
        id: StationId(1),
        name: "S1".to_owned(),
        footprint_pos: GridPos { x: 4, y: 1 },
        interaction_pos: GridPos { x: 4, y: 2 },
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        ..StationDef::default()
    }];
    assert_stn_cycle_rejected(&workers, &stations);
    assert_se_bounds_enforced_at_runtime(&workers, &stations);
}

fn assert_stn_cycle_rejected(workers: &[WorkerDef], stations: &[StationDef]) {
    let mut s_cycle = base_s11_scenario("cycle", workers.to_vec(), stations.to_vec());
    s_cycle.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 3, 0, CostSpec::default()),
            unbound_node(2, 4, 0, CostSpec::default()),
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
                to: TaskId(1),
                kind: PrecedenceKind::EndToStart,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
        ],
    });
    assert!(matches!(
        World::new(s_cycle),
        Err(ScenarioError::InvalidTaskGraph { .. })
    ));
}

fn assert_se_bounds_enforced_at_runtime(workers: &[WorkerDef], stations: &[StationDef]) {
    let base = base_s11_scenario("runtime_stn", workers.to_vec(), stations.to_vec());
    let mut world = World::new(base).unwrap();
    let snapshot_before = world.clone();
    let se_edge = |max_u| PrecedenceEdge {
        from: TaskId(1),
        to: TaskId(2),
        kind: PrecedenceKind::StartToEnd,
        min_lag: 0,
        max_lag: Some(max_u),
        window_policy: WindowPolicy::HardExpire,
    };
    let es_edge = PrecedenceEdge {
        from: TaskId(1),
        to: TaskId(2),
        kind: PrecedenceKind::EndToStart,
        min_lag: 0,
        max_lag: None,
        window_policy: WindowPolicy::HardExpire,
    };
    let bad_graph = TaskGraphDef {
        nodes: vec![
            unbound_node(1, 10, 0, CostSpec::default()),
            unbound_node(2, 5, 0, CostSpec::default()),
        ],
        edges: vec![es_edge.clone(), se_edge(12)],
    };
    let rejected = world.apply_command(Command::EnqueueTaskGraph { graph: bad_graph });
    assert!(matches!(
        rejected,
        CommandOutcome::Rejected {
            reason: RejectReason::InvalidTaskGraph { .. }
        }
    ));
    assert_eq!(world, snapshot_before);

    let good_graph = TaskGraphDef {
        nodes: vec![
            unbound_node(1, 10, 0, CostSpec::default()),
            unbound_node(2, 5, 0, CostSpec::default()),
        ],
        edges: vec![es_edge, se_edge(15)],
    };
    assert!(matches!(
        world.apply_command(Command::EnqueueTaskGraph { graph: good_graph }),
        CommandOutcome::TaskGraphEnqueued { .. }
    ));
}

#[test]
fn s11_1_02_all_four_gpr_relations_es_ss_ee_se_match_hand_calculated_ticks() {
    let workers = vec![
        WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 1 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        WorkerDef {
            id: WorkerId(2),
            name: "W2".to_owned(),
            pos: GridPos { x: 2, y: 1 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
    ];
    let stations = vec![StationDef {
        id: StationId(1),
        name: "S1".to_owned(),
        footprint_pos: GridPos { x: 5, y: 1 },
        interaction_pos: GridPos { x: 5, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        ..StationDef::default()
    }];
    verify_es_ss_ee_timelines(&workers, &stations);
    verify_se_handover_overlap(&workers, &stations);
}

fn verify_es_ss_ee_timelines(workers: &[WorkerDef], stations: &[StationDef]) {
    let mut s1 = base_s11_scenario("gpr_es_ss_ee", workers.to_vec(), stations.to_vec());
    s1.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 8, 0, CostSpec::default()),
            unbound_node(
                2,
                2,
                0,
                CostSpec {
                    labor_rate_milli_per_tick: 50,
                    ..Default::default()
                },
            ),
            unbound_node(3, 2, 0, CostSpec::default()),
        ],
        edges: vec![
            PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::StartToStart,
                min_lag: 3,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(2),
                kind: PrecedenceKind::EndToEnd,
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
            PrecedenceEdge {
                from: TaskId(1),
                to: TaskId(3),
                kind: PrecedenceKind::EndToStart,
                min_lag: 1,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            },
        ],
    });
    let mut w1 = World::new(s1).unwrap();
    w1.advance_to(SimTick(2)).unwrap();
    let v2 = w1.view();
    assert!(matches!(find_atomic(&v2, TaskId(2)).2, TaskStatus::Pending));
    assert!(v2.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::WaitingPrecedence {
                    predecessor: TaskId(1),
                    kind: PrecedenceKind::StartToStart,
                    earliest_tick: Some(SimTick(3)),
                }
            )
    }));

    w1.advance_to(SimTick(6)).unwrap();
    let v6 = w1.view();
    assert_eq!(find_atomic(&v6, TaskId(2)).0, Some(SimTick(3)));
    assert!(matches!(
        find_atomic(&v6, TaskId(2)).2,
        TaskStatus::HoldingForEndGate {
            since_tick: SimTick(5),
            ..
        }
    ));

    w1.advance_to(SimTick(8)).unwrap();
    let v8 = w1.view();
    assert_eq!(find_atomic(&v8, TaskId(1)).1, Some(SimTick(8)));
    assert_eq!(find_atomic(&v8, TaskId(2)).1, Some(SimTick(8)));

    w1.advance_to(SimTick(12)).unwrap();
    let vend = w1.view();
    assert_eq!(find_atomic(&vend, TaskId(3)).0, Some(SimTick(9)));
    assert_eq!(find_atomic(&vend, TaskId(3)).1, Some(SimTick(11)));
    // Two occupied work intervals at 50 each. Waiting for the end gate is unstaffed.
    assert_eq!(vend.cost_summary.labor_cost_milli, 100);
}

fn verify_se_handover_overlap(workers: &[WorkerDef], stations: &[StationDef]) {
    let mut s_se = base_s11_scenario("gpr_se_handover", workers.to_vec(), stations.to_vec());
    s_se.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 4, 0, CostSpec::default()),
            unbound_node(2, 3, 7, CostSpec::default()),
        ],
        edges: vec![PrecedenceEdge {
            from: TaskId(2),
            to: TaskId(1),
            kind: PrecedenceKind::StartToEnd,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        }],
    });
    let mut w_se = World::new(s_se).unwrap();
    w_se.advance_to(SimTick(6)).unwrap();
    assert!(matches!(
        find_atomic(&w_se.view(), TaskId(1)).2,
        TaskStatus::HoldingForEndGate {
            since_tick: SimTick(4),
            ..
        }
    ));
    w_se.advance_to(SimTick(7)).unwrap();
    let v7 = w_se.view();
    assert_eq!(find_atomic(&v7, TaskId(2)).0, Some(SimTick(7)));
    assert_eq!(find_atomic(&v7, TaskId(1)).1, Some(SimTick(7)));
}

#[test]
fn s11_1_03_hard_expire_vs_soft_penalty_on_es_and_se_max_lag_windows() {
    let workers = vec![WorkerDef {
        id: WorkerId(1),
        name: "W1".to_owned(),
        pos: GridPos { x: 1, y: 1 },
        skills: SkillMask::ALL,
        ..WorkerDef::default()
    }];
    let stations = vec![StationDef {
        id: StationId(1),
        name: "S1".to_owned(),
        footprint_pos: GridPos { x: 4, y: 1 },
        interaction_pos: GridPos { x: 4, y: 2 },
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        ..StationDef::default()
    }];
    verify_hard_expire_window(&workers, &stations);
    verify_soft_penalty_and_tardiness(&workers, &stations);
}

fn verify_hard_expire_window(workers: &[WorkerDef], stations: &[StationDef]) {
    let mut s_hard = base_s11_scenario("hard_expire", workers.to_vec(), stations.to_vec());
    s_hard.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 2, 0, CostSpec::default()),
            unbound_node(2, 2, 7, CostSpec::default()),
        ],
        edges: vec![PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(2),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: Some(3),
            window_policy: WindowPolicy::HardExpire,
        }],
    });
    let mut w_hard = World::new(s_hard).unwrap();
    w_hard.advance_to(SimTick(7)).unwrap();
    assert!(matches!(
        find_atomic(&w_hard.view(), TaskId(2)).2,
        TaskStatus::Expired {
            predecessor: TaskId(1),
            kind: PrecedenceKind::EndToStart,
            ..
        }
    ));
}

fn verify_soft_penalty_and_tardiness(workers: &[WorkerDef], stations: &[StationDef]) {
    let mut s_soft = base_s11_scenario("soft_penalty", workers.to_vec(), stations.to_vec());
    s_soft.task_graph = Some(TaskGraphDef {
        nodes: vec![
            unbound_node(1, 2, 0, CostSpec::default()),
            TaskNodeDef::Atomic {
                id: TaskId(2),
                name: "SoftWindow".to_owned(),
                parent_id: None,
                optional: false,
                assigned_worker: None,
                auto_claim: true,
                spec: Box::new(AtomicTaskSpec {
                    facility: FacilitySpec {
                        target: FacilityTarget::Unbound { work_pos: None },
                        ..Default::default()
                    },
                    personnel: PersonnelSpec::default(),
                    material: MaterialSpec::default(),
                    time: TimeSpec {
                        work_ticks: 2,
                        release_tick: SimTick(7),
                        due_tick: Some(SimTick(7)),
                        ..Default::default()
                    },
                    cost: CostSpec {
                        tardiness_penalty_milli_per_tick: 40,
                        ..Default::default()
                    },
                }),
            },
        ],
        edges: vec![PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(2),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: Some(3),
            window_policy: WindowPolicy::SoftPenalty {
                rate_milli_per_tick: 100,
            },
        }],
    });
    let mut w_soft = World::new(s_soft).unwrap();
    w_soft.advance_to(SimTick(10)).unwrap();
    let v_soft = w_soft.view();
    assert!(matches!(
        find_atomic(&v_soft, TaskId(2)).2,
        TaskStatus::Completed {
            completed_tick: SimTick(9),
            ..
        }
    ));
    assert_eq!(v_soft.cost_summary.window_penalty_milli, 200);
    assert_eq!(v_soft.cost_summary.tardiness_cost_milli, 80);
}

#[test]
fn s11_1_04_nested_composite_span_rollup_and_cross_level_es_edge_with_unbound_report_and_skills() {
    let scenario_json: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/s11_1_task_graph_gpr.json"))
            .expect("s11_1 json parses");
    let default_scenario = ScenarioDef::s11_1_task_graph_gpr_default();

    let mut world = World::new(scenario_json).unwrap();
    let default_world = World::new(default_scenario).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    for _ in 0..80 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }

    let end = world.view();
    for tid in [TaskId(1), TaskId(2), TaskId(3), TaskId(4), TaskId(5)] {
        assert!(matches!(
            find_atomic(&end, tid).2,
            TaskStatus::Completed { .. }
        ));
    }
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert!(matches!(
        find_atomic(&end, TaskId(5)).2,
        TaskStatus::Completed {
            worker_id: WorkerId(2),
            ..
        }
    ));
    assert_s11_1_spans_reagents_and_costs(&end);
}

fn composite_span_and_cost(
    end: &sim_core::WorldView,
    id: TaskId,
) -> (SimTick, SimTick, sim_core::TaskCostBreakdown) {
    let node = end
        .task_graph
        .nodes
        .iter()
        .find(|n| matches!(n, TaskNodeView::Composite { id: nid, .. } if *nid == id))
        .unwrap();
    match node {
        TaskNodeView::Composite {
            status:
                CompositeStatus::Completed {
                    started_tick,
                    completed_tick,
                },
            accrued_cost,
            ..
        } => (*started_tick, *completed_tick, accrued_cost.clone()),
        other => panic!("expected completed composite {id}, got {other:?}"),
    }
}

fn assert_s11_1_spans_reagents_and_costs(end: &sim_core::WorldView) {
    let (t3_start, t3_end, _) = find_atomic(end, TaskId(3));
    let (t4_start, t4_end, _) = find_atomic(end, TaskId(4));
    assert!(t4_start.unwrap() >= t3_start.unwrap());
    assert_eq!(t4_end, t3_end);

    let (sub_s, sub_e, sub_cost) = composite_span_and_cost(end, TaskId(101));
    let (root_s, root_e, root_cost) = composite_span_and_cost(end, TaskId(100));
    assert_eq!(sub_s, find_atomic(end, TaskId(1)).0.unwrap());
    assert_eq!(sub_e, t3_end.unwrap());
    assert_eq!(root_s, sub_s);
    let t5_info = find_atomic(end, TaskId(5));
    assert!(t5_info.0.unwrap() >= sub_e);
    assert_eq!(root_e, t5_info.1.unwrap());

    let rg1 = &end.reagent_catalog[0];
    let rg2 = &end.reagent_catalog[1];
    assert_eq!((rg1.in_stock, rg1.total_consumed), (2, 2));
    assert_eq!(
        (rg2.total_produced, rg2.total_consumed, rg2.in_stock),
        (2, 2, 0)
    );

    let t5_cost = match end
        .task_graph
        .nodes
        .iter()
        .find(|n| matches!(n, TaskNodeView::Atomic { id: TaskId(5), .. }))
        .unwrap()
    {
        TaskNodeView::Atomic { accrued_cost, .. } => accrued_cost,
        _ => unreachable!(),
    };
    let mut expected_root = sub_cost;
    expected_root.add_assign(t5_cost);
    assert_eq!(root_cost, expected_root);
    assert_eq!(end.cost_summary, root_cost);
    assert_eq!(end.cost_summary.material_cost_milli, 1000);
    assert_eq!(end.cost_summary.fixed_cost_milli, 5200);
    assert!(end.cost_summary.total_milli() > 6200);
}

#[test]
fn s11_1_05_mid_hold_and_mid_graph_snapshot_v3_roundtrip_and_replay_determinism() {
    let scenario = ScenarioDef::s11_1_task_graph_gpr_default();
    let mut continuous = World::new(scenario.clone()).unwrap();
    // Advance mid-run while T101 is Active and T4 is in HoldingForEndGate (let's find exact tick where T4 holds!)
    let mut hold_tick = None;
    for tick in 1..=45 {
        continuous.step_tick();
        if matches!(
            find_atomic(&continuous.view(), TaskId(4)).2,
            TaskStatus::HoldingForEndGate { .. }
        ) {
            hold_tick = Some(tick);
            break;
        }
    }
    let hold_t = hold_tick.expect("expected T4 to enter HoldingForEndGate during S11.1 run");
    let snap = continuous.save_snapshot_json().unwrap();
    assert!(snap.contains(SNAPSHOT_SCHEMA_V8));

    let mut restored = World::load_snapshot_json(&snap).unwrap();
    continuous.advance_to(SimTick(60)).unwrap();
    restored.advance_to(SimTick(60)).unwrap();

    assert_eq!(restored.state_digest(), continuous.state_digest());
    assert_eq!(restored.view(), continuous.view());

    let replayed = World::replay(scenario, &[], SimTick(60)).unwrap();
    assert_eq!(replayed.state_digest(), continuous.state_digest());
    assert!(hold_t < 60);
}
