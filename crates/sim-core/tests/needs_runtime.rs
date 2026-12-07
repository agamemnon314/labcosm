use sim_core::needs::{
    ActivityParameters, ActivityProgress, ActivityTuning, AttendanceState, NeedDelta, NeedLevels,
    NeedRates, NeedsContext, NeedsTuning, PersonalActivityKind, WorkerColonyState,
};
use sim_core::time::MAX_SAFE_SIM_TIME_MS;
use sim_core::{DayCycleConfig, SimTime, TimeAssignment};

fn clock() -> DayCycleConfig {
    DayCycleConfig {
        ms_per_game_hour: 1000,
        start_hour: 8,
        apply_room_speed_effects: false,
    }
}

fn worker(clock: &DayCycleConfig, tuning: &NeedsTuning) -> WorkerColonyState {
    WorkerColonyState::new_with_tuning(
        clock.ms_per_game_hour,
        vec![TimeAssignment::Work; 24],
        "test shift".to_string(),
        clock.start_hour,
        tuning,
    )
}

#[test]
fn initial_needs_are_explicit_and_do_not_encode_worker_order_or_future_schedule() {
    let mut balanced = vec![TimeAssignment::Work; 24];
    balanced[18] = TimeAssignment::Joy;
    let a = WorkerColonyState::new(1000, 0, balanced, "balanced".to_string(), 8);
    let b = WorkerColonyState::new(
        1000,
        1234,
        vec![TimeAssignment::Work; 24],
        "full work".to_string(),
        8,
    );
    assert_eq!(a.food_pm_ms, b.food_pm_ms);
    assert_eq!(a.rest_pm_ms, b.rest_pm_ms);
    assert_eq!(a.joy_pm_ms, b.joy_pm_ms);
    assert_eq!(a.bladder_pm_ms, b.bladder_pm_ms);

    let tuning = NeedsTuning {
        initial: NeedLevels {
            food: 100,
            rest: 200,
            joy: 300,
            bladder: 400,
        },
        ..NeedsTuning::default()
    };
    let configured = worker(&clock(), &tuning);
    assert_eq!(configured.food(1000), 100);
    assert_eq!(configured.rest(1000), 200);
    assert_eq!(configured.joy(1000), 300);
    assert_eq!(configured.bladder(1000), 400);
}

#[test]
fn settling_before_work_transition_accounts_each_interval_at_its_actual_rate() {
    let day = clock();
    let needs = NeedsTuning::default();
    let activities = ActivityTuning::default();
    let mut state = worker(&day, &needs);
    state.advance_needs(
        SimTime(500),
        &day,
        NeedsContext::default(),
        &needs,
        &activities,
    );
    state.advance_needs(
        SimTime(1000),
        &day,
        NeedsContext {
            heavy_work: true,
            ..NeedsContext::default()
        },
        &needs,
        &activities,
    );
    assert_eq!(state.food_pm_ms, 860_000 - 500 * 85 - 500 * 100);
    assert_eq!(state.rest_pm_ms, 900_000 - 500 * 70 - 500 * 115);
    assert_eq!(state.joy_pm_ms, 820_000 - 500 * 65 - 500 * 165);
    assert_eq!(state.bladder_pm_ms, 840_000 - 500 * 95 - 500 * 115);
}

#[test]
fn fractional_activity_recovery_and_saturation_are_independent_of_advance_chunks() {
    let day = clock();
    let needs = NeedsTuning {
        initial: NeedLevels {
            food: 990,
            rest: 10,
            joy: 300,
            bladder: 400,
        },
        ..NeedsTuning::default()
    };
    let activities = ActivityTuning {
        eat_meal: ActivityParameters {
            duration_ms: 17,
            gain: NeedDelta {
                food: 333,
                rest: -167,
                joy: 17,
                bladder: -39,
            },
        },
        ..ActivityTuning::default()
    };
    let context = NeedsContext {
        activity: Some(ActivityProgress {
            kind: PersonalActivityKind::EatMeal,
            started_at_ms: SimTime::ZERO,
            duration_ms: 17,
        }),
        ..NeedsContext::default()
    };
    let original = worker(&day, &needs);
    let once = original.projected(SimTime(17), &day, context, &needs, &activities);
    assert_eq!(original.needs_last_updated_ms, SimTime::ZERO);
    assert_eq!(original.food_pm_ms, 990_000);
    let mut split = original;
    for time in [1, 2, 5, 6, 11, 16, 17] {
        split.advance_needs(SimTime(time), &day, context, &needs, &activities);
    }
    assert_eq!(once, split);
    assert_eq!(once.food_pm_ms, 1_000_000);
    assert_eq!(once.rest_pm_ms, 0);
    assert_eq!(once.joy_pm_ms, 300_000 + 17_000 - 17 * 65);
    assert_eq!(once.bladder_pm_ms, 400_000 - 39_000 - 17 * 95);
    assert_eq!(once.personal_break_ms, 17);
}

#[test]
fn canceling_halfway_keeps_only_earned_recovery_and_does_not_award_completion_bonus() {
    let day = clock();
    let needs = NeedsTuning {
        initial: NeedLevels {
            food: 200,
            ..NeedsTuning::default().initial
        },
        ..NeedsTuning::default()
    };
    let mut activities = ActivityTuning::default();
    activities.eat_meal.duration_ms = 100;
    let context = NeedsContext {
        activity: Some(ActivityProgress {
            kind: PersonalActivityKind::EatMeal,
            started_at_ms: SimTime::ZERO,
            duration_ms: 100,
        }),
        ..NeedsContext::default()
    };
    let mut state = worker(&day, &needs);
    state.advance_needs(SimTime(50), &day, context, &needs, &activities);
    assert_eq!(state.food_pm_ms, 200_000 + 400_000 - 50 * 85);
    assert_eq!(state.personal_break_ms, 50);
    state.advance_needs(
        SimTime(100),
        &day,
        NeedsContext::default(),
        &needs,
        &activities,
    );
    assert_eq!(state.food_pm_ms, 200_000 + 400_000 - 100 * 85);
    assert_eq!(state.personal_break_ms, 50);
}

#[test]
fn activity_does_not_recover_needs_while_walking_or_after_its_end() {
    let day = clock();
    let needs = NeedsTuning {
        initial: NeedLevels {
            food: 50,
            ..NeedsTuning::default().initial
        },
        ..NeedsTuning::default()
    };
    let mut activities = ActivityTuning::default();
    activities.eat_meal.duration_ms = 200;
    let context = NeedsContext {
        activity: Some(ActivityProgress {
            kind: PersonalActivityKind::EatMeal,
            started_at_ms: SimTime(100),
            duration_ms: 200,
        }),
        ..NeedsContext::default()
    };
    let original = worker(&day, &needs);
    let once = original.projected(SimTime(400), &day, context, &needs, &activities);
    let mut split = original;
    for time in [50, 99, 100, 101, 237, 299, 300, 301, 400] {
        split.advance_needs(SimTime(time), &day, context, &needs, &activities);
    }
    assert_eq!(once, split);
    assert_eq!(once.food_pm_ms, 50_000 + 800_000 - 400 * 85);
    assert_eq!(once.personal_break_ms, 200);
}

#[test]
fn overtime_counts_only_schedule_intersections_across_midnight_and_many_days() {
    let day = DayCycleConfig {
        start_hour: 22,
        ..clock()
    };
    let needs = NeedsTuning::default();
    let activities = ActivityTuning::default();
    let mut original = worker(&day, &needs);
    for hour in [23, 0, 1] {
        original.schedule[hour] = TimeAssignment::Sleep;
    }
    let context = NeedsContext::default();
    let first_night = original.projected(SimTime(4500), &day, context, &needs, &activities);
    assert_eq!(first_night.overtime_ms, 3000);

    let target = 24_000 * 5000 + 4500;
    let once = original.projected(SimTime(target), &day, context, &needs, &activities);
    let mut split = original;
    for time in [750, 1250, 2500, 4500, 48_937, target] {
        split.advance_needs(SimTime(time), &day, context, &needs, &activities);
    }
    assert_eq!(once, split);
    assert_eq!(once.overtime_ms, 5001 * 3000);
}

#[test]
fn offsite_recovery_does_not_lower_preexisting_values_above_recovery_cap() {
    let day = clock();
    let needs = NeedsTuning {
        initial: NeedLevels {
            food: 1000,
            rest: 1000,
            joy: 1000,
            bladder: 1000,
        },
        ..NeedsTuning::default()
    };
    let activities = ActivityTuning::default();
    let mut state = worker(&day, &needs);
    state.attendance = AttendanceState::OffSite;
    state.advance_needs(
        SimTime(1000),
        &day,
        NeedsContext {
            offsite: true,
            ..NeedsContext::default()
        },
        &needs,
        &activities,
    );
    assert_eq!(state.food(1000), 1000);
    assert_eq!(state.rest(1000), 1000);
    assert_eq!(state.joy(1000), 1000);
    assert_eq!(state.bladder(1000), 1000);
    assert_eq!(state.overtime_ms, 0);
}

#[test]
fn tuning_rejects_unrepresentable_levels_and_invalid_activity_duration() {
    let mut needs = NeedsTuning::default();
    assert!(needs.validate().is_ok());
    needs.initial.food = 1001;
    assert!(needs.validate().is_err());
    let mut activities = ActivityTuning::default();
    assert!(activities.validate().is_ok());
    activities.eat_meal.duration_ms = 0;
    assert!(activities.validate().is_err());
    activities.eat_meal.duration_ms = MAX_SAFE_SIM_TIME_MS + 1;
    assert!(activities.validate().is_err());
    activities.eat_meal.duration_ms = 1;
    activities.eat_meal.gain.food = 1001;
    assert!(activities.validate().is_err());
}

#[test]
fn largest_valid_clock_and_rates_do_not_overflow_integration() {
    let day = DayCycleConfig {
        ms_per_game_hour: MAX_SAFE_SIM_TIME_MS,
        ..clock()
    };
    let needs = NeedsTuning {
        idle_drain_per_hour: NeedRates {
            food: u32::MAX,
            rest: u32::MAX,
            joy: u32::MAX,
            bladder: u32::MAX,
        },
        ..NeedsTuning::default()
    };
    let mut activities = ActivityTuning::default();
    activities.eat_meal.duration_ms = MAX_SAFE_SIM_TIME_MS;
    activities.eat_meal.gain.food = 1000;
    let mut state = worker(&day, &needs);
    state.advance_needs(
        SimTime(MAX_SAFE_SIM_TIME_MS),
        &day,
        NeedsContext {
            activity: Some(ActivityProgress {
                kind: PersonalActivityKind::EatMeal,
                started_at_ms: SimTime::ZERO,
                duration_ms: MAX_SAFE_SIM_TIME_MS,
            }),
            ..NeedsContext::default()
        },
        &needs,
        &activities,
    );
    assert_eq!(state.food_pm_ms, 0);
    assert_eq!(state.rest_pm_ms, 0);
    assert_eq!(state.needs_last_updated_ms, SimTime(MAX_SAFE_SIM_TIME_MS));
}

#[test]
fn earlier_projection_cannot_rewind_the_settled_clock() {
    let day = clock();
    let needs = NeedsTuning::default();
    let activities = ActivityTuning::default();
    let mut state = worker(&day, &needs);
    state.advance_needs(
        SimTime(100),
        &day,
        NeedsContext::default(),
        &needs,
        &activities,
    );
    let earlier = state.projected(
        SimTime(99),
        &day,
        NeedsContext::default(),
        &needs,
        &activities,
    );
    assert_eq!(earlier, state);
}

#[test]
fn canonical_needs_validation_rejects_future_time_and_invalid_values() {
    let original = worker(&clock(), &NeedsTuning::default());
    assert!(original.validate_state(SimTime::ZERO, 1000).is_ok());
    let mut future = original.clone();
    future.needs_last_updated_ms = SimTime(1);
    assert!(future.validate_state(SimTime::ZERO, 1000).is_err());
    let mut overflow = original.clone();
    overflow.joy_pm_ms = 1_000_001;
    assert!(overflow.validate_state(SimTime::ZERO, 1000).is_err());
    let mut short_schedule = original;
    short_schedule.schedule.pop();
    assert!(short_schedule.validate_state(SimTime::ZERO, 1000).is_err());
}

#[test]
fn trend_directions_follow_configured_net_rates_and_saturation() {
    let day = clock();
    let mut needs = NeedsTuning::default();
    let activities = ActivityTuning {
        eat_meal: ActivityParameters {
            duration_ms: 1000,
            gain: NeedDelta {
                food: 0,
                rest: -20,
                joy: 100,
                bladder: 95,
            },
        },
        ..ActivityTuning::default()
    };
    let context = NeedsContext {
        activity: Some(ActivityProgress {
            kind: PersonalActivityKind::EatMeal,
            started_at_ms: SimTime::ZERO,
            duration_ms: 1000,
        }),
        ..NeedsContext::default()
    };
    let state = worker(&day, &needs);
    assert_eq!(
        state.trends(SimTime::ZERO, &day, context, &needs, &activities),
        [-1, -1, 1, 0],
        "eating does not imply recovery when the configured food gain is zero"
    );
    needs.initial = NeedLevels {
        food: 0,
        rest: 0,
        joy: 1000,
        bladder: 1000,
    };
    let at_bounds = worker(&day, &needs);
    assert_eq!(
        at_bounds.trends(SimTime::ZERO, &day, context, &needs, &activities),
        [0, 0, 0, 0]
    );
    assert_eq!(
        at_bounds.trends(
            SimTime::ZERO,
            &day,
            NeedsContext {
                offsite: true,
                ..NeedsContext::default()
            },
            &needs,
            &activities,
        ),
        [1, 1, 0, 0],
        "offsite recovery above its configured cap must display no growth"
    );
}
