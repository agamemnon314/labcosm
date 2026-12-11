use sim_core::{
    AtomicTaskSpec, CostSpec, FacilitySpec, FacilityTarget, GridPos, InterruptPolicy, MachineState,
    MaterialSpec, PersonnelSpec, RoomRect, SCENARIO_SCHEMA_S11, SNAPSHOT_SCHEMA_V8, SampleLocation,
    ScenarioDef, SimTick, SkillMask, StationDef, StationHoldPolicy, StationId, StorageSlotId,
    TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef, TaskNodeView, TaskStatus, TimeSpec,
    WorkerDef, WorkerId, World,
};

fn semi_attended_station(id: u32, x: i32) -> StationDef {
    StationDef {
        id: StationId(id),
        name: format!("AutoStn-{id}"),
        footprint_pos: GridPos { x, y: 1 },
        interaction_pos: GridPos { x, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 6,
        ..StationDef::default()
    }
}

fn semi_attended_node(id: u64, st_id: u32, auto_ticks: u64, release_tick: u64) -> TaskNodeDef {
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
                attention_permille: 400,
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

#[test]
fn s11_3_04_semi_attended_attention_permille_runs_two_400_tasks_and_blocks_third_until_free() {
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: "semi_attended".to_owned(),
        title: "Semi-attended attention budget".to_owned(),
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
        station: semi_attended_station(1, 1),
        extra_stations: vec![semi_attended_station(2, 2), semi_attended_station(3, 3)],
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef {
            nodes: vec![
                semi_attended_node(1, 1, 6, 0),
                semi_attended_node(2, 2, 6, 1),
                semi_attended_node(3, 3, 4, 3),
            ],
            edges: Vec::new(),
        }),
        ..ScenarioDef::default()
    };

    let mut world = World::new(scenario).unwrap();
    // t=3: T1 [1,7) and T2 [3,9) both hold 400‰ attention on W1 (800‰ total); T3 needs 400‰ -> blocked!
    world.advance_to(SimTick(4)).unwrap();
    let v4 = world.view();
    assert_eq!(v4.workers[0].active_attention_permille, 800);
    assert!(v4.task_blocks.iter().any(|b| {
        b.task_id == TaskId(3)
            && matches!(
                b.reason,
                TaskBlockReason::WorkerAttentionExceeded {
                    required_permille: 400,
                    available_permille: 200,
                }
            )
    }));

    // t=7: T1 finishes -> frees 400‰ -> T3 starts immediately! All 3 finish cleanly.
    world.advance_to(SimTick(16)).unwrap();
    let end = world.view();
    assert_eq!(end.completed_count, 3);
    assert_eq!(end.workers[0].active_attention_permille, 0);
}

#[test]
fn s11_3_05_flagship_bioprocess_completes_mid_preempt_snapshot_v3_roundtrips_and_rejects_tray_overflow()
 {
    let scenario_json: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s11_3_bioprocess_flagship.json"
    ))
    .expect("s11_3_bioprocess_flagship.json parses");
    let default_scenario = ScenarioDef::s11_3_bioprocess_flagship_default();

    let mut world = World::new(scenario_json).unwrap();
    let default_world = World::new(default_scenario.clone()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    let mut preempted_tick = None;
    for tick in 1..=150 {
        world.step_tick();
        world.validate_invariants().unwrap();
        let v = world.view();
        if preempted_tick.is_none() && v.logs.iter().any(|l| l.kind == "job_preempted") {
            preempted_tick = Some(tick);
        }
    }

    let preempt_t = preempted_tick.expect("expected T11 report to be preempted cleanly during run");
    let end = world.view();
    assert_eq!(end.completed_count, 11);
    assert_eq!(end.cancelled_count, 0);
    assert!(matches!(
        end.stations[2].machine_state,
        MachineState::CleanReady
    ));
    for (idx, smp) in end.samples.iter().enumerate() {
        assert_eq!(
            smp.location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(idx as u32 + 1)
            }
        );
    }
    let t11 = end
        .task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic {
                id: TaskId(11),
                started_tick,
                completed_tick,
                status: TaskStatus::Completed { .. },
                work_progress_ticks,
                ..
            } => Some((
                started_tick.unwrap(),
                completed_tick.unwrap(),
                *work_progress_ticks,
            )),
            _ => None,
        })
        .expect("T11 completed");
    assert!(t11.1.0 - t11.0.0 > 18 && t11.2 > 0);

    // Mid-preempt SNAPSHOT_SCHEMA_V8 roundtrip & replay determinism
    let mut cont = World::new(default_scenario.clone()).unwrap();
    cont.advance_to(SimTick(preempt_t)).unwrap();
    let snap = cont.save_snapshot_json().unwrap();
    assert!(snap.contains(SNAPSHOT_SCHEMA_V8));
    let mut restored = World::load_snapshot_json(&snap).unwrap();
    cont.advance_to(SimTick(150)).unwrap();
    restored.advance_to(SimTick(150)).unwrap();
    assert_eq!(restored.state_digest(), cont.state_digest());
    let replayed = World::replay(default_scenario, &[], SimTick(150)).unwrap();
    assert_eq!(replayed.state_digest(), cont.state_digest());

    // Tamper snapshot so carried sample count exceeds tray_capacity -> rejected!
    let mut carry_world = World::new(ScenarioDef::s11_3_bioprocess_flagship_default()).unwrap();
    let mut carry_tick = None;
    for t in 1..=30 {
        carry_world.step_tick();
        if carry_world.view().workers[0].carried_samples.len() == 3 {
            carry_tick = Some(t);
            break;
        }
    }
    assert!(carry_tick.is_some());
    let valid_snap = carry_world.save_snapshot_json().unwrap();
    let tampered = valid_snap.replacen("\"tray_capacity\": 3", "\"tray_capacity\": 2", 1);
    assert_ne!(tampered, valid_snap);
    assert!(World::load_snapshot_json(&tampered).is_err());
}

#[test]
fn a14_supervision_uses_attention_and_work_time() {
    use sim_core::{ActionBlock, Command, CommandOutcome, RejectReason};
    let mut sc = ScenarioDef::s17_physical();
    sc.storage_slots.clear();
    sc.samples.clear();
    sc.station = semi_attended_station(1, 1);
    sc.extra_stations = vec![semi_attended_station(2, 2)];
    sc.worker.skills = SkillMask::ALL;
    sc.worker.pos = sc.station.interaction_pos;
    sc.worker.ergonomics = Some(sim_core::WorkerErgonomics {
        initial_fatigue_permille: 0,
        work_fatigue_per_tick_permille: 40,
        move_fatigue_per_tick_permille: 20,
        sterile_suit_fatigue_bonus_permille: 10,
        idle_recovery_per_tick_permille: 10,
        rest_room_recovery_per_tick_permille: 100,
        rest_threshold_permille: 700,
        resume_threshold_permille: 200,
        enforce_cleanroom_gown: true,
    });
    sc.task_graph = Some(TaskGraphDef {
        nodes: vec![semi_attended_node(1, 1, 6, 0)],
        edges: vec![],
    });
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(1)).unwrap();
    let setup = w.view().worker;
    assert_eq!(setup.active_attention_permille, 400);
    assert!(matches!(
        w.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(1),
            station_id: StationId(2),
            duration_ticks: None
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked {
                reason: ActionBlock::AttentionExceeded
            }
        }
    ));
    w.advance_to(SimTick(3)).unwrap();
    assert_eq!(
        w.view().worker.fatigue_permille,
        setup.fatigue_permille + 80
    );
    assert_eq!(w.view().worker.pos, setup.pos);
}
