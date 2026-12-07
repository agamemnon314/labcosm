use sim_core::{
    DayCycleConfig, MAX_SAFE_SIM_TIME_MS, Scenario, TimeAssignment, WorkSelectionMode, WorkerId,
    World,
    jobs::WorkRequestKind,
    needs::PersonalActivityKind,
    scenario::StationDef,
    spatial::GridPos,
    think_tree::{
        AttendanceState, DecisionTuning, JobGiverKind, ThinkCheck, ThinkCondition, ThinkContext,
        ThinkNode, ThinkOption,
    },
};

fn context(time_assignment: TimeAssignment) -> ThinkContext {
    ThinkContext {
        attendance: AttendanceState::OnDuty,
        time_assignment,
        active: true,
        food: 900,
        rest: 900,
        joy: 900,
        bladder: 900,
        return_requested: false,
        tuning: DecisionTuning::default(),
    }
}

/// Model a successful domain provider; the generic traversal itself must not
/// invent eligibility checks for a sequential Priority branch.
fn choose(context: &ThinkContext) -> (Option<ThinkOption>, Vec<ThinkCheck>) {
    let mut checks = Vec::new();
    let result = ThinkNode::pawn_root().try_issue(
        context,
        &mut |giver| (context.priority(giver) > 0).then(|| context.option(giver)),
        &mut checks,
    );
    (result, checks)
}

#[test]
fn unavailable_high_priority_needs_fall_through_to_a_real_job() {
    let context = ThinkContext {
        bladder: 0,
        food: 0,
        ..context(TimeAssignment::Work)
    };
    let mut checks = Vec::new();
    let selected = ThinkNode::pawn_root().try_issue(
        &context,
        &mut |giver| (giver == JobGiverKind::Work).then_some("feasible laboratory job"),
        &mut checks,
    );
    assert_eq!(selected, Some("feasible laboratory job"));
    assert_eq!(
        checks
            .iter()
            .map(|c| (c.giver, c.produced_job))
            .collect::<Vec<_>>(),
        vec![
            (JobGiverKind::Bladder, false),
            (JobGiverKind::Food, false),
            (JobGiverKind::Work, true),
        ]
    );
    assert!(
        checks
            .windows(2)
            .all(|pair| pair[0].priority > pair[1].priority)
    );
}

#[test]
fn sequential_priority_and_score_sorter_have_distinct_contracts() {
    let context = context(TimeAssignment::Work);
    assert_eq!(context.priority(JobGiverKind::Recreation), 0);
    let children = vec![
        ThinkNode::JobGiver(JobGiverKind::Recreation),
        ThinkNode::JobGiver(JobGiverKind::Work),
    ];
    let mut checks = Vec::new();
    let ordered = ThinkNode::Priority(children.clone()).try_issue(&context, &mut Some, &mut checks);
    assert_eq!(ordered, Some(JobGiverKind::Recreation));
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].priority, 0);
    assert!(checks[0].produced_job);

    checks.clear();
    let sorted = ThinkNode::PrioritySorter(children).try_issue(&context, &mut Some, &mut checks);
    assert_eq!(sorted, Some(JobGiverKind::Work));
    assert_eq!(
        checks.len(),
        1,
        "a zero-score branch must not call its provider"
    );
}

#[test]
fn nested_conditions_gate_providers_and_recursive_fallback_preserves_order() {
    let context = ThinkContext {
        food: 0,
        bladder: 0,
        ..context(TimeAssignment::Work)
    };
    let tree = ThinkNode::Priority(vec![
        ThinkNode::Conditional {
            condition: ThinkCondition::OffSite,
            child: Box::new(ThinkNode::JobGiver(JobGiverKind::Attendance)),
        },
        ThinkNode::PrioritySorter(vec![
            ThinkNode::JobGiver(JobGiverKind::Food),
            ThinkNode::Conditional {
                condition: ThinkCondition::OnDuty,
                child: Box::new(ThinkNode::Priority(vec![
                    ThinkNode::Conditional {
                        condition: ThinkCondition::Leaving,
                        child: Box::new(ThinkNode::JobGiver(JobGiverKind::Attendance)),
                    },
                    ThinkNode::JobGiver(JobGiverKind::Bladder),
                ])),
            },
        ]),
        ThinkNode::JobGiver(JobGiverKind::Work),
    ]);
    let mut called = Vec::new();
    let mut checks = Vec::new();
    let result = tree.try_issue(
        &context,
        &mut |giver| {
            called.push(giver);
            (giver == JobGiverKind::Food).then_some(giver)
        },
        &mut checks,
    );
    assert_eq!(result, Some(JobGiverKind::Food));
    assert_eq!(called, vec![JobGiverKind::Bladder, JobGiverKind::Food]);
    assert_eq!(checks.len(), called.len());
}

#[test]
fn tied_composite_scores_use_declaration_order_without_randomness() {
    let context = context(TimeAssignment::Work);
    // PD composites inherit their highest child score. Both branches therefore
    // have the work score, but the first branch deliberately tries idle first.
    let ordered_group = ThinkNode::Priority(vec![
        ThinkNode::JobGiver(JobGiverKind::Idle),
        ThinkNode::JobGiver(JobGiverKind::Work),
    ]);
    let work = ThinkNode::JobGiver(JobGiverKind::Work);
    for (children, expected) in [
        (
            vec![ordered_group.clone(), work.clone()],
            JobGiverKind::Idle,
        ),
        (vec![work, ordered_group], JobGiverKind::Work),
    ] {
        let tree = ThinkNode::PrioritySorter(children);
        for _ in 0..64 {
            let mut checks = Vec::new();
            assert_eq!(
                tree.try_issue(&context, &mut Some, &mut checks),
                Some(expected)
            );
            assert_eq!(checks.len(), 1);
        }
    }
}

#[test]
fn recreation_depends_on_schedule_and_return_intent_not_a_forced_slack_threshold() {
    let mut state = ThinkContext {
        joy: 0,
        ..context(TimeAssignment::Work)
    };
    assert_eq!(choose(&state).0, Some(ThinkOption::LabWork));
    state.time_assignment = TimeAssignment::Anything;
    assert_eq!(
        choose(&state).0,
        Some(ThinkOption::Personal(PersonalActivityKind::SlackCoffeeChat))
    );
    state.return_requested = true;
    assert_eq!(choose(&state).0, Some(ThinkOption::LabWork));
    state.food = 0;
    assert_eq!(
        choose(&state).0,
        Some(ThinkOption::Personal(PersonalActivityKind::EatMeal)),
        "a return request may suppress recreation but not an urgent need"
    );
}

#[test]
fn source_work_priorities_and_pd_offsite_schedule_are_explicit() {
    // These three values are source-backed GetPriority behavior, rather than
    // a snapshot of every PD tuning constant. Sleep is the documented adaptation.
    for (assignment, priority) in [
        (TimeAssignment::Work, 9_000),
        (TimeAssignment::Anything, 5_500),
        (TimeAssignment::Joy, 2_000),
    ] {
        assert_eq!(context(assignment).priority(JobGiverKind::Work), priority);
    }
    let mut state = ThinkContext {
        food: 0,
        ..context(TimeAssignment::Sleep)
    };
    assert_eq!(state.priority(JobGiverKind::Work), 0);
    assert_eq!(choose(&state).0, Some(ThinkOption::PunchOut));
    state.attendance = AttendanceState::OffSite;
    assert_eq!(
        choose(&state).0,
        None,
        "off-site staff must not perform on-site jobs"
    );
    state.time_assignment = TimeAssignment::Work;
    assert_eq!(choose(&state).0, Some(ThinkOption::PunchIn));
    state.attendance = AttendanceState::PunchingIn;
    assert!(
        choose(&state).1.is_empty(),
        "an attendance transition must not duplicate the job"
    );
}

#[test]
fn stopping_lab_admission_does_not_disable_a_workers_personal_needs() {
    let state = ThinkContext {
        active: false,
        food: 0,
        ..context(TimeAssignment::Work)
    };
    assert_eq!(
        choose(&state).0,
        Some(ThinkOption::Personal(PersonalActivityKind::EatMeal))
    );
    assert_eq!(state.priority(JobGiverKind::Work), 0);
}

#[test]
fn configurable_need_threshold_changes_the_decision_at_its_boundary() {
    let mut state = context(TimeAssignment::Work);
    state.tuning.urgent_food = 500;
    state.tuning.hungry_food = 700;
    state.tuning.validate().unwrap();
    state.food = 499;
    assert_eq!(
        choose(&state).0,
        Some(ThinkOption::Personal(PersonalActivityKind::EatMeal))
    );
    state.food = 500;
    assert_eq!(choose(&state).0, Some(ThinkOption::LabWork));
}

#[test]
fn decision_configuration_rejects_invalid_clocks_and_threshold_ordering() {
    let defaults = DecisionTuning::default();
    defaults.validate().unwrap();
    let mut invalid = defaults.clone();
    invalid.reconsider_ms = 0;
    assert!(invalid.validate().is_err());
    invalid.reconsider_ms = MAX_SAFE_SIM_TIME_MS + 1;
    assert!(invalid.validate().is_err());
    invalid = defaults.clone();
    invalid.urgent_food = invalid.hungry_food + 1;
    assert!(invalid.validate().is_err());
    invalid = defaults.clone();
    invalid.urgent_rest = invalid.tired_rest + 1;
    assert!(invalid.validate().is_err());
    invalid = defaults.clone();
    invalid.urgent_bladder = invalid.low_bladder + 1;
    assert!(invalid.validate().is_err());
    invalid = defaults.clone();
    invalid.joy_schedule_target = 1_001;
    assert!(invalid.validate().is_err());
    let mut boundary = defaults;
    boundary.reconsider_ms = MAX_SAFE_SIM_TIME_MS;
    boundary.urgent_food = 0;
    boundary.hungry_food = 1_000;
    boundary.validate().unwrap();
}

#[test]
fn renaming_a_worker_cannot_choose_a_different_low_joy_activity() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/single_order.json"
    );
    let mut scenario: Scenario =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    scenario.day_cycle = Some(DayCycleConfig {
        ms_per_game_hour: 120_000,
        start_hour: 8,
        apply_room_speed_effects: false,
    });
    scenario.work_selection_mode = WorkSelectionMode::Managed;
    scenario.initial_orders.clear();
    scenario.workers[0].initial_schedule = Some(vec![TimeAssignment::Work; 24]);
    scenario.needs_tuning.initial.joy = 0;
    let mut lounge: StationDef = scenario.stations[0].clone();
    lounge.id = sim_core::StationId::new("lounge").unwrap();
    lounge.kind = sim_core::StationKind::Lounge;
    lounge.footprint = vec![GridPos::new(6, 1)];
    lounge.entry_pos = GridPos::new(5, 1);
    lounge.facility_capacity = Some(4);
    scenario.stations.push(lounge);

    let mut selected = Vec::new();
    for id in ["a", "worker-renamed-with-a-different-length"] {
        scenario.workers[0].id = WorkerId::new(id).unwrap();
        let world = World::new(scenario.clone()).unwrap();
        let snapshot = world.snapshot().unwrap();
        let assignment = snapshot
            .state
            .assignments
            .values()
            .next()
            .expect("idle activity");
        assert!(matches!(
            assignment.kind,
            WorkRequestKind::Personal {
                activity: PersonalActivityKind::IdleWander,
                ..
            }
        ));
        selected.push(assignment.kind.clone());
    }
    assert_eq!(selected[0], selected[1]);
}
