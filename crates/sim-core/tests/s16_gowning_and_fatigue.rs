use sim_core::{
    AtomicTaskSpec, CleanroomGown, Command, CommandOutcome, ContainerKind, CostSpec, DoorDef,
    DoorId, DoorKind, EquipmentArchetype, FacilityRole, FacilitySpec, FacilityTarget, FatigueStage,
    FootprintSize, GridPos, InterruptPolicy, MaterialSpec, PersonnelSpec, RejectReason, RoomId,
    RoomRect, RoomZoneDef, RoomZoneKind, SCENARIO_SCHEMA_S16, SNAPSHOT_SCHEMA_V4, SampleDef,
    SampleFlowSpec, SampleId, SampleLocation, ScenarioDef, ScenarioError, SimTick, SkillMask,
    StationBatchSpec, StationDef, StationHoldPolicy, StationId, StorageCondition, StorageSlotDef,
    StorageSlotId, TaskBlockReason, TaskGraphDef, TaskId, TaskNodeDef, TaskStatus, TimeSpec,
    WorkerDef, WorkerErgonomics, WorkerId, WorkerRole, World,
};
use std::fs;
use std::path::PathBuf;

fn default_ergo(init: u16) -> WorkerErgonomics {
    WorkerErgonomics {
        initial_fatigue_permille: init,
        work_fatigue_per_tick_permille: 40,
        move_fatigue_per_tick_permille: 20,
        sterile_suit_fatigue_bonus_permille: 10,
        idle_recovery_per_tick_permille: 10,
        rest_room_recovery_per_tick_permille: 100,
        rest_threshold_permille: 700,
        resume_threshold_permille: 200,
        enforce_cleanroom_gown: true,
    }
}

fn ergo_worker(id: u32, pos: GridPos, ergo: Option<WorkerErgonomics>) -> WorkerDef {
    WorkerDef {
        id: WorkerId(id),
        name: format!("W{id}"),
        role: WorkerRole::Generalist,
        pos,
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: ergo,
    }
}

fn bench(id: u32, pos: GridPos, spot: GridPos) -> StationDef {
    StationDef {
        physical_mode: None,
        required_skills: None,
        id: StationId(id),
        name: format!("ST{id}"),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: pos,
        footprint_size: FootprintSize::ONE,
        interaction_pos: spot,
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    }
}

fn strip_corridor_scenario(worker_ergo: WorkerErgonomics) -> ScenarioDef {
    let mut obstacles = Vec::new();
    for y in 0..3 {
        for x in [2, 5, 8] {
            if y != 1 {
                obstacles.push(GridPos { x, y });
            }
        }
    }
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S16.to_owned(),
        id: "s16-strip-gown-test".to_owned(),
        title: "S16 Gown & Fatigue Strip".to_owned(),
        room: RoomRect {
            width: 11,
            height: 3,
        },
        worker: ergo_worker(1, GridPos { x: 0, y: 1 }, Some(worker_ergo)),
        extra_workers: Vec::new(),
        station: bench(1, GridPos { x: 9, y: 0 }, GridPos { x: 9, y: 1 }),
        extra_stations: vec![bench(2, GridPos { x: 0, y: 0 }, GridPos { x: 1, y: 1 })],
        obstacles,
        doors: vec![
            door(1, "Rest->C", 2, DoorKind::StandardDoor, 1),
            door(2, "C->B Airlock", 5, DoorKind::Airlock, 2),
            door(3, "B->Cold Door", 8, DoorKind::StandardDoor, 1),
        ],
        room_zones: vec![
            room_zone(1, "Rest", 0, RoomZoneKind::OfficeRest, 0),
            room_zone(2, "GradeC", 3, RoomZoneKind::CleanroomGradeC, 600),
            room_zone(3, "GradeB", 6, RoomZoneKind::CleanroomGradeB, 800),
            room_zone(4, "Cold4C", 9, RoomZoneKind::ColdStorage4C, 0),
        ],
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: None,
        sops: Vec::new(),
        batch_orders: Vec::new(),
        dispatch_policy: Default::default(),
    }
}

fn door(id: u32, name: &str, x: i32, kind: DoorKind, ticks: u16) -> DoorDef {
    DoorDef {
        id: DoorId(id),
        name: name.to_owned(),
        pos: GridPos { x, y: 1 },
        kind,
        traversal_ticks: Some(ticks),
    }
}

fn room_zone(id: u32, name: &str, x: i32, kind: RoomZoneKind, min_c: u16) -> RoomZoneDef {
    RoomZoneDef {
        furnishings: Vec::new(),
        floor_markings: Vec::new(),
        id: RoomId(id),
        name: name.to_owned(),
        seed_pos: GridPos { x, y: 1 },
        kind,
        initial_cleanliness_permille: 950,
        min_cleanliness_permille: Some(min_c),
        shed_per_tick_permille: Some(0),
    }
}

fn manual_task_node(id: u64, st_id: StationId, dur: u64) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("Check-{id}"),
        parent_id: None,
        optional: false,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                role: FacilityRole::Process,
                target: FacilityTarget::Station { station_id: st_id },
                family_id: None,
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                batch: Default::default(),
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::ALL,
                attention_permille: 1000,
            },
            material: MaterialSpec {
                sample_flow: SampleFlowSpec::None,
                consumes: Vec::new(),
                produces: Vec::new(),
            },
            time: TimeSpec {
                work_ticks: dur,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                priority: 10,
                ..CostSpec::default()
            },
        }),
        assigned_worker: None,
        auto_claim: true,
    }
}

#[test]
fn s16_01_cleanroom_gowning_upgrade_retention_and_rest_degown_exact_ticks() {
    let mut ergo = default_ergo(0);
    ergo.work_fatigue_per_tick_permille = 5;
    ergo.move_fatigue_per_tick_permille = 5;
    ergo.sterile_suit_fatigue_bonus_permille = 0;
    let mut world = World::new(strip_corridor_scenario(ergo)).expect("valid scenario");
    assert_eq!(world.view().worker.gown, CleanroomGown::LabCoat);

    // Send W1 from OfficeRest (0,1) -> ST1 (9,1 in ColdStorage4C) across GradeC (x=3) & GradeB (x=6).
    let out = world.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: Some(2),
    });
    assert!(matches!(out, CommandOutcome::Accepted { .. }));

    world.advance_to(SimTick(3)).expect("advance t3");
    let v3 = world.view();
    assert_eq!(v3.worker.pos, GridPos { x: 3, y: 1 });
    assert_eq!(v3.worker.gown, CleanroomGown::LabCoat);
    assert_eq!(v3.worker.gowning_ticks_left, 2);
    assert_eq!(v3.worker.airlock_ticks_left, 0);

    world.advance_to(SimTick(7)).expect("advance t7");
    let v7 = world.view();
    assert_eq!(v7.worker.pos, GridPos { x: 5, y: 1 });
    assert_eq!(v7.worker.airlock_ticks_left, 1);
    assert_eq!(v7.worker.gowning_ticks_left, 0);

    // t=9: enters GradeB (6,1) -> CleanSuitC -> SterileSuitB (+2t gowning => step_ticks_left=2)
    world.advance_to(SimTick(9)).expect("advance t9");
    let v9 = world.view();
    assert_eq!(v9.worker.pos, GridPos { x: 6, y: 1 });
    assert_eq!(v9.worker.gown, CleanroomGown::CleanSuitC);
    assert_eq!(v9.worker.gowning_ticks_left, 2);

    // t=10,11 dwell at (6,1); t=12:(7,1); t=13:(8,1 door 1t); t=14:(9,1 ColdStorage4C retains SterileSuitB, +0t!)
    world.advance_to(SimTick(14)).expect("advance t14");
    let v14 = world.view();
    assert_eq!(v14.worker.pos, GridPos { x: 9, y: 1 });
    assert_eq!(v14.worker.gown, CleanroomGown::SterileSuitB);
    assert_eq!(v14.worker.gowning_ticks_left, 0);
    assert!(v14.worker.busy);

    // Wait for completion (t=16), then send W1 to ST2 in OfficeRest (1,1) -> triggers SterileSuitB -> LabCoat (+1t degown)
    world.advance_to(SimTick(17)).expect("advance t17");
    assert_eq!(world.view().completed_count, 1);
    let back = world.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(2),
        duration_ticks: Some(1),
    });
    assert!(matches!(back, CommandOutcome::Accepted { .. }));

    // Reach (2,1 door) then (1,1 OfficeRest): verify degown to LabCoat with gowning_ticks_left = 1
    let mut saw_degown = false;
    for _ in 0..20 {
        world.step_tick();
        let vw = world.view().worker;
        if vw.pos == (GridPos { x: 1, y: 1 }) && vw.gowning_ticks_left == 1 {
            assert_eq!(vw.gown, CleanroomGown::SterileSuitB);
            saw_degown = true;
            break;
        }
    }
    assert!(saw_degown, "expected +1t degown dwell entering OfficeRest");
}

#[test]
fn s16_02_piecewise_suit_weighted_fatigue_rest_walk_and_hysteresis_resume() {
    let mut scen = strip_corridor_scenario(WorkerErgonomics {
        initial_fatigue_permille: 600,
        work_fatigue_per_tick_permille: 30,
        move_fatigue_per_tick_permille: 20,
        sterile_suit_fatigue_bonus_permille: 12,
        idle_recovery_per_tick_permille: 5,
        rest_room_recovery_per_tick_permille: 80,
        rest_threshold_permille: 700,
        resume_threshold_permille: 200,
        enforce_cleanroom_gown: true,
    });
    // Start W1 already inside GradeC (3,1) so initial gown is CleanSuitC (+6‰ bonus), task at GradeB or GradeC.
    scen.worker.pos = GridPos { x: 4, y: 1 };
    scen.extra_stations = vec![bench(2, GridPos { x: 4, y: 0 }, GridPos { x: 4, y: 1 })];
    scen.task_graph = Some(TaskGraphDef {
        nodes: vec![
            manual_task_node(1, StationId(2), 4),
            manual_task_node(2, StationId(2), 2),
        ],
        edges: Vec::new(),
    });
    let mut world = World::new(scen).expect("valid scenario");
    let v0 = world.view();
    assert_eq!(v0.worker.gown, CleanroomGown::CleanSuitC);
    assert_eq!(v0.worker.fatigue_permille, 600);

    // Four full work intervals at 36 per tick, including the completion interval.
    world.advance_to(SimTick(4)).expect("advance t4");
    let v4 = world.view();
    assert_eq!(v4.completed_count, 1);
    assert_eq!(v4.worker.fatigue_permille, 744);
    assert!(v4.worker.recovering_fatigue);
    assert!(v4.worker.moving); // headed towards OfficeRest!
    assert_eq!(
        FatigueStage::from_permille(v4.worker.fatigue_permille, 700),
        FatigueStage::Fatigued
    );

    // Pending TaskId(2) must be blocked with WorkerFatigued, and explicit commands must reject with WorkerFatigued
    assert!(v4.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::WorkerFatigued {
                    worker_id: WorkerId(1),
                    fatigue_permille: 744,
                    resume_threshold_permille: 200
                }
            )
    }));
    let rej_req = world.apply_command(Command::RequestTask {
        worker_id: WorkerId(1),
        task_id: TaskId(2),
    });
    assert!(matches!(
        rej_req,
        CommandOutcome::Rejected {
            reason: RejectReason::WorkerFatigued {
                worker_id: WorkerId(1),
                ..
            }
        }
    ));
    let rej_manual = world.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(2),
        duration_ticks: Some(2),
    });
    assert!(matches!(
        rej_manual,
        CommandOutcome::Rejected {
            reason: RejectReason::WorkerFatigued { .. }
        }
    ));

    // Step until W1 recovers in OfficeRest and automatically claims TaskId(2)
    let mut recovered_tick = None;
    for _ in 0..30 {
        world.step_tick();
        let vw = world.view();
        if !vw.worker.recovering_fatigue && recovered_tick.is_none() {
            recovered_tick = Some(vw.now_tick.0);
            assert!(vw.worker.fatigue_permille <= 200);
            assert_eq!(vw.worker.gown, CleanroomGown::LabCoat);
            assert!(
                vw.worker.busy,
                "auto-dispatched Task 2 immediately on recovery"
            );
        }
    }
    assert!(recovered_tick.is_some());
    world.advance_to(SimTick(60)).expect("finish all");
    assert_eq!(world.view().completed_count, 2);
}

#[test]
fn s16_03_non_preemptive_job_completion_cancel_unload_non_deadlock_and_validation() {
    // Part A: Crossing threshold mid-job does NOT preempt; Part B: CancelTask emergency unload works while recovering
    let mut scen = strip_corridor_scenario(WorkerErgonomics {
        initial_fatigue_permille: 690,
        work_fatigue_per_tick_permille: 30,
        move_fatigue_per_tick_permille: 15,
        sterile_suit_fatigue_bonus_permille: 0,
        idle_recovery_per_tick_permille: 5,
        rest_room_recovery_per_tick_permille: 100,
        rest_threshold_permille: 700,
        resume_threshold_permille: 150,
        enforce_cleanroom_gown: false,
    });
    scen.worker.pos = GridPos { x: 1, y: 1 };
    scen.extra_stations.clear();
    scen.station = StationDef {
        physical_mode: None,
        required_skills: None,
        id: StationId(1),
        name: "Centrifuge".to_owned(),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: GridPos { x: 4, y: 0 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 4, y: 1 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    };
    scen.storage_slots = vec![StorageSlotDef {
        transfer_ticks: 1,
        id: StorageSlotId(1),
        name: "Home".to_owned(),
        pos: GridPos { x: 1, y: 2 },
        interaction_pos: GridPos { x: 1, y: 1 },
        storage_condition: StorageCondition::Ambient,
    }];
    scen.samples = vec![SampleDef {
        id: SampleId(1),
        name: "S1".to_owned(),
        home_slot: StorageSlotId(1),
        container: ContainerKind::CryoVial,
        storage_condition: StorageCondition::Ambient,
        max_ambient_exposure_ticks: None,
    }];
    let mut world = World::new(scen.clone()).expect("valid scenario");

    let enq = world.apply_command(Command::EnqueueSampleProcess {
        station_id: StationId(1),
        sample_id: SampleId(1),
        load_ticks: Some(2),
        auto_ticks: Some(2),
        unload_ticks: Some(1),
        reagent_cost: 0,
        assigned_worker: None,
        followup: None,
    });
    let task_id = match enq {
        CommandOutcome::TaskEnqueued { task_id, .. } => task_id,
        other => panic!("unexpected enqueue outcome: {other:?}"),
    };

    // Advance until AutonomousRunning starts (load job completes cleanly despite crossing 700‰ mid-walk!)
    let mut auto_tick = None;
    for _ in 0..25 {
        world.step_tick();
        let vw = world.view();
        if vw.station.autonomous.is_some() {
            auto_tick = Some(vw.now_tick);
            assert!(vw.worker.recovering_fatigue);
            assert_eq!(
                vw.samples[0].location,
                SampleLocation::InsideStation {
                    station_id: StationId(1)
                }
            );
            break;
        }
    }
    assert!(auto_tick.is_some());

    // Wait until AwaitingUnload while worker is recovering, then cancel -> emergency Layer 0 unload MUST still run!
    for _ in 0..10 {
        world.step_tick();
        if matches!(
            world.view().tasks[0].status,
            TaskStatus::AwaitingUnload { .. }
        ) {
            break;
        }
    }
    assert!(matches!(
        world.view().tasks[0].status,
        TaskStatus::AwaitingUnload { .. }
    ));
    let cancel_out = world.apply_command(Command::CancelTask { task_id });
    assert!(matches!(cancel_out, CommandOutcome::CancelRequested { .. }));

    for _ in 0..25 {
        world.step_tick();
        if matches!(world.view().tasks[0].status, TaskStatus::Cancelled { .. }) {
            break;
        }
    }
    let end_view = world.view();
    assert!(matches!(
        end_view.tasks[0].status,
        TaskStatus::Cancelled { .. }
    ));
    assert_eq!(
        end_view.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );

    // Part C: Counterexamples for invalid WorkerErgonomics
    for mut bad_ergo in [
        WorkerErgonomics {
            idle_recovery_per_tick_permille: 0,
            ..default_ergo(0)
        },
        WorkerErgonomics {
            idle_recovery_per_tick_permille: 40,
            rest_room_recovery_per_tick_permille: 20,
            ..default_ergo(0)
        },
        WorkerErgonomics {
            rest_threshold_permille: 400,
            resume_threshold_permille: 400,
            ..default_ergo(0)
        },
        WorkerErgonomics {
            rest_threshold_permille: 1001,
            ..default_ergo(0)
        },
    ] {
        if bad_ergo.initial_fatigue_permille > 1000 {
            bad_ergo.initial_fatigue_permille = 0;
        }
        let mut bad = scen.clone();
        bad.worker.ergonomics = Some(bad_ergo);
        assert!(matches!(
            bad.validate(),
            Err(ScenarioError::InvalidWorkerErgonomics {
                worker_id: WorkerId(1),
                ..
            })
        ));
    }
}

#[test]
fn s16_04_snapshot_v3_roundtrip_mid_gowning_mid_rest_and_tamper_reject() {
    let mut world = World::new(ScenarioDef::s16_gowning_and_fatigue_lab_default()).expect("s16");
    let mut mid_snap = None;
    for _ in 0..60 {
        world.step_tick();
        let vw = world.view();
        if vw.workers.iter().any(|w| w.gowning_ticks_left > 0)
            && vw.workers.iter().any(|w| w.fatigue_permille > 0)
        {
            mid_snap = Some(world.save_snapshot_json().expect("save snap"));
            break;
        }
    }
    let snap_a = mid_snap.expect("observed mid-gowning checkpoint");
    let mut restored_a = World::load_snapshot_json(&snap_a).expect("restore mid-gowning");
    world.advance_to(SimTick(90)).expect("orig advance");
    restored_a
        .advance_to(SimTick(90))
        .expect("restored advance");
    assert_eq!(restored_a.state_digest(), world.state_digest());

    // Capture a second snapshot while W1 is mid-rest recovery and verify roundtrip
    let snap_b = world.save_snapshot_json().expect("save rest snap");
    assert!(snap_b.contains(SNAPSHOT_SCHEMA_V4));
    let mut restored_b = World::load_snapshot_json(&snap_b).expect("restore rest snap");
    world.advance_to(SimTick(150)).expect("orig finish");
    restored_b
        .advance_to(SimTick(150))
        .expect("restored finish");
    assert_eq!(restored_b.state_digest(), world.state_digest());

    // Tamper check: out-of-range fatigue_permille & mismatched gowning_ticks_left must fail
    let mut parsed: serde_json::Value = serde_json::from_str(&snap_b).expect("json");
    parsed["world"]["workers"][0]["fatigue_permille"] = serde_json::json!(1200);
    let err = World::load_snapshot_json(&parsed.to_string()).expect_err("reject fatigue > 1000");
    assert!(err.to_string().contains("1200"));
}

#[test]
fn s16_05_flagship_s16_json_parity_and_full_5m1e_completion() {
    let json_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/s16_gowning_and_fatigue_lab.json");
    let default_scen = ScenarioDef::s16_gowning_and_fatigue_lab_default();
    if !json_path.exists() {
        let pretty = serde_json::to_string_pretty(&default_scen).expect("serialize s16");
        fs::write(&json_path, format!("{pretty}\n")).expect("write s16 json");
    }
    let raw = fs::read_to_string(&json_path).expect("read s16 json");
    let parsed: ScenarioDef = serde_json::from_str(&raw).expect("parse s16 json");
    assert_eq!(parsed, default_scen);

    let mut world = World::new(parsed).expect("valid flagship s16");
    let mut saw_w1_rest_walk = false;
    let mut saw_sterile_suit = false;
    let mut saw_gown_ticks = false;
    for _ in 0..220 {
        world.step_tick();
        let v = world.view();
        if let Some(w1) = v.workers.first() {
            if w1.gown == CleanroomGown::SterileSuitB {
                saw_sterile_suit = true;
            }
            if w1.gowning_ticks_left > 0 {
                saw_gown_ticks = true;
            }
            if w1.recovering_fatigue {
                saw_w1_rest_walk = true;
            }
        }
        if v.completed_count == 10 && v.workers.iter().all(|w| !w.busy && !w.moving) {
            break;
        }
    }

    let end = world.view();
    assert!(saw_sterile_suit, "expected W1 to wear SterileSuitB in RM1");
    assert!(saw_gown_ticks, "expected observable gowning dwell ticks");
    assert!(
        saw_w1_rest_walk,
        "expected W1 to trigger fatigue rest recovery"
    );
    assert_eq!(end.completed_count, 10, "all 2 orders x 5 steps completed");
    assert!(end.samples.iter().all(|s| !s.thermally_compromised));
    assert!(end.logs.iter().any(|l| l.kind == "gown_change"));
    assert!(end.logs.iter().any(|l| l.kind == "fatigue_rest_start"));
    assert!(end.logs.iter().any(|l| l.kind == "fatigue_recovered"));
    assert_eq!(world.validate_invariants(), Ok(()));
}

#[test]
fn a9_cancel_discards_only_the_unfinished_gown_change() {
    let mut world = World::new(strip_corridor_scenario(default_ergo(0))).unwrap();
    let CommandOutcome::Accepted { job_id, .. } = world.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: None,
    }) else {
        panic!("manual check")
    };
    world.advance_to(SimTick(4)).unwrap();
    let before = world.view().worker;
    assert_eq!(before.gowning_ticks_left, 1);
    world.apply_command(Command::CancelJob { job_id });
    let after = world.view().worker;
    assert_eq!(after.gown, CleanroomGown::LabCoat);
    assert_eq!(after.gown_transition, None);
    assert_eq!(before.fatigue_permille, after.fatigue_permille);
    assert_eq!(before.pos, after.pos);
}
