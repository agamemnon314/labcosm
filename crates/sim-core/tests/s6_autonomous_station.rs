use sim_core::{
    Command, CommandOutcome, GridPos, JobId, RejectReason, SCENARIO_SCHEMA_S6, ScenarioDef,
    SimTick, StationId, TaskId, TaskStatus, WorkerDef, WorkerId, World,
};

#[test]
fn s6_01_setup_0_2_frees_worker_at_t2_and_autonomous_2_8_completes_once_at_t8() {
    let raw = include_str!("../../../scenarios/s6_autonomous_check.json");
    let scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s6_autonomous_check.json");
    assert_eq!(scenario, ScenarioDef::s6_default());

    let mut world = World::new(scenario).unwrap();
    let v0 = world.view();
    assert!(v0.worker.busy);
    assert_eq!(v0.worker.ticks_remaining, 2);
    assert!(v0.station.is_busy);
    assert_eq!(v0.station.autonomous, None);
    assert_eq!(v0.completed_count, 0);

    // t=1: setup 1/2
    world.advance_to(SimTick(1)).unwrap();
    let v1 = world.view();
    assert!(v1.worker.busy);
    assert_eq!(v1.worker.ticks_remaining, 1);
    assert!(v1.station.occupied_by.is_some());
    assert_eq!(v1.station.autonomous, None);

    // t=2: worker is freed & ReservationManager cleared; station enters [2,8) autonomous phase
    world.advance_to(SimTick(2)).unwrap();
    let v2 = world.view();
    assert!(!v2.worker.busy);
    assert_eq!(v2.worker.active_job_id, None);
    assert_eq!(v2.station.occupied_by, None);
    assert!(v2.reservations.is_empty());
    assert!(v2.station.is_busy);
    let auto2 = v2
        .station
        .autonomous
        .as_ref()
        .expect("autonomous active at t=2");
    assert_eq!(auto2.ticks_spent, 0);
    assert_eq!(auto2.ticks_remaining, 6);
    assert_eq!(auto2.total_auto_ticks, 6);
    assert!(matches!(
        v2.tasks[0].status,
        TaskStatus::AutonomousRunning {
            started_by: WorkerId(1),
            auto_started_tick: SimTick(2),
            ..
        }
    ));
    assert_eq!(v2.completed_count, 0);

    // t=5: autonomous halfway (3/6)
    world.advance_to(SimTick(5)).unwrap();
    let v5 = world.view();
    assert!(!v5.worker.busy);
    let auto5 = v5.station.autonomous.as_ref().unwrap();
    assert_eq!(auto5.ticks_spent, 3);
    assert_eq!(auto5.ticks_remaining, 3);
    assert_eq!(v5.completed_count, 0);

    // t=7: 1 tick remaining, NOT finished early
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.completed_count, 0);
    assert_eq!(v7.station.autonomous.as_ref().unwrap().ticks_remaining, 1);

    // t=8: autonomous completes once and releases station
    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.completed_count, 1);
    assert!(!v8.station.is_busy);
    assert_eq!(v8.station.autonomous, None);
    assert_eq!(v8.station.occupied_by, None);
    assert_eq!(v8.completions[0].start_tick, SimTick(0));
    assert_eq!(v8.completions[0].completed_tick, SimTick(8));
    assert_eq!(v8.completions[0].duration_ticks, 2);
    assert_eq!(v8.completions[0].auto_ticks, 6);

    // t=20: remains completed once
    world.advance_to(SimTick(20)).unwrap();
    assert_eq!(world.view().completed_count, 1);
}

#[test]
fn s6_02_cancel_during_manual_setup_succeeds_and_prevents_autonomous_phase() {
    let mut world = World::new(ScenarioDef::s6_default()).unwrap();
    world.advance_to(SimTick(1)).unwrap();

    let res = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert_eq!(
        res,
        CommandOutcome::Cancelled {
            task_id: Some(TaskId(1)),
            job_id: Some(JobId(1)),
            cancelled_tick: SimTick(1),
        }
    );
    let v1 = world.view();
    assert!(!v1.worker.busy);
    assert!(!v1.station.is_busy);
    assert_eq!(v1.station.autonomous, None);
    assert_eq!(v1.cancelled_count, 1);

    world.advance_to(SimTick(10)).unwrap();
    let v10 = world.view();
    assert_eq!(v10.completed_count, 0);
    assert!(!v10.station.is_busy);
}

#[test]
fn s6_03_cancel_during_autonomous_phase_is_rejected_and_device_completes_at_t8() {
    let mut world = World::new(ScenarioDef::s6_default()).unwrap();
    world.advance_to(SimTick(3)).unwrap();
    let snapshot_before = world.clone();

    let res = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert_eq!(
        res,
        CommandOutcome::Rejected {
            reason: RejectReason::AutonomousRunNotInterruptible {
                task_id: TaskId(1),
                station_id: StationId(1),
                ticks_remaining: 5,
            }
        }
    );
    assert_eq!(world, snapshot_before);

    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.completed_count, 1);
    assert!(!v8.station.is_busy);
}

#[test]
fn s6_04_cancelling_finished_worker_setup_job_does_not_affect_autonomous_device() {
    let mut world = World::new(ScenarioDef::s6_default()).unwrap();
    world.advance_to(SimTick(4)).unwrap();
    let before = world.clone();

    let res = world.apply_command(Command::CancelJob { job_id: JobId(1) });
    assert_eq!(
        res,
        CommandOutcome::Rejected {
            reason: RejectReason::JobNotActive { job_id: JobId(1) }
        }
    );
    assert_eq!(world, before);

    world.advance_to(SimTick(8)).unwrap();
    assert_eq!(world.view().completed_count, 1);
}

#[test]
fn s6_05_second_worker_waits_through_autonomous_phase_and_starts_at_t8() {
    let mut s = ScenarioDef::s6_default();
    s.schema_version = SCENARIO_SCHEMA_S6.to_owned();
    s.extra_workers = vec![WorkerDef {
        id: WorkerId(2),
        name: "研究员林岚".to_owned(),
        pos: GridPos { x: 4, y: 3 },
        skills: Default::default(),
        ..WorkerDef::default()
    }];
    s.initial_tasks.push(sim_core::InitialTaskDef {
        station_id: StationId(1),
        duration_ticks: Some(4),
        assigned_worker: Some(WorkerId(2)),
        autonomous: false,
        auto_ticks: None,
        ..Default::default()
    });

    let mut world = World::new(s).unwrap();
    // t=2: W1 finishes setup and becomes idle, yet W2 MUST still wait because station is in [2,8) autonomous phase
    world.advance_to(SimTick(2)).unwrap();
    let v2 = world.view();
    assert!(!v2.workers[0].busy);
    assert!(!v2.workers[1].busy);
    assert!(v2.station.is_busy);
    assert_eq!(v2.wait_queue.len(), 1);
    assert_eq!(v2.wait_queue[0].worker_id, WorkerId(2));

    // Still waiting at t=7
    world.advance_to(SimTick(7)).unwrap();
    assert!(!world.view().workers[1].busy);

    // t=8: Autonomous T1 completes -> W2 immediately starts T2 [8,12)
    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.completed_count, 1);
    assert!(v8.workers[1].busy);
    assert_eq!(v8.workers[1].ticks_remaining, 4);

    world.advance_to(SimTick(12)).unwrap();
    let v12 = world.view();
    assert_eq!(v12.completed_count, 2);
    assert_eq!(v12.completions[1].worker_id, WorkerId(2));
    assert_eq!(v12.completions[1].start_tick, SimTick(8));
    assert_eq!(v12.completions[1].completed_tick, SimTick(12));
    assert!(!v12.station.is_busy);
}
