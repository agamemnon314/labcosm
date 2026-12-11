use sim_core::{
    AtomicTaskSpec, Command, CostSpec, FacilitySpec, FacilityTarget, GridPos, InterruptPolicy,
    MaterialSpec, PersonnelSpec, RoomRect, SCENARIO_SCHEMA_S11, SNAPSHOT_SCHEMA_V8, SampleDef,
    SampleFlowSpec, SampleId, SampleLocation, ScenarioDef, SimTick, SkillMask, StationDef,
    StationHoldPolicy, StationId, StorageSlotDef, StorageSlotId, TaskBlockReason, TaskGraphDef,
    TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec, UNLOAD_ATTENTION_PERMILLE, WorkerDef,
    WorkerId, World, WorldView,
};

fn semi_station(id: u32, x: i32) -> StationDef {
    StationDef {
        id: StationId(id),
        name: format!("Stn-{id}"),
        footprint_pos: GridPos { x, y: 1 },
        interaction_pos: GridPos { x, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 6,
        ..StationDef::default()
    }
}

fn semi_node(id: u64, st_id: u32, auto_ticks: u64, release_tick: u64, att: u16) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Semi-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(st_id),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::ALL,
                attention_permille: att,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 1,
                auto_ticks,
                unload_ticks: 0,
                release_tick: SimTick(release_tick),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec::default(),
        }),
    }
}

fn sample_run_node(id: u64, st_id: u32, sample_id: u32, auto_ticks: u64) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("SampleRun-{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(st_id),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::ALL,
                attention_permille: 0,
            },
            material: MaterialSpec {
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(sample_id),
                    source_station: None,
                    followup: None,
                },
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 1,
                auto_ticks,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec::default(),
        }),
    }
}

fn unbound_node(
    id: u64,
    work_ticks: u64,
    release_tick: u64,
    priority: i32,
    policy: InterruptPolicy,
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
                interrupt_policy: policy,
            },
            cost: CostSpec {
                priority,
                ..CostSpec::default()
            },
        }),
    }
}

fn attention_scenario(att_each: u16) -> ScenarioDef {
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: format!("s11_4_att_{att_each}"),
        title: "Supervision vs unload attention".to_owned(),
        room: RoomRect {
            width: 8,
            height: 5,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 2, y: 2 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: semi_station(1, 1),
        extra_stations: vec![semi_station(2, 3), semi_station(3, 4)],
        obstacles: Vec::new(),
        storage_slots: vec![StorageSlotDef {
            id: StorageSlotId(1),
            name: "Rack-1".to_owned(),
            pos: GridPos { x: 2, y: 1 },
            interaction_pos: GridPos { x: 2, y: 2 },
            ..StorageSlotDef::default()
        }],
        samples: vec![SampleDef {
            id: SampleId(1),
            name: "SMP-1".to_owned(),
            home_slot: StorageSlotId(1),
            ..SampleDef::default()
        }],
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![
                sample_run_node(1, 1, 1, 10),
                semi_node(2, 2, 14, 2, att_each),
                semi_node(3, 3, 18, 5, att_each),
            ],
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    }
}

fn atomic_status(view: &WorldView, id: TaskId) -> &TaskStatus {
    view.task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic {
                id: nid, status, ..
            } if *nid == id => Some(status),
            _ => None,
        })
        .expect("task node exists")
}

#[test]
fn s11_4_04_supervision_attention_blocks_1000_permille_worker_from_unload_but_allows_800_permille()
{
    assert_eq!(UNLOAD_ATTENTION_PERMILLE, 200);

    // Sub-case A: 500 + 500 = 1000‰ blocks normal unload until T2 completes at t=19.
    let mut world_1000 = World::new(attention_scenario(500)).unwrap();
    world_1000.advance_to(SimTick(12)).unwrap();
    let v12 = world_1000.view();
    assert_eq!(v12.workers[0].active_attention_permille, 1000);
    assert!(!v12.workers[0].busy);
    assert!(matches!(
        atomic_status(&v12, TaskId(1)),
        TaskStatus::AwaitingUnload { .. }
    ));
    assert!(v12.task_blocks.iter().any(|b| {
        b.task_id == TaskId(1)
            && matches!(
                b.reason,
                TaskBlockReason::WorkerAttentionExceeded {
                    required_permille: 200,
                    available_permille: 0,
                }
            )
    }));

    world_1000.advance_to(SimTick(19)).unwrap();
    let v19 = world_1000.view();
    assert_eq!(v19.workers[0].active_attention_permille, 700);
    assert!(matches!(
        atomic_status(&v19, TaskId(1)),
        TaskStatus::InProgress { .. }
    ));

    world_1000.advance_to(SimTick(30)).unwrap();
    assert_eq!(world_1000.view().completed_count, 3);

    // Sub-case B1: 400 + 400 = 800‰ leaves 200‰ headroom -> normal unload runs immediately at t=12!
    let mut world_800 = World::new(attention_scenario(400)).unwrap();
    world_800.advance_to(SimTick(12)).unwrap();
    let v800 = world_800.view();
    assert_eq!(v800.workers[0].active_attention_permille, 1000);
    assert!(matches!(
        atomic_status(&v800, TaskId(1)),
        TaskStatus::InProgress { .. }
    ));

    // Sub-case B2: CancelTask while at 1000‰ supervision triggers 0‰ cancelling unload without deadlock!
    let mut world_cancel = World::new(attention_scenario(500)).unwrap();
    world_cancel.advance_to(SimTick(12)).unwrap();
    world_cancel.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(
        atomic_status(&world_cancel.view(), TaskId(1)),
        TaskStatus::Cancelling { .. }
    ));
    world_cancel.advance_to(SimTick(17)).unwrap();
    assert_eq!(
        world_cancel.view().samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert!(matches!(
        atomic_status(&world_cancel.view(), TaskId(1)),
        TaskStatus::Cancelled { .. }
    ));
}

#[test]
fn s11_4_05_unified_cross_category_utility_prevents_station_hijack_after_unbound_preemption() {
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: "s11_4_05".to_owned(),
        title: "Cross-category utility prevents hijack".to_owned(),
        room: RoomRect {
            width: 8,
            height: 5,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 1, y: 2 },
            skills: SkillMask::ALL,
            ..WorkerDef::default()
        },
        extra_workers: Vec::new(),
        station: semi_station(1, 2),
        extra_stations: vec![semi_station(2, 1)],
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![unbound_node(1, 8, 0, -1, InterruptPolicy::PreemptResume)],
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    };

    let mut world = World::new(scenario).unwrap();
    world.advance_to(SimTick(3)).unwrap();
    // Enqueue both a low-priority free StationTask (Station 2, priority=0) and urgent UnboundTask (priority=3).
    world.apply_command(Command::EnqueueTaskGraph {
        graph: TaskGraphDef {
            nodes: vec![
                TaskNodeDef::Atomic {
                    id: TaskId(1),
                    name: "LowStation".to_owned(),
                    parent_id: None,
                    optional: false,
                    assigned_worker: None,
                    auto_claim: true,
                    spec: Box::new(AtomicTaskSpec {
                        facility: FacilitySpec {
                            target: FacilityTarget::Station {
                                station_id: StationId(2),
                            },
                            ..FacilitySpec::default()
                        },
                        personnel: PersonnelSpec::default(),
                        material: MaterialSpec::default(),
                        time: TimeSpec {
                            watch_until_confirmation: false,
                            work_ticks: 3,
                            auto_ticks: 0,
                            unload_ticks: 0,
                            release_tick: SimTick(3),
                            due_tick: None,
                            interrupt_policy: InterruptPolicy::NonPreemptive,
                        },
                        cost: CostSpec {
                            priority: 0,
                            ..CostSpec::default()
                        },
                    }),
                },
                unbound_node(2, 2, 3, 3, InterruptPolicy::NonPreemptive),
            ],
            edges: Vec::new(),
        },
    });

    let v3 = world.view();
    assert!(matches!(
        atomic_status(&v3, TaskId(1)),
        TaskStatus::Suspended {
            work_progress_ticks: 3,
            ..
        }
    ));
    assert!(matches!(
        atomic_status(&v3, TaskId(3)),
        TaskStatus::InProgress { .. }
    ));
    assert!(matches!(atomic_status(&v3, TaskId(2)), TaskStatus::Pending));

    world.advance_to(SimTick(15)).unwrap();
    let end = world.view();
    assert_eq!(end.completed_count, 3);
    assert_eq!(end.completions[0].task_id, Some(TaskId(3)));
    assert_eq!(end.completions[1].task_id, Some(TaskId(2)));
    assert_eq!(end.completions[2].task_id, Some(TaskId(1)));
}

#[test]
fn s11_4_06_mid_suspended_mid_tray_and_mid_supervision_snapshot_v3_roundtrips() {
    // 1) Mid-supervision + 200‰ unload roundtrip
    let s_att = attention_scenario(400);
    let mut w_att = World::new(s_att.clone()).unwrap();
    w_att.advance_to(SimTick(12)).unwrap();
    let snap_att = w_att.save_snapshot_json().unwrap();
    assert!(snap_att.contains(SNAPSHOT_SCHEMA_V8));
    let mut restored_att = World::load_snapshot_json(&snap_att).unwrap();
    w_att.advance_to(SimTick(28)).unwrap();
    restored_att.advance_to(SimTick(28)).unwrap();
    assert_eq!(restored_att.state_digest(), w_att.state_digest());
    let replay_att = World::replay(s_att, &[], SimTick(28)).unwrap();
    assert_eq!(replay_att.state_digest(), w_att.state_digest());

    // 2) Mid-Suspended + Mid-Tray roundtrips via flagship scenario
    let flagship = ScenarioDef::s11_3_bioprocess_flagship_default();
    let mut w_flag = World::new(flagship.clone()).unwrap();
    let mut snap_tray = None;
    let mut snap_susp = None;
    for _ in 1..=150 {
        w_flag.step_tick();
        let v = w_flag.view();
        if snap_tray.is_none() && v.workers[0].carried_samples.len() >= 2 {
            snap_tray = Some(w_flag.save_snapshot_json().unwrap());
        }
        if snap_susp.is_none()
            && v.tasks
                .iter()
                .any(|t| matches!(t.status, TaskStatus::Suspended { .. }))
        {
            snap_susp = Some(w_flag.save_snapshot_json().unwrap());
        }
    }
    for snap in [
        snap_tray.expect("saw multi-sample CarryTray state"),
        snap_susp.expect("saw TaskStatus::Suspended state"),
    ] {
        let mut restored = World::load_snapshot_json(&snap).unwrap();
        let remain = 160u64.saturating_sub(restored.view().now_tick.0);
        for _ in 0..remain {
            restored.step_tick();
        }
        let mut continuous = World::new(flagship.clone()).unwrap();
        continuous.advance_to(SimTick(160)).unwrap();
        assert_eq!(restored.state_digest(), continuous.state_digest());
    }
}
