use sim_core::{
    Command, CommandOutcome, FollowupStep, GridPos, InitialTaskDef, RoomRect, SCENARIO_SCHEMA_S10,
    SampleDef, SampleId, SampleLocation, ScenarioDef, SimTick, StationDef, StationId,
    StorageSlotDef, StorageSlotId, TaskBlockReason, TaskId, TaskStatus, WorkerDef, WorkerId, World,
};

#[test]
fn s10_01_two_station_pipeline_completes_both_samples_a_then_b_and_returns_home() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s10_two_station_pipeline.json"
    ))
    .expect("s10 pipeline json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s10_pipeline_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    let mut saw_smp1_in_s1 = false;
    let mut saw_smp1_in_s2 = false;
    let mut order_ok = false;

    for _ in 0..45 {
        let v = world.view();
        assert_eq!(v.stations.len(), 2);
        match v.samples[0].location {
            SampleLocation::InsideStation {
                station_id: StationId(1),
            } => saw_smp1_in_s1 = true,
            SampleLocation::InsideStation {
                station_id: StationId(2),
            } if saw_smp1_in_s1 => {
                saw_smp1_in_s2 = true;
                order_ok = true;
            }
            _ => {}
        }
        world.step_tick();
    }

    assert!(saw_smp1_in_s1 && saw_smp1_in_s2 && order_ok);
    let end = world.view();
    assert_eq!(end.completed_count, 4);
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
}

#[test]
fn s10_02_downstream_busy_creates_upstream_output_backpressure_then_cascades_open() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s10_downstream_backpressure.json"
    ))
    .expect("s10 backpressure json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s10_backpressure_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    // t=0..7: W1 takes SMP1 to S1 (4 walk + 1 load + 2 auto = finishes Step A at t=7)
    // Meanwhile W2 runs autonomous check on S2 for 1+10 = [0,11).
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(
        v7.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(v7.stations[0].output_sample, Some(SampleId(1)));
    assert!(v7.stations[0].is_busy);
    assert!(v7.stations[1].is_busy);

    world.advance_to(SimTick(10)).unwrap();
    let v10 = world.view();
    assert_eq!(
        v10.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(
        v10.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(matches!(v10.tasks[2].status, TaskStatus::Pending));
    assert!(matches!(v10.tasks[3].status, TaskStatus::Pending));
    assert!(v10.task_blocks.iter().any(|b| {
        b.task_id == TaskId(4)
            && matches!(
                b.reason,
                TaskBlockReason::DownstreamStationBusy {
                    station_id: StationId(2)
                }
            )
    }));
    assert!(v10.task_blocks.iter().any(|b| {
        b.task_id == TaskId(3)
            && matches!(
                b.reason,
                TaskBlockReason::StationOutputBlocked {
                    station_id: StationId(1),
                    blocking_sample: SampleId(1)
                }
            )
    }));

    world.advance_to(SimTick(11)).unwrap();
    let v11 = world.view();
    assert!(
        v11.workers[0].busy || v11.workers[1].busy,
        "An idle worker must immediately start transferring SMP1 from S1 to S2 at t=11"
    );
    assert!(
        v11.stations[1].is_busy,
        "S2 must be reserved immediately by T4 at t=11"
    );

    world.advance_to(SimTick(45)).unwrap();
    let end = world.view();
    assert_eq!(end.completed_count, 5);
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(end.task_blocks.is_empty());
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
}

#[test]
fn s10_03_save_restore_during_backpressure_matches_continuous_cascade() {
    let mut continuous = World::new(ScenarioDef::s10_backpressure_default()).unwrap();
    continuous.advance_to(SimTick(9)).unwrap();
    let snap = continuous.save_snapshot_json().unwrap();
    continuous.advance_to(SimTick(45)).unwrap();

    let mut restored = World::load_snapshot_json(&snap).unwrap();
    assert_eq!(
        restored.view().samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(restored.view().workers[1].id, WorkerId(2));
    restored.advance_to(SimTick(45)).unwrap();

    assert_eq!(continuous.state_digest(), restored.state_digest());
    assert_eq!(restored.view().completed_count, 5);
}

#[test]
fn s10_04_cancel_pending_followup_safely_unloads_upstream_sample_and_frees_station_a() {
    let mut world = World::new(ScenarioDef::s10_backpressure_default()).unwrap();
    for _ in 0..8 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }
    let v8 = world.view();
    assert_eq!(
        v8.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert!(matches!(v8.tasks[3].status, TaskStatus::Pending));

    // Cancel Pending downstream task T4 while SMP1 is sitting in S1 output!
    let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(4) });
    assert!(matches!(
        outcome,
        CommandOutcome::CancelRequested {
            task_id: TaskId(4),
            ..
        }
    ));

    for _ in 8..45 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }

    let end = world.view();
    assert!(
        matches!(end.tasks[3].status, TaskStatus::Cancelled { .. }),
        "T4 should finish safe unload and transition to Cancelled, got {:?}",
        end.tasks[3].status
    );
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
    assert_eq!(end.stations[0].output_sample, None);
    assert_eq!(end.completed_count, 4); // T1, T2, T3, and T3's followup
}

#[test]
fn s10_05_cancel_in_progress_followup_before_pickup_also_unloads_upstream_sample() {
    let mut scenario = ScenarioDef::s10_pipeline_default();
    // Put W1 at S2 (6,2) and W2 at (1,3), assign T1 to W2, and keep only T1 so W1 is idle at (6,2)
    // when S1 finishes T1 and must walk 2 cells to S1 to pick up SMP1 for followup T2.
    scenario.worker.pos = GridPos { x: 6, y: 2 };
    scenario.extra_workers[0].pos = GridPos { x: 1, y: 3 };
    scenario.initial_tasks.truncate(1);
    scenario.initial_tasks[0].assigned_worker = Some(WorkerId(2));

    let mut world = World::new(scenario).unwrap();
    let mut cancelled_pre_pickup = false;
    for _ in 0..20 {
        world.step_tick();
        world.validate_invariants().unwrap();
        let v = world.view();
        if let Some(t2) = v.tasks.iter().find(|t| t.id == TaskId(2))
            && matches!(t2.status, TaskStatus::InProgress { .. })
            && v.samples[0].location
                == (SampleLocation::StationOutput {
                    station_id: StationId(1),
                })
        {
            assert!(v.workers[0].moving);
            let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(2) });
            assert!(matches!(outcome, CommandOutcome::CancelRequested { .. }));
            cancelled_pre_pickup = true;
            break;
        }
    }
    assert!(
        cancelled_pre_pickup,
        "expected T2 followup to start walking to S1 before picking up SMP1"
    );

    for _ in 0..40 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }

    let end = world.view();
    assert!(matches!(
        end.tasks.iter().find(|t| t.id == TaskId(2)).unwrap().status,
        TaskStatus::Cancelled { .. }
    ));
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
    assert_eq!(end.stations[0].output_sample, None);
}

fn deadlock_regression_scenario() -> ScenarioDef {
    let slot = |id, x| StorageSlotDef {
        id: StorageSlotId(id),
        name: format!("Slot{id}"),
        pos: GridPos { x, y: 2 },
        interaction_pos: GridPos { x, y: 3 },
        ..StorageSlotDef::default()
    };
    let sample = |id| SampleDef {
        id: SampleId(id),
        name: format!("SMP{id}"),
        home_slot: StorageSlotId(id),
        ..SampleDef::default()
    };
    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S10.to_owned(),
        id: "s10_wait_unload_deadlock_regression".to_owned(),
        title: "Wait queue vs unload deadlock regression".to_owned(),
        room: RoomRect {
            width: 8,
            height: 6,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "W1".to_owned(),
            pos: GridPos { x: 4, y: 2 },
            skills: Default::default(),
            ..WorkerDef::default()
        },
        extra_workers: vec![WorkerDef {
            id: WorkerId(2),
            name: "W2".to_owned(),
            pos: GridPos { x: 6, y: 2 },
            skills: Default::default(),
            ..WorkerDef::default()
        }],
        station: StationDef {
            id: StationId(1),
            name: "S1".to_owned(),
            footprint_pos: GridPos { x: 4, y: 1 },
            interaction_pos: GridPos { x: 4, y: 2 },
            default_check_duration_ticks: 4,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 4,
            ..StationDef::default()
        },
        extra_stations: vec![StationDef {
            id: StationId(2),
            name: "S2".to_owned(),
            footprint_pos: GridPos { x: 6, y: 1 },
            interaction_pos: GridPos { x: 6, y: 2 },
            default_check_duration_ticks: 4,
            default_auto_setup_ticks: 1,
            default_auto_run_ticks: 4,
            ..StationDef::default()
        }],
        obstacles: Vec::new(),
        storage_slots: vec![slot(1, 1), slot(2, 2)],
        samples: vec![sample(1), sample(2)],
        reagent: None,
        reagents: Vec::new(),
        task_graph: None,
        institution: Default::default(),
        schedule_policy: Default::default(),
        dispatch_policy: Default::default(),
        sops: Vec::new(),
        batch_orders: Vec::new(),
        doors: Vec::new(),
        room_zones: Vec::new(),
        initial_tasks: vec![
            // T1: SMP1 on S1 -> followup S2 (W1 leaves S1 at t~5 while S1 runs)
            InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(1),
                autonomous: true,
                auto_ticks: Some(4),
                sample_id: Some(SampleId(1)),
                unload_ticks: Some(1),
                reagent_cost: 0,
                followup: Some(FollowupStep {
                    station_id: StationId(2),
                    load_ticks: 1,
                    auto_ticks: 2,
                    unload_ticks: 1,
                    reagent_cost: 0,
                }),
                ..Default::default()
            },
            // T2: W2 holds S2 busy briefly (1 + 2 = 3 ticks) then finishes
            InitialTaskDef {
                station_id: StationId(2),
                duration_ticks: Some(1),
                autonomous: true,
                auto_ticks: Some(2),
                ..Default::default()
            },
            // T3 & T4 queued on S1: park both idle workers into wait_queue for S1!
            InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(1),
                autonomous: true,
                auto_ticks: Some(3),
                sample_id: Some(SampleId(2)),
                unload_ticks: Some(1),
                ..Default::default()
            },
            InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(2),
                autonomous: false,
                ..Default::default()
            },
        ],
    }
}

#[test]
fn s10_06_workers_waiting_on_blocked_stations_still_unload_and_unblock_without_deadlock() {
    // Construct a 2-worker, 2-station scenario where both idle workers get parked in wait_queue
    // on S1/S2 while S1 finishes with output_sample and unlocks followup onto S2 (or awaits unload).
    let mut world = World::new(deadlock_regression_scenario()).unwrap();
    for _ in 0..80 {
        world.step_tick();
        world.validate_invariants().unwrap();
    }
    let end = world.view();
    assert_eq!(
        end.completed_count, 5,
        "all 5 tasks (T1..T4 + T1 followup) must finish without wait_queue deadlock; tasks={:?}",
        end.tasks
    );
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
}

#[test]
fn s10_07_complex_detour_lab_completes_all_12_tasks_with_zero_deadlock_and_valid_invariants() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s10_complex_detour_lab.json"
    ))
    .expect("s10_complex_detour_lab.json must parse");
    let obstacles = scenario.obstacles.clone();
    let footprints: Vec<GridPos> = std::iter::once(&scenario.station)
        .chain(scenario.extra_stations.iter())
        .map(|s| s.footprint_pos)
        .collect();

    let mut world = World::new(scenario).expect("valid 36x22 complex detour scenario");
    for _ in 0..800 {
        world.step_tick();
        world.validate_invariants().unwrap();
        let v = world.view();
        for w in &v.workers {
            assert!(
                !obstacles.contains(&w.pos) && !footprints.contains(&w.pos),
                "worker {} stepped onto blocked cell {:?}",
                w.id,
                w.pos
            );
        }
        if v.completed_count == 12
            && v.workers.iter().all(|w| !w.busy)
            && v.stations.iter().all(|s| !s.is_busy)
        {
            break;
        }
    }

    let end = world.view();
    assert_eq!(
        end.completed_count, 12,
        "all 12 tasks (8 initial + 4 followups) must complete without deadlock at tick {}; tasks={:?}",
        end.now_tick.0, end.tasks
    );
    for (idx, smp) in end.samples.iter().enumerate() {
        assert_eq!(
            smp.location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(idx as u32 + 1)
            }
        );
    }
    let reag = end.reagent.expect("reagent ledger present");
    assert_eq!(reag.total_consumed, 8);
    assert_eq!(reag.in_stock, 4);
    assert_eq!(reag.carried_unconsumed, 0);
    assert!(end.workers.iter().all(|w| !w.busy));
    assert!(end.stations.iter().all(|s| !s.is_busy));
}
