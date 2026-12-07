use sim_core::{
    Command, CommandOutcome, GridPos, JobId, RejectReason, ScenarioDef, SimTick, StationId,
    StationOccupancy, TaskId, TaskStatus, WorkerId, World,
};

#[test]
fn s4_01_cancel_at_t2_and_replace_blocks_resurrection_at_t5_and_stale_cancel_at_t3() {
    // Worker starts at interaction cell (4,3).
    // t=0: start T1(5t) => J1 [0,5)
    // t=2: cancel T1 -> start T2(5t) => J2 [2,7)
    // t=3: stale cancel T1 & stale CancelJob(J1) -> both rejected without hurting J2!
    // t=5: old T1 does NOT resurrect! completed_count == 0
    // t=7: T2 completes once -> completed_count == 1, cancelled_count == 1
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    let e1 = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(5),
    });
    let (t1, j1) = match e1 {
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id: Some(job_id),
        } => (task_id, job_id),
        other => panic!("expected T1 started, got {other:?}"),
    };

    world.advance_to(SimTick(2)).unwrap();
    let cancel_res = world.apply_command(Command::CancelTask { task_id: t1 });
    assert_eq!(
        cancel_res,
        CommandOutcome::Cancelled {
            task_id: Some(t1),
            job_id: Some(j1),
            cancelled_tick: SimTick(2),
        }
    );
    let v_after_cancel = world.view();
    assert!(!v_after_cancel.worker.busy);
    assert_eq!(v_after_cancel.station.occupied_by, None);
    assert_eq!(v_after_cancel.completed_count, 0);
    assert_eq!(v_after_cancel.cancelled_count, 1);

    let e2 = world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(5),
    });
    let (t2, j2) = match e2 {
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id: Some(job_id),
        } => (task_id, job_id),
        other => panic!("expected T2 started, got {other:?}"),
    };
    assert_ne!(t1, t2);
    assert_ne!(j1, j2);

    // Advance to t=3 and attempt stale cancel of old T1 and old J1
    world.advance_to(SimTick(3)).unwrap();
    let before_stale = world.clone();
    assert_eq!(
        world.apply_command(Command::CancelTask { task_id: t1 }),
        CommandOutcome::Rejected {
            reason: RejectReason::TaskAlreadyCancelled { task_id: t1 }
        }
    );
    assert_eq!(
        world.apply_command(Command::CancelJob { job_id: j1 }),
        CommandOutcome::Rejected {
            reason: RejectReason::JobNotActive { job_id: j1 }
        }
    );
    assert_eq!(world, before_stale);
    assert_eq!(
        world.view().station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(1),
            job_id: j2,
        })
    );

    // t=5: original task MUST NOT resurrect
    world.advance_to(SimTick(5)).unwrap();
    let v5 = world.view();
    assert_eq!(v5.completed_count, 0);
    assert!(v5.worker.busy);
    assert_eq!(v5.worker.active_job_id, Some(j2));
    assert_eq!(v5.worker.ticks_remaining, 2);

    // t=6 still running (1 tick left)
    world.advance_to(SimTick(6)).unwrap();
    assert_eq!(world.view().completed_count, 0);
    assert_eq!(world.view().worker.ticks_remaining, 1);

    // t=7: T2 completes once
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.completed_count, 1);
    assert_eq!(v7.cancelled_count, 1);
    assert_eq!(v7.completions[0].task_id, Some(t2));
    assert_eq!(v7.completions[0].completed_tick, SimTick(7));
    assert!(!v7.worker.busy);
    assert_eq!(v7.station.occupied_by, None);
}

#[test]
fn s4_02_mid_walk_cancel_stops_worker_at_current_cell_and_frees_station() {
    let raw = include_str!("../../../scenarios/s4_cancel_and_replace.json");
    let scenario: ScenarioDef =
        serde_json::from_str(raw).expect("parse s4_cancel_and_replace.json");
    assert_eq!(scenario, ScenarioDef::s4_default());

    let mut world = World::new(scenario).unwrap();
    assert!(world.view().worker.moving);

    // Walk 2 ticks: (1,1) -> (2,1) -> (3,1), still 1 step short of (4,1)
    world.advance_to(SimTick(2)).unwrap();
    assert_eq!(world.view().worker.pos, GridPos { x: 3, y: 1 });
    assert!(world.view().worker.moving);

    let res = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert_eq!(
        res,
        CommandOutcome::Cancelled {
            task_id: Some(TaskId(1)),
            job_id: Some(JobId(1)),
            cancelled_tick: SimTick(2),
        }
    );

    let v2 = world.view();
    assert_eq!(v2.worker.pos, GridPos { x: 3, y: 1 });
    assert!(!v2.worker.moving);
    assert!(!v2.worker.busy);
    assert_eq!(v2.station.occupied_by, None);
    assert_eq!(v2.cancelled_count, 1);
    assert!(v2.cancellations[0].was_moving);

    world.advance_to(SimTick(12)).unwrap();
    let v12 = world.view();
    assert_eq!(v12.worker.pos, GridPos { x: 3, y: 1 });
    assert_eq!(v12.completed_count, 0);
    assert_eq!(v12.station.occupied_by, None);
}

#[test]
fn s4_03_cancel_pending_queued_task_leaves_active_job_undisturbed() {
    let mut world = World::new(ScenarioDef::s3_default()).unwrap();
    // T1 (3t) is active [0,3), T2 (5t) is Pending
    assert!(matches!(
        world.view().tasks[0].status,
        TaskStatus::InProgress { .. }
    ));
    assert!(matches!(world.view().tasks[1].status, TaskStatus::Pending));

    world.advance_to(SimTick(1)).unwrap();
    let res = world.apply_command(Command::CancelTask { task_id: TaskId(2) });
    assert_eq!(
        res,
        CommandOutcome::Cancelled {
            task_id: Some(TaskId(2)),
            job_id: None,
            cancelled_tick: SimTick(1),
        }
    );

    // T1 keeps running undisturbed and finishes at t=3; T2 never runs
    assert_eq!(world.view().worker.active_job_id, Some(JobId(1)));
    assert_eq!(world.view().worker.ticks_remaining, 2);

    world.advance_to(SimTick(3)).unwrap();
    let v3 = world.view();
    assert_eq!(v3.completed_count, 1);
    assert_eq!(v3.cancelled_count, 1);
    assert!(!v3.worker.busy);
    assert_eq!(v3.station.occupied_by, None);

    world.advance_to(SimTick(15)).unwrap();
    assert_eq!(world.view().completed_count, 1);
}

#[test]
fn s4_04_cancel_after_completion_at_t5_is_rejected_without_rollback() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    world.apply_command(Command::EnqueueManualCheck {
        station_id: StationId(1),
        duration_ticks: Some(5),
    });
    world.advance_to(SimTick(5)).unwrap();
    assert_eq!(world.view().completed_count, 1);

    let before = world.clone();
    assert_eq!(
        world.apply_command(Command::CancelTask { task_id: TaskId(1) }),
        CommandOutcome::Rejected {
            reason: RejectReason::TaskAlreadyCompleted { task_id: TaskId(1) }
        }
    );
    assert_eq!(
        world.apply_command(Command::CancelJob { job_id: JobId(1) }),
        CommandOutcome::Rejected {
            reason: RejectReason::JobNotActive { job_id: JobId(1) }
        }
    );
    assert_eq!(world, before);
}

#[test]
fn s4_05_cancelling_active_task_with_pending_next_task_immediately_starts_next_task() {
    let mut world = World::new(ScenarioDef::s3_default()).unwrap();
    // T1(3t) active [0,?), T2(5t) pending. Cancel T1 at t=1 => T2 immediately starts at t=1 => completes t=6.
    world.advance_to(SimTick(1)).unwrap();
    let outcome = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert_eq!(
        outcome,
        CommandOutcome::Cancelled {
            task_id: Some(TaskId(1)),
            job_id: Some(JobId(1)),
            cancelled_tick: SimTick(1),
        }
    );
    let v1 = world.view();
    assert!(v1.worker.busy);
    assert_eq!(v1.worker.active_job_id, Some(JobId(2)));
    assert_eq!(v1.worker.ticks_remaining, 5);

    world.advance_to(SimTick(5)).unwrap();
    assert_eq!(world.view().completed_count, 0);

    world.advance_to(SimTick(6)).unwrap();
    let v6 = world.view();
    assert_eq!(v6.completed_count, 1);
    assert_eq!(v6.completions[0].task_id, Some(TaskId(2)));
    assert_eq!(v6.completions[0].start_tick, SimTick(1));
    assert_eq!(v6.completions[0].completed_tick, SimTick(6));
}
