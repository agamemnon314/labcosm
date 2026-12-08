use sim_core::{
    Command, CommandOutcome, GridPos, RejectReason, RequestId, RoomRect, SCENARIO_SCHEMA_S5,
    ScenarioDef, SimTick, StationDef, StationId, StationOccupancy, WorkerDef, WorkerId, World,
};

#[test]
fn s5_01_two_workers_at_station_exclusive_0_4_and_4_8_no_line_cutting() {
    let raw = include_str!("../../../scenarios/s5_two_workers_contention.json");
    let scenario: ScenarioDef =
        serde_json::from_str(raw).expect("parse s5_two_workers_contention.json");
    assert_eq!(scenario, ScenarioDef::s5_default());

    let mut world = World::new(scenario).unwrap();
    let v0 = world.view();
    assert_eq!(v0.workers.len(), 2);
    // W1 owns the station [0,4); W2 is in wait_queue (NOT holding station occupancy)
    assert_eq!(
        v0.station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(1))
    );
    assert!(v0.workers[0].busy);
    assert!(!v0.workers[1].busy);
    assert_eq!(v0.wait_queue.len(), 1);
    assert_eq!(v0.wait_queue[0].worker_id, WorkerId(2));

    // At t=2, W1 adds a second 4-tick task T3 for W1; T3 must NOT jump ahead of waiting W2!
    world.advance_to(SimTick(2)).unwrap();
    world.apply_command(Command::EnqueueAssignedManualCheck {
        station_id: StationId(1),
        assigned_worker: Some(WorkerId(1)),
        duration_ticks: Some(4),
        auto_dispatch: true,
    });

    // t=4: T1 completes for W1; station hands off directly to waiting W2 [4,8), NOT to W1's T3!
    world.advance_to(SimTick(4)).unwrap();
    let v4 = world.view();
    assert_eq!(v4.completed_count, 1);
    assert_eq!(v4.completions[0].worker_id, WorkerId(1));
    assert_eq!(v4.completions[0].completed_tick, SimTick(4));
    assert_eq!(
        v4.station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(2))
    );
    assert!(!v4.workers[0].busy);
    assert!(v4.workers[1].busy);
    assert_eq!(v4.reservations.len(), 1);

    // t=8: W2 completes T2 [4,8), and W1 claims T3 [8,12)
    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.completed_count, 2);
    assert_eq!(v8.completions[1].worker_id, WorkerId(2));
    assert_eq!(v8.completions[1].start_tick, SimTick(4));
    assert_eq!(v8.completions[1].completed_tick, SimTick(8));
    assert_eq!(
        v8.station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(1))
    );

    world.advance_to(SimTick(12)).unwrap();
    let v12 = world.view();
    assert_eq!(v12.completed_count, 3);
    assert_eq!(v12.completions[2].worker_id, WorkerId(1));
    assert_eq!(v12.completions[2].start_tick, SimTick(8));
    assert_eq!(v12.completions[2].completed_tick, SimTick(12));
    assert_eq!(v12.station.occupied_by, None);
    assert!(v12.reservations.is_empty());
}

#[test]
fn s5_02_simultaneous_requests_for_same_task_only_one_succeeds_zero_leaked_occupancy() {
    let mut s = ScenarioDef::s5_default();
    s.initial_tasks.clear();
    let mut world = World::new(s).unwrap();

    // Pre-occupy W1 with a 1-tick warmup task so T_shared (T2) starts Pending while both wait
    let warm = world.apply_command(Command::EnqueueAssignedManualCheck {
        station_id: StationId(1),
        assigned_worker: Some(WorkerId(1)),
        duration_ticks: Some(1),
        auto_dispatch: true,
    });
    assert!(matches!(warm, CommandOutcome::TaskEnqueued { .. }));

    // Create shared open task T2 with auto_dispatch=false so both workers can explicitly compete for it
    let shared = world.apply_command(Command::EnqueueAssignedManualCheck {
        station_id: StationId(1),
        assigned_worker: None,
        duration_ticks: Some(4),
        auto_dispatch: false,
    });
    let t_shared = match shared {
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id: None,
        } => task_id,
        other => panic!("expected Pending shared task, got {other:?}"),
    };

    // W2 submits first, then at t=1 W1 finishes warmup and could claim if not arbitrated cleanly
    let r_w2 = world.apply_command(Command::RequestTask {
        worker_id: WorkerId(2),
        task_id: t_shared,
    });
    assert!(matches!(
        r_w2,
        CommandOutcome::RequestSubmitted {
            granted_job_id: None,
            ..
        }
    ));

    world.advance_to(SimTick(1)).unwrap();
    // At t=1 warmup finishes -> W2 wins T_shared! W1 cannot double-claim T_shared!
    let late_req = world.apply_command(Command::RequestTask {
        worker_id: WorkerId(1),
        task_id: t_shared,
    });
    assert_eq!(
        late_req,
        CommandOutcome::Rejected {
            reason: RejectReason::TaskNotPending { task_id: t_shared }
        }
    );

    world.advance_to(SimTick(5)).unwrap();
    let v5 = world.view();
    assert_eq!(v5.completed_count, 2);
    assert_eq!(v5.completions[1].task_id, Some(t_shared));
    assert_eq!(v5.completions[1].worker_id, WorkerId(2));
    assert_eq!(v5.completions[1].start_tick, SimTick(1));
    assert_eq!(v5.completions[1].completed_tick, SimTick(5));
    assert_eq!(v5.station.occupied_by, None);
    assert!(v5.wait_queue.is_empty());
}

#[test]
fn s5_03_pre_departure_reservation_prevents_second_worker_wasting_walk() {
    let raw = include_str!("../../../scenarios/s5_two_workers_walk_contention.json");
    let mut scenario: ScenarioDef =
        serde_json::from_str(raw).expect("parse s5_two_workers_walk_contention.json");
    assert_eq!(scenario, ScenarioDef::s5_walk_contention_default());
    // Put W2 at (3,1) (1 step from (4,1)) so W1 (1,1) takes 3 walk + 4 check = 7 ticks.
    scenario.extra_workers[0].pos = GridPos { x: 3, y: 1 };

    let mut world = World::new(scenario).unwrap();
    // Pre-departure reservation held by W1 at t=0; W2 stays put at (3,1) instead of walking!
    world.advance_to(SimTick(6)).unwrap();
    let v6 = world.view();
    assert_eq!(v6.workers[0].pos, GridPos { x: 4, y: 1 });
    assert_eq!(v6.workers[1].pos, GridPos { x: 3, y: 1 });
    assert!(!v6.workers[1].moving);
    assert_eq!(v6.wait_queue.len(), 1);

    // t=7: W1 finishes [0,7); W2 reserves & starts walking 1 step [7,8) + 4 check [8,12)
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.completed_count, 1);
    assert!(v7.workers[1].moving);
    assert_eq!(
        v7.station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(2),
            job_id: v7.workers[1].active_job_id.unwrap(),
        })
    );

    world.advance_to(SimTick(12)).unwrap();
    let v12 = world.view();
    assert_eq!(v12.completed_count, 2);
    assert_eq!(v12.completions[1].worker_id, WorkerId(2));
    assert_eq!(v12.completions[1].walk_ticks, 1);
    assert_eq!(v12.completions[1].completed_tick, SimTick(12));
}

#[test]
fn s5_04_cancelling_wait_request_removes_intent_without_touching_active_holder() {
    let mut world = World::new(ScenarioDef::s5_default()).unwrap();
    let req_id: RequestId = world.view().wait_queue[0].id;

    world.advance_to(SimTick(2)).unwrap();
    let res = world.apply_command(Command::CancelWaitRequest { request_id: req_id });
    assert_eq!(
        res,
        CommandOutcome::WaitRequestCancelled { request_id: req_id }
    );
    assert!(world.view().wait_queue.is_empty());

    // W1 finishes at t=4; notice T2 is still Pending with auto_claim=true unless manually requested or cleared,
    // wait: W2 became eligible to refresh only on work completion! Cancelling WaitRequest only cancels THAT intent;
    // cancelling T2 removes the task completely. Verify CancelWaitRequest left W1 undisturbed at t=2 and t=4.
    assert_eq!(
        world.view().station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(1))
    );
    world.advance_to(SimTick(4)).unwrap();
    assert_eq!(world.view().completions[0].worker_id, WorkerId(1));
    assert_eq!(world.view().completions[0].completed_tick, SimTick(4));
}

#[test]
fn s5_05_unreachable_worker_cannot_claim_or_leak_partial_reservation_while_reachable_worker_succeeds()
 {
    // W1 at (1,1) is completely boxed in by obstacles; W2 at (6,1) can reach (4,1) in 2 steps.
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S5.to_owned(),
        id: "s5_one_unreachable".to_owned(),
        title: "One worker boxed in".to_owned(),
        room: RoomRect {
            width: 8,
            height: 6,
        },
        worker: WorkerDef {
            id: WorkerId(1),
            name: "研究员陈澄".to_owned(),
            pos: GridPos { x: 1, y: 1 },
            skills: Default::default(),
            ..WorkerDef::default()
        },
        extra_workers: vec![WorkerDef {
            id: WorkerId(2),
            name: "研究员林岚".to_owned(),
            pos: GridPos { x: 6, y: 1 },
            skills: Default::default(),
            ..WorkerDef::default()
        }],
        station: StationDef {
            id: StationId(1),
            name: "设备检查台-01".to_owned(),
            footprint_pos: GridPos { x: 4, y: 0 },
            interaction_pos: GridPos { x: 4, y: 1 },
            default_check_duration_ticks: 4,
            ..ScenarioDef::s5_default().station
        },
        obstacles: vec![
            GridPos { x: 1, y: 0 },
            GridPos { x: 2, y: 1 },
            GridPos { x: 1, y: 2 },
            GridPos { x: 0, y: 1 },
        ],
        initial_tasks: vec![sim_core::InitialTaskDef {
            station_id: StationId(1),
            duration_ticks: Some(4),
            assigned_worker: None,
            ..Default::default()
        }],
        extra_stations: vec![],
        storage_slots: vec![],
        samples: vec![],
        reagent: None,
        reagents: vec![],
        task_graph: None,
        ..ScenarioDef::default()
    };

    let mut world = World::new(scenario).unwrap();
    let v0 = world.view();
    // W1 could not reserve -> W2 claimed the open task (2 steps + 4 check = t=6)!
    assert!(!v0.workers[0].busy);
    assert!(v0.workers[1].busy);
    assert_eq!(
        v0.station.occupied_by.map(|o| o.worker_id),
        Some(WorkerId(2))
    );

    world.advance_to(SimTick(6)).unwrap();
    let v6 = world.view();
    assert_eq!(v6.completed_count, 1);
    assert_eq!(v6.completions[0].worker_id, WorkerId(2));
    assert_eq!(v6.completions[0].walk_ticks, 2);
    assert_eq!(v6.workers[0].pos, GridPos { x: 1, y: 1 });
}
