use sim_core::{
    AtomicTaskSpec, Command, CommandOutcome, CostSpec, DispatchPolicy, FacilitySpec,
    FacilityTarget, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec, RejectReason, RoomRect,
    SCENARIO_SCHEMA_S11, SNAPSHOT_SCHEMA_V8, ScenarioDef, ScenarioError, ShiftSchedule,
    ShiftWindow, SimTick, SkillMask, StationBatchSpec, StationDef, StationId, TaskBlockReason,
    TaskGraphDef, TaskId, TaskNodeDef, TaskStatus, TimeSpec, WorkerDef, WorkerId, World,
};

fn make_shift_worker(id: u32, pos: GridPos, shift: Option<ShiftSchedule>) -> WorkerDef {
    WorkerDef {
        id: WorkerId(id),
        name: format!("W{id}"),
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift,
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

fn atomic_task(
    id: u64,
    worker_count: u8,
    work_ticks: u64,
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
                    station_id: StationId(1),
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
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy,
            },
            cost: CostSpec {
                priority: 100,
                ..CostSpec::default()
            },
        }),
    }
}

fn shift_scenario(id: &str, workers: Vec<WorkerDef>, nodes: Vec<TaskNodeDef>) -> ScenarioDef {
    let mut iter = workers.into_iter();
    let worker = iter.next().expect("primary worker");
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: id.to_owned(),
        title: id.to_owned(),
        room: RoomRect {
            width: 10,
            height: 6,
        },
        worker,
        extra_workers: iter.collect(),
        station: make_station(1, GridPos { x: 1, y: 1 }, GridPos { x: 1, y: 2 }),
        extra_stations: Vec::new(),
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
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
fn s12_04a_shift_handoff_and_nonpreemptive_safe_finish() {
    let day = Some(ShiftSchedule {
        cycle_ticks: 8,
        on_duty: vec![ShiftWindow {
            start_tick: 0,
            end_tick: 4,
        }],
    });
    let night = Some(ShiftSchedule {
        cycle_ticks: 8,
        on_duty: vec![ShiftWindow {
            start_tick: 4,
            end_tick: 8,
        }],
    });

    // PreemptResume day->night handoff at t=4 preserves 4 ticks of work progress.
    let sc_a = shift_scenario(
        "s12-04-handoff",
        vec![
            make_shift_worker(1, GridPos { x: 1, y: 2 }, day.clone()),
            make_shift_worker(2, GridPos { x: 1, y: 2 }, night),
        ],
        vec![atomic_task(1, 1, 6, InterruptPolicy::PreemptResume)],
    );
    let mut world_a = World::new(sc_a).expect("valid");
    world_a.advance_to(SimTick(4)).expect("shift boundary t=4");
    let v4 = world_a.view();
    assert!(!v4.workers[0].on_duty && v4.workers[1].on_duty);
    assert!(!v4.workers[0].busy);
    assert!(matches!(
        v4.tasks[0].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(2),
            ..
        }
    ));
    assert_eq!(v4.workers[1].ticks_remaining, 2);
    world_a.advance_to(SimTick(6)).expect("finish by t=6");
    assert!(matches!(
        world_a.view().tasks[0].status,
        TaskStatus::Completed {
            worker_id: WorkerId(2),
            completed_tick: SimTick(6),
            ..
        }
    ));

    // NonPreemptive finishes safely across shift end without interruption.
    let sc_b = shift_scenario(
        "s12-04-np",
        vec![make_shift_worker(1, GridPos { x: 1, y: 2 }, day)],
        vec![atomic_task(1, 1, 6, InterruptPolicy::NonPreemptive)],
    );
    let mut world_b = World::new(sc_b).expect("valid");
    world_b.advance_to(SimTick(4)).expect("shift end");
    assert!(world_b.view().workers[0].busy);
    world_b.advance_to(SimTick(6)).expect("safe finish");
    assert!(matches!(
        world_b.view().tasks[0].status,
        TaskStatus::Completed {
            worker_id: WorkerId(1),
            completed_tick: SimTick(6),
            ..
        }
    ));
}

#[test]
fn s12_04b_off_shift_block_wakeup_and_manual_reject() {
    let night = Some(ShiftSchedule {
        cycle_ticks: 8,
        on_duty: vec![ShiftWindow {
            start_tick: 4,
            end_tick: 8,
        }],
    });
    let sc_c = shift_scenario(
        "s12-04-offduty",
        vec![make_shift_worker(1, GridPos { x: 1, y: 2 }, night)],
        vec![atomic_task(1, 1, 2, InterruptPolicy::NonPreemptive)],
    );
    let mut world_c = World::new(sc_c).expect("valid");
    let vc0 = world_c.view();
    assert!(!vc0.workers[0].on_duty);
    assert!(vc0.task_blocks.iter().any(|b| matches!(
        b.reason,
        TaskBlockReason::WorkerOffShift {
            next_on_duty_tick: Some(SimTick(4))
        }
    )));
    let rej_manual = world_c.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: Some(2),
    });
    assert!(matches!(
        rej_manual,
        CommandOutcome::Rejected {
            reason: RejectReason::WorkerOffShift {
                worker_id: WorkerId(1),
                next_on_duty_tick: Some(SimTick(4)),
            }
        }
    ));
    let rej_req = world_c.apply_command(Command::RequestTask {
        worker_id: WorkerId(1),
        task_id: TaskId(1),
    });
    assert!(matches!(
        rej_req,
        CommandOutcome::Rejected {
            reason: RejectReason::WorkerOffShift {
                worker_id: WorkerId(1),
                next_on_duty_tick: Some(SimTick(4)),
            }
        }
    ));
    world_c.advance_to(SimTick(4)).expect("shift wakeup at t=4");
    assert!(matches!(
        world_c.view().tasks[0].status,
        TaskStatus::InProgress {
            worker_id: WorkerId(1),
            ..
        }
    ));
    world_c.advance_to(SimTick(6)).expect("complete at t=6");
    assert!(matches!(
        world_c.view().tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(6),
            ..
        }
    ));
}

#[test]
fn s12_05a_flagship_scenario_snapshot_and_replay() {
    let from_json: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/s12_coop_shift_lab.json"))
            .expect("parse s12 json");
    assert_eq!(from_json, ScenarioDef::s12_coop_shift_lab_default());

    let mut continuous = World::new(from_json.clone()).expect("valid s12 world");
    continuous.advance_to(SimTick(2)).expect("mid barrier");
    let snap_t2 = continuous.save_snapshot_json().expect("save t=2");
    assert!(snap_t2.contains(SNAPSHOT_SCHEMA_V8));
    let mut restored_t2 = World::load_snapshot_json(&snap_t2).expect("load t=2");

    continuous.advance_to(SimTick(12)).expect("shift handoff");
    let snap_t12 = continuous.save_snapshot_json().expect("save t=12");
    let mut restored_t12 = World::load_snapshot_json(&snap_t12).expect("load t=12");

    continuous.advance_to(SimTick(30)).expect("end");
    restored_t2.advance_to(SimTick(30)).expect("end t2");
    restored_t12.advance_to(SimTick(30)).expect("end t12");

    let vc = continuous.view();
    assert!(
        vc.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
    );
    assert_eq!(vc.reagent_catalog[0].in_stock, 3);
    assert_eq!(vc.reagent_catalog[0].total_consumed, 1);
    assert_eq!(continuous.state_digest(), restored_t2.state_digest());
    assert_eq!(continuous.state_digest(), restored_t12.state_digest());

    let replayed = World::replay(from_json, continuous.command_log(), SimTick(30))
        .expect("replay determinism");
    assert_eq!(replayed.state_digest(), continuous.state_digest());
}

#[test]
fn s12_05b_invalid_shift_and_coop_count_rejected() {
    let bad_cycle = shift_scenario(
        "bad-cycle",
        vec![make_shift_worker(
            1,
            GridPos { x: 1, y: 2 },
            Some(ShiftSchedule {
                cycle_ticks: 0,
                on_duty: vec![ShiftWindow {
                    start_tick: 0,
                    end_tick: 1,
                }],
            }),
        )],
        Vec::new(),
    );
    assert!(matches!(
        bad_cycle.validate(),
        Err(ScenarioError::InvalidShiftSchedule { .. })
    ));

    let bad_window = shift_scenario(
        "bad-window",
        vec![make_shift_worker(
            1,
            GridPos { x: 1, y: 2 },
            Some(ShiftSchedule {
                cycle_ticks: 10,
                on_duty: vec![ShiftWindow {
                    start_tick: 5,
                    end_tick: 12,
                }],
            }),
        )],
        Vec::new(),
    );
    assert!(matches!(
        bad_window.validate(),
        Err(ScenarioError::InvalidShiftSchedule { .. })
    ));

    let bad_count = shift_scenario(
        "bad-count",
        vec![
            make_shift_worker(1, GridPos { x: 1, y: 2 }, None),
            make_shift_worker(2, GridPos { x: 2, y: 2 }, None),
        ],
        vec![atomic_task(1, 4, 2, InterruptPolicy::NonPreemptive)],
    );
    assert!(matches!(
        bad_count.validate(),
        Err(ScenarioError::InvalidTaskGraph { .. })
    ));
}
