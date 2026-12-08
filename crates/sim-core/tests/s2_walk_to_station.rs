use sim_core::{
    Command, CommandOutcome, GridPos, RejectReason, RoomRect, SCENARIO_SCHEMA_S2, ScenarioDef,
    SimTick, StationDef, StationId, StationOccupancy, TOIL_GOTO_INTERACTION, TOIL_MANUAL_CHECK,
    WorkerDef, WorkerId, World,
};

fn default_cmd() -> Command {
    Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: None,
    }
}

#[test]
fn s2_01_straight_3_step_walk_arrives_at_t3_and_completes_at_t8() {
    let raw = include_str!("../../../scenarios/s2_walk_to_station.json");
    let scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s2_walk_to_station.json");
    assert_eq!(scenario, ScenarioDef::s2_default());

    let mut world = World::new(scenario).expect("valid S2 scenario");
    let v0 = world.view();
    assert_eq!(v0.worker.pos, GridPos { x: 1, y: 1 });
    assert!(!v0.worker.moving);

    let outcome = world.apply_command(default_cmd());
    let job_id = match outcome {
        CommandOutcome::Accepted {
            job_id,
            start_tick,
            expected_end_tick,
        } => {
            assert_eq!(start_tick, SimTick(0));
            assert_eq!(expected_end_tick, SimTick(8));
            job_id
        }
        other => panic!("expected Accepted, got {other:?}"),
    };

    let v_start = world.view();
    assert!(v_start.worker.busy);
    assert!(v_start.worker.moving);
    assert_eq!(
        v_start.worker.cur_toil_kind.as_deref(),
        Some(TOIL_GOTO_INTERACTION)
    );
    assert_eq!(
        v_start.station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(1),
            job_id,
        })
    );

    // Hand-calculated 3 steps: (1,1) -> (2,1) -> (3,1) -> (4,1)
    world.step_tick();
    assert_eq!(world.now_tick(), SimTick(1));
    assert_eq!(world.view().worker.pos, GridPos { x: 2, y: 1 });
    assert!(world.view().worker.moving);

    world.step_tick();
    assert_eq!(world.now_tick(), SimTick(2));
    assert_eq!(world.view().worker.pos, GridPos { x: 3, y: 1 });
    assert!(world.view().worker.moving);

    // t=3: steps onto (4,1) and enters manual_check with full 5 ticks left
    world.step_tick();
    let v3 = world.view();
    assert_eq!(v3.now_tick, SimTick(3));
    assert_eq!(v3.worker.pos, GridPos { x: 4, y: 1 });
    assert!(!v3.worker.moving);
    assert_eq!(v3.worker.cur_toil_kind.as_deref(), Some(TOIL_MANUAL_CHECK));
    assert_eq!(v3.worker.ticks_spent, 0);
    assert_eq!(v3.worker.ticks_remaining, 5);
    assert_eq!(v3.completed_count, 0);

    // t=7: 1 check tick remaining, NOT finished early
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.now_tick, SimTick(7));
    assert!(v7.worker.busy);
    assert_eq!(v7.worker.ticks_spent, 4);
    assert_eq!(v7.worker.ticks_remaining, 1);
    assert_eq!(v7.completed_count, 0);

    // t=8: completes once and releases both worker and station
    world.advance_to(SimTick(8)).unwrap();
    let v8 = world.view();
    assert_eq!(v8.now_tick, SimTick(8));
    assert!(!v8.worker.busy);
    assert!(!v8.worker.moving);
    assert_eq!(v8.worker.active_job_id, None);
    assert_eq!(v8.station.occupied_by, None);
    assert_eq!(v8.completed_count, 1);
    assert_eq!(v8.completions[0].walk_ticks, 3);
    assert_eq!(v8.completions[0].duration_ticks, 5);
    assert_eq!(v8.completions[0].completed_tick, SimTick(8));

    // Stays completed exactly once through t=20
    world.advance_to(SimTick(20)).unwrap();
    assert_eq!(world.view().completed_count, 1);
}

#[test]
fn s2_02_obstacle_detour_5_steps_never_crosses_obstacles_and_completes_at_t10() {
    let raw = include_str!("../../../scenarios/s2_detour_obstacle.json");
    let scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s2_detour_obstacle.json");
    assert_eq!(scenario, ScenarioDef::s2_detour_default());
    let obstacles = scenario.obstacles.clone();
    let footprint = scenario.station.footprint_pos;

    let mut world = World::new(scenario).expect("valid S2 detour scenario");
    let outcome = world.apply_command(default_cmd());
    assert!(matches!(
        outcome,
        CommandOutcome::Accepted {
            expected_end_tick: SimTick(10),
            ..
        }
    ));

    // Hand-calculated 5-step obstacle detour:
    // (1,1) -> (1,2) -> (2,2) -> (3,2) -> (3,1) -> (4,1)
    for t in 1..=5u64 {
        world.step_tick();
        let v = world.view();
        assert_eq!(v.now_tick, SimTick(t));
        assert!(!obstacles.contains(&v.worker.pos));
        assert_ne!(v.worker.pos, footprint);
        assert_eq!(v.completed_count, 0);
    }

    let v5 = world.view();
    assert_eq!(v5.worker.pos, GridPos { x: 4, y: 1 });
    assert!(!v5.worker.moving);
    assert_eq!(v5.worker.cur_toil_kind.as_deref(), Some(TOIL_MANUAL_CHECK));
    assert_eq!(v5.worker.ticks_remaining, 5);

    world.advance_to(SimTick(9)).unwrap();
    let v9 = world.view();
    assert_eq!(v9.completed_count, 0);
    assert_eq!(v9.worker.ticks_remaining, 1);

    world.advance_to(SimTick(10)).unwrap();
    let v10 = world.view();
    assert_eq!(v10.completed_count, 1);
    assert_eq!(v10.completions[0].walk_ticks, 5);
    assert_eq!(v10.completions[0].duration_ticks, 5);
    assert_eq!(v10.completions[0].completed_tick, SimTick(10));
    assert_eq!(v10.station.occupied_by, None);
    assert!(!v10.worker.busy);
}

#[test]
fn s2_03_station_footprint_is_impassable_forcing_4_step_detour_completing_at_t9() {
    // Station body at (2,1) lies directly between worker (1,1) and interaction spot (3,1),
    // while obstacle (2,0) blocks going north. Worker MUST detour south:
    // (1,1) -> (1,2) -> (2,2) -> (3,2) -> (3,1) = 4 steps, + 5 ticks check => t=9.
    let scenario = ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S2.to_owned(),
        id: "s2_station_impassable".to_owned(),
        title: "Station footprint impassable test".to_owned(),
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
        station: StationDef {
            id: StationId(1),
            name: "设备检查台-01".to_owned(),
            footprint_pos: GridPos { x: 2, y: 1 },
            interaction_pos: GridPos { x: 3, y: 1 },
            default_check_duration_ticks: 5,
            ..ScenarioDef::s2_default().station
        },
        obstacles: vec![GridPos { x: 2, y: 0 }],
        ..ScenarioDef::s2_default()
    };

    let mut world = World::new(scenario).unwrap();
    let outcome = world.apply_command(default_cmd());
    assert!(matches!(
        outcome,
        CommandOutcome::Accepted {
            expected_end_tick: SimTick(9),
            ..
        }
    ));

    for t in 1..=4u64 {
        world.step_tick();
        let pos = world.view().worker.pos;
        assert_ne!(
            pos,
            GridPos { x: 2, y: 1 },
            "worker walked through station footprint at t={t}"
        );
        assert_ne!(pos, GridPos { x: 2, y: 0 });
    }

    let v4 = world.view();
    assert_eq!(v4.worker.pos, GridPos { x: 3, y: 1 });
    assert!(!v4.worker.moving);
    assert_eq!(v4.worker.ticks_remaining, 5);

    world.advance_to(SimTick(8)).unwrap();
    assert_eq!(world.view().completed_count, 0);

    world.advance_to(SimTick(9)).unwrap();
    let v9 = world.view();
    assert_eq!(v9.completed_count, 1);
    assert_eq!(v9.completions[0].walk_ticks, 4);
    assert_eq!(v9.completions[0].completed_tick, SimTick(9));
}

#[test]
fn s2_04_enclosed_unreachable_interaction_spot_is_rejected_with_zero_mutation_or_leaked_occupancy()
{
    let raw = include_str!("../../../scenarios/s2_unreachable.json");
    let scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s2_unreachable.json");
    assert_eq!(scenario, ScenarioDef::s2_unreachable_default());

    let mut world = World::new(scenario).expect("valid enclosed scenario");
    let before = world.clone();

    let outcome = world.apply_command(default_cmd());
    assert_eq!(
        outcome,
        CommandOutcome::Rejected {
            reason: RejectReason::UnreachableInteractionPos {
                worker_pos: GridPos { x: 1, y: 1 },
                interaction_pos: GridPos { x: 4, y: 1 },
            }
        }
    );
    assert_eq!(world, before, "unreachable command must not mutate world");
    assert_eq!(world.view().station.occupied_by, None);

    world.advance_to(SimTick(20)).unwrap();
    let v20 = world.view();
    assert_eq!(v20.worker.pos, GridPos { x: 1, y: 1 });
    assert!(!v20.worker.busy);
    assert!(!v20.worker.moving);
    assert_eq!(v20.station.occupied_by, None);
    assert_eq!(v20.completed_count, 0);
}

#[test]
fn s2_05_chunked_advance_step_tick_and_readonly_view_invariants_hold_mid_walk_and_mid_work() {
    let mut single = World::new(ScenarioDef::s2_detour_default()).unwrap();
    single.apply_command(default_cmd());
    single.advance_to(SimTick(10)).unwrap();

    let mut chunked = World::new(ScenarioDef::s2_detour_default()).unwrap();
    chunked.apply_command(default_cmd());
    chunked.advance_to(SimTick(2)).unwrap();

    // Pure view() check mid-walk
    let before_views = chunked.clone();
    let v2 = chunked.view();
    assert!(v2.worker.moving);
    assert_eq!(v2.worker.ticks_remaining, 5);
    for _ in 0..50 {
        assert_eq!(chunked.view(), v2);
    }
    assert_eq!(chunked, before_views);

    chunked.advance_to(SimTick(5)).unwrap();
    chunked.advance_to(SimTick(8)).unwrap();
    chunked.advance_to(SimTick(10)).unwrap();

    let mut stepped = World::new(ScenarioDef::s2_detour_default()).unwrap();
    stepped.apply_command(default_cmd());
    for _ in 0..10 {
        stepped.step_tick();
    }

    assert_eq!(chunked, single);
    assert_eq!(stepped, single);
    assert_eq!(chunked.view(), single.view());
    assert_eq!(chunked.state_digest(), single.state_digest());
}
