use sim_core::{
    Command, CommandOutcome, RejectReason, ScenarioDef, SimError, SimTick, StationId,
    StationOccupancy, WorkerId, World,
};

fn default_cmd() -> Command {
    Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: None,
    }
}

#[test]
fn s1_01_hand_calculated_5_tick_timeline_and_no_double_completion() {
    let scenario = ScenarioDef::s1_default();
    let mut world = World::new(scenario).expect("valid S1 default scenario");

    // t=0 pre-start
    let v0 = world.view();
    assert_eq!(v0.now_tick, SimTick(0));
    assert!(!v0.worker.busy);
    assert_eq!(v0.worker.active_job_id, None);
    assert_eq!(v0.station.occupied_by, None);
    assert_eq!(v0.completed_count, 0);

    // t=0 accept start
    let outcome = world.apply_command(default_cmd());
    let job_id = match outcome {
        CommandOutcome::Accepted {
            job_id,
            start_tick,
            expected_end_tick,
        } => {
            assert_eq!(start_tick, SimTick(0));
            assert_eq!(expected_end_tick, SimTick(5));
            job_id
        }
        other => panic!("expected Accepted, got {other:?}"),
    };

    let v_start = world.view();
    assert!(v_start.worker.busy);
    assert_eq!(v_start.worker.active_job_id, Some(job_id));
    assert_eq!(v_start.worker.ticks_spent, 0);
    assert_eq!(v_start.worker.ticks_remaining, 5);
    assert_eq!(
        v_start.station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(1),
            job_id,
        })
    );
    assert_eq!(v_start.completed_count, 0);

    // t=4 must NOT be finished yet
    world.advance_to(SimTick(4)).expect("advance to 4");
    let v4 = world.view();
    assert_eq!(v4.now_tick, SimTick(4));
    assert!(v4.worker.busy);
    assert_eq!(v4.worker.ticks_spent, 4);
    assert_eq!(v4.worker.ticks_remaining, 1);
    assert_eq!(
        v4.station.occupied_by,
        Some(StationOccupancy {
            worker_id: WorkerId(1),
            job_id,
        })
    );
    assert_eq!(v4.completed_count, 0);

    // t=5 finishes once and releases both worker and station
    world.advance_to(SimTick(5)).expect("advance to 5");
    let v5 = world.view();
    assert_eq!(v5.now_tick, SimTick(5));
    assert!(!v5.worker.busy);
    assert_eq!(v5.worker.active_job_id, None);
    assert_eq!(v5.station.occupied_by, None);
    assert_eq!(v5.completed_count, 1);
    assert_eq!(v5.completions.len(), 1);
    assert_eq!(v5.completions[0].job_id, job_id);
    assert_eq!(v5.completions[0].start_tick, SimTick(0));
    assert_eq!(v5.completions[0].completed_tick, SimTick(5));
    assert_eq!(v5.completions[0].duration_ticks, 5);

    // t=20 stays completed exactly once
    world.advance_to(SimTick(20)).expect("advance to 20");
    let v20 = world.view();
    assert_eq!(v20.now_tick, SimTick(20));
    assert!(!v20.worker.busy);
    assert_eq!(v20.station.occupied_by, None);
    assert_eq!(v20.completed_count, 1);
}

#[test]
fn s1_02_duplicate_start_while_running_is_rejected_without_resetting_progress() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    let CommandOutcome::Accepted { job_id, .. } = world.apply_command(default_cmd()) else {
        panic!("expected start accepted");
    };
    world.advance_to(SimTick(2)).unwrap();

    let snapshot_before_dup = world.clone();
    let dup_outcome = world.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: Some(10),
    });
    assert_eq!(
        dup_outcome,
        CommandOutcome::Rejected {
            reason: RejectReason::WorkerBusy {
                worker_id: WorkerId(1),
                active_job_id: job_id,
            }
        }
    );
    assert_eq!(
        world, snapshot_before_dup,
        "rejected start must not mutate world"
    );

    world.advance_to(SimTick(5)).unwrap();
    let v5 = world.view();
    assert_eq!(v5.completed_count, 1);
    assert_eq!(v5.completions[0].completed_tick, SimTick(5));
    assert_eq!(v5.completions[0].duration_ticks, 5);
}

#[test]
fn s1_03_invalid_station_worker_duration_and_backward_time_never_mutate_world() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    world.advance_to(SimTick(3)).unwrap();
    let before = world.clone();

    assert_eq!(
        world.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(99),
            station_id: StationId(1),
            duration_ticks: None,
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::UnknownWorker {
                worker_id: WorkerId(99),
            }
        }
    );
    assert_eq!(world, before);

    assert_eq!(
        world.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(1),
            station_id: StationId(99),
            duration_ticks: None,
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::UnknownStation {
                station_id: StationId(99),
            }
        }
    );
    assert_eq!(world, before);

    assert_eq!(
        world.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(1),
            station_id: StationId(1),
            duration_ticks: Some(0),
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::InvalidDuration { duration_ticks: 0 }
        }
    );
    assert_eq!(world, before);

    assert_eq!(
        world.advance_to(SimTick(1)),
        Err(SimError::BackwardAdvance {
            current: SimTick(3),
            target: SimTick(1),
        })
    );
    assert_eq!(world, before);
}

#[test]
fn s1_04_paused_real_time_does_not_advance_and_views_have_zero_side_effects() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    world.apply_command(default_cmd());
    assert!(world.is_paused());

    // Wall-clock time while paused must advance 0 simulation ticks.
    let ticks_ran = world.advance_real_time(120.0, 5);
    assert_eq!(ticks_ran, 0);
    assert_eq!(world.now_tick(), SimTick(0));
    assert_eq!(world.view().completed_count, 0);

    // Calling view() 100 times mutates nothing.
    let before_views = world.clone();
    let first_view = world.view();
    for _ in 0..100 {
        assert_eq!(world.view(), first_view);
    }
    assert_eq!(world, before_views);

    // Unpausing and advancing 5 real seconds at 1x finishes the 5-tick job.
    world.set_paused(false);
    assert_eq!(world.advance_real_time(5.0, 1), 5);
    assert_eq!(world.now_tick(), SimTick(5));
    assert_eq!(world.view().completed_count, 1);
}

#[test]
fn s1_05_chunked_and_step_tick_match_single_advance_to() {
    let mut single = World::new(ScenarioDef::s1_default()).unwrap();
    single.apply_command(default_cmd());
    single.advance_to(SimTick(5)).unwrap();

    let mut chunked = World::new(ScenarioDef::s1_default()).unwrap();
    chunked.apply_command(default_cmd());
    chunked.advance_to(SimTick(2)).unwrap();
    chunked.advance_to(SimTick(4)).unwrap();
    chunked.advance_to(SimTick(5)).unwrap();

    let mut stepped = World::new(ScenarioDef::s1_default()).unwrap();
    stepped.apply_command(default_cmd());
    for _ in 0..5 {
        stepped.step_tick();
    }

    assert_eq!(chunked, single);
    assert_eq!(stepped, single);
    assert_eq!(chunked.view(), single.view());
    assert_eq!(chunked.state_digest(), single.state_digest());
}

#[test]
fn s1_06_changing_scenario_duration_to_7_completes_at_t7_without_code_changes() {
    let raw = include_str!("../../../scenarios/s1_manual_check.json");
    let mut scenario: ScenarioDef = serde_json::from_str(raw).expect("parse s1_manual_check.json");
    assert_eq!(scenario.station.default_check_duration_ticks, 5);

    scenario.station.default_check_duration_ticks = 7;
    let mut world = World::new(scenario).expect("valid duration-7 scenario");
    let outcome = world.apply_command(default_cmd());
    assert!(matches!(
        outcome,
        CommandOutcome::Accepted {
            expected_end_tick: SimTick(7),
            ..
        }
    ));

    world.advance_to(SimTick(6)).unwrap();
    let v6 = world.view();
    assert_eq!(v6.completed_count, 0);
    assert_eq!(v6.worker.ticks_remaining, 1);
    assert!(v6.worker.busy);

    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(v7.completed_count, 1);
    assert_eq!(v7.completions[0].completed_tick, SimTick(7));
    assert!(!v7.worker.busy);
    assert_eq!(v7.station.occupied_by, None);
}
