use sim_core::{
    Command, CommandOutcome, GridPos, RejectReason, SCENARIO_SCHEMA_S3, ScenarioDef, SimTick,
    StationId, StationOccupancy, TaskId, TaskStatus, WorkerId, World,
};

#[test]
fn s3_01_hand_calculated_two_queued_tasks_3_and_5_finish_at_t3_and_t8() {
    let raw = include_str!("../../../scenarios/s3_sequential_queue.json");
    let scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s3_sequential_queue.json");
    assert_eq!(scenario, ScenarioDef::s3_default());

    let mut world = World::new(scenario).expect("valid S3 scenario");
    let v0 = world.view();
    assert_eq!(v0.now_tick, SimTick(0));
    assert_eq!(v0.tasks.len(), 2);
    assert!(matches!(
        v0.tasks[0].status,
        TaskStatus::InProgress {
            started_tick: SimTick(0),
            ..
        }
    ));
    assert!(matches!(v0.tasks[1].status, TaskStatus::Pending));
    assert_eq!(v0.completed_count, 0);

    // t=2: T1 has 1 tick left; T2 still pending
    world.advance_to(SimTick(2)).unwrap();
    let v2 = world.view();
    assert_eq!(v2.completed_count, 0);
    assert_eq!(v2.worker.ticks_remaining, 1);
    assert!(matches!(v2.tasks[1].status, TaskStatus::Pending));

    // t=3: T1 completes [0,3), and T2 immediately starts [3,8) in the same tick!
    world.advance_to(SimTick(3)).unwrap();
    let v3 = world.view();
    assert_eq!(v3.completed_count, 1);
    assert_eq!(v3.completions[0].task_id, Some(TaskId(1)));
    assert_eq!(v3.completions[0].start_tick, SimTick(0));
    assert_eq!(v3.completions[0].completed_tick, SimTick(3));
    assert_eq!(v3.completions[0].duration_ticks, 3);
    assert!(matches!(
        v3.tasks[0].status,
        TaskStatus::Completed {
            completed_tick: SimTick(3),
            ..
        }
    ));
    assert!(matches!(
        v3.tasks[1].status,
        TaskStatus::InProgress {
            started_tick: SimTick(3),
            ..
        }
    ));
    assert!(v3.worker.busy);
    assert_eq!(v3.worker.ticks_spent, 0);
    assert_eq!(v3.worker.ticks_remaining, 5);
    assert_eq!(
        v3.station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(1))
    );

    // t=7: T2 has 1 tick remaining, NOT completed yet
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.completed_count, 1);
    assert_eq!(v7.worker.ticks_remaining, 1);

    // t=8: T2 completes [3,8), queue is empty, worker and station both free
    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.completed_count, 2);
    assert_eq!(v8.completions[1].task_id, Some(TaskId(2)));
    assert_eq!(v8.completions[1].start_tick, SimTick(3));
    assert_eq!(v8.completions[1].completed_tick, SimTick(8));
    assert_eq!(v8.completions[1].duration_ticks, 5);
    assert!(!v8.worker.busy);
    assert_eq!(v8.worker.active_job_id, None);
    assert_eq!(v8.station.occupied_by, None);

    // t=20: empty queue stays idle with zero phantom completions
    world.advance_to(SimTick(20)).unwrap();
    let v20 = world.view();
    assert_eq!(v20.completed_count, 2);
    assert!(!v20.worker.busy);
    assert_eq!(v20.station.occupied_by, None);
}

#[test]
fn s3_02_enqueue_while_busy_preserves_fifo_order_without_overwriting_active_job() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    let e1 = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(4),
    });
    assert!(matches!(
        e1,
        CommandOutcome::TaskEnqueued {
            task_id: TaskId(1),
            started_job_id: Some(_),
        }
    ));

    world.advance_to(SimTick(2)).unwrap();
    let active_before = world.view().worker.active_job_id;
    let rem_before = world.view().worker.ticks_remaining;
    assert_eq!(rem_before, 2);

    let e2 = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(2),
    });
    let e3 = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(3),
    });
    assert_eq!(
        e2,
        CommandOutcome::TaskEnqueued {
            task_id: TaskId(2),
            started_job_id: None,
        }
    );
    assert_eq!(
        e3,
        CommandOutcome::TaskEnqueued {
            task_id: TaskId(3),
            started_job_id: None,
        }
    );
    assert_eq!(world.view().worker.active_job_id, active_before);
    assert_eq!(world.view().worker.ticks_remaining, 2);

    // T1=[0,4), T2=[4,6), T3=[6,9)
    world.advance_to(SimTick(4)).unwrap();
    assert_eq!(world.view().completed_count, 1);
    world.advance_to(SimTick(6)).unwrap();
    assert_eq!(world.view().completed_count, 2);
    world.advance_to(SimTick(9)).unwrap();
    let v9 = world.view();
    assert_eq!(v9.completed_count, 3);
    assert_eq!(v9.completions[0].task_id, Some(TaskId(1)));
    assert_eq!(v9.completions[1].task_id, Some(TaskId(2)));
    assert_eq!(v9.completions[2].task_id, Some(TaskId(3)));
    assert_eq!(v9.completions[2].start_tick, SimTick(6));
    assert_eq!(v9.completions[2].completed_tick, SimTick(9));
}

#[test]
fn s3_03_pending_tasks_hold_zero_station_occupancy_until_started() {
    let mut s = ScenarioDef::s2_unreachable_default();
    s.schema_version = SCENARIO_SCHEMA_S3.to_owned();
    let mut world = World::new(s).unwrap();
    let res = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(3),
    });
    // Task created on board as Pending, but station is NOT occupied because worker cannot reach interaction cell
    assert_eq!(
        res,
        CommandOutcome::TaskEnqueued {
            task_id: TaskId(1),
            started_job_id: None,
        }
    );
    let v = world.view();
    assert_eq!(v.tasks.len(), 1);
    assert!(matches!(v.tasks[0].status, TaskStatus::Pending));
    assert_eq!(v.station.occupied_by, None);
    assert!(!v.worker.busy);
}

#[test]
fn s3_04_walk_plus_two_queued_tasks_compose_contiguous_half_open_intervals() {
    // Worker starts at (1,1), interaction cell (4,1) = 3 walk ticks.
    // T1 (duration 3) => walk [0,3) + work [3,6) -> completes at t=6.
    // T2 (duration 5) => worker already at (4,1), walk 0 + work [6,11) -> completes at t=11.
    let mut s = ScenarioDef::s2_default();
    s.schema_version = SCENARIO_SCHEMA_S3.to_owned();
    let mut world = World::new(s).unwrap();
    world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(3),
    });
    world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(5),
    });

    world.advance_to(SimTick(6)).unwrap();
    let v6 = world.view();
    assert_eq!(v6.completed_count, 1);
    assert_eq!(v6.worker.pos, GridPos { x: 4, y: 1 });
    assert_eq!(v6.completions[0].walk_ticks, 3);
    assert_eq!(v6.completions[0].completed_tick, SimTick(6));
    assert!(!v6.worker.moving);
    assert!(v6.worker.busy);
    assert_eq!(v6.worker.ticks_remaining, 5);
    assert!(matches!(
        v6.station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(1),
            ..
        })
    ));

    world.advance_to(SimTick(10)).unwrap();
    assert_eq!(world.view().completed_count, 1);

    world.advance_to(SimTick(11)).unwrap();
    let v11 = world.view();
    assert_eq!(v11.completed_count, 2);
    assert_eq!(v11.completions[1].walk_ticks, 0);
    assert_eq!(v11.completions[1].start_tick, SimTick(6));
    assert_eq!(v11.completions[1].completed_tick, SimTick(11));
}

#[test]
fn s3_05_invalid_enqueue_never_mutates_world_or_allocates_task_id() {
    let mut world = World::new(ScenarioDef::s3_default()).unwrap();
    let before = world.clone();

    assert_eq!(
        world.apply_command(Command::EnqueueManualCheck {
            station_id: StationId(99),
            duration_ticks: Some(3),
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::UnknownStation {
                station_id: StationId(99),
            }
        }
    );
    assert_eq!(world, before);

    assert_eq!(
        world.apply_command(Command::EnqueueManualCheck {
            station_id: StationId(1),
            duration_ticks: Some(0),
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::InvalidDuration { duration_ticks: 0 }
        }
    );
    assert_eq!(world, before);
}
