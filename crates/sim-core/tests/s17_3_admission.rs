use sim_core::*;

fn manual(w: &mut World) -> CommandOutcome {
    w.apply_command(Command::StartManualCheck {
        worker_id: WorkerId(1),
        station_id: StationId(1),
        duration_ticks: None,
    })
}
fn rejected(w: &mut World, why: ActionBlock) {
    let before = w.physical_projection();
    let result = manual(w);
    assert!(
        matches!(result,CommandOutcome::Rejected{reason:RejectReason::ActionBlocked{ref reason}} if *reason==why),
        "{result:?}"
    );
    assert_eq!(before, w.physical_projection());
}
fn chamber(clean: u16) -> ScenarioDef {
    let mut sc = ScenarioDef::s17_physical();
    sc.worker.pos = sc.station.interaction_pos;
    sc.room_zones=vec![serde_json::from_value(serde_json::json!({"id":1,"name":"R","seed_pos":sc.worker.pos,"initial_cleanliness_permille":clean,"min_cleanliness_permille":800,"shed_per_tick_permille":7})).unwrap()];
    sc
}
fn batch(clean: u16) -> World {
    batch_ticks(clean, 1)
}
fn batch_ticks(clean: u16, work: u64) -> World {
    let mut sc = chamber(clean);
    sc.station.physical_mode = None;
    sc.station.batch_spec = StationBatchSpec {
        mode: BatchProcessMode::ParallelBatch,
        capacity_units: 2,
        max_cycles_before_cip: 1,
        family_setup_ticks: 0,
    };
    sc.task_graph = Some(TaskGraphDef {
        nodes: vec![TaskNodeDef::Atomic {
            id: TaskId(1),
            name: "Cohort".into(),
            parent_id: None,
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(1),
                    },
                    family_id: Some(FamilyId(1)),
                    batch: BatchDemand {
                        units: 1,
                        min_batch_units: 1,
                        max_wait_ticks: None,
                    },
                    ..Default::default()
                },
                personnel: PersonnelSpec::default(),
                material: MaterialSpec::default(),
                time: TimeSpec {
                    work_ticks: work,
                    auto_ticks: 4,
                    ..Default::default()
                },
                cost: CostSpec::default(),
            }),
        }],
        edges: vec![],
    });
    World::new(sc).unwrap()
}
#[test]
fn dirty_room_blocks_cohort_and_direct_work() {
    let mut w = batch(400);
    w.advance_to(SimTick(2)).unwrap();
    assert!(
        w.view()
            .task_blocks
            .iter()
            .any(|b| matches!(b.reason, TaskBlockReason::RoomCleanlinessTooLow { .. }))
    );
    assert!(w.view().station.active_batch.is_none());
    rejected(&mut w, ActionBlock::RoomContaminated);
}
#[test]
fn manual_check_respects_running_batch_then_dirty_machine() {
    let mut w = batch(1000);
    w.advance_to(SimTick(2)).unwrap();
    assert!(w.view().station.active_batch.is_some());
    rejected(&mut w, ActionBlock::ActiveBatch);
    w.advance_to(SimTick(6)).unwrap();
    rejected(&mut w, ActionBlock::MachineUnavailable);
}
#[test]
fn direct_work_checks_skills_and_sheds_without_orders() {
    let mut sc = chamber(1000);
    sc.worker.skills = SkillMask::NONE;
    sc.station.required_skills = Some(SkillMask::ENGINEERING);
    rejected(
        &mut World::new(sc.clone()).unwrap(),
        ActionBlock::MissingSkill,
    );
    sc.worker.skills = SkillMask::ENGINEERING;
    let mut w = World::new(sc).unwrap();
    assert!(matches!(manual(&mut w), CommandOutcome::Accepted { .. }));
    w.advance_to(SimTick(4)).unwrap();
    assert_eq!(w.view().rooms[0].cleanliness_permille, 972);
}

#[test]
fn batch_without_samples_and_autonomous_setup_recheck_at_commit() {
    let mut permitted = chamber(800);
    permitted
        .station
        .physical_mode
        .as_mut()
        .unwrap()
        .start_trigger = StartTrigger::ImmediateOnLoad;
    let mut auto = World::new(permitted).unwrap();
    auto.apply_command(Command::EnqueueAutonomousSelfCheck {
        station_id: StationId(1),
        setup_ticks: Some(2),
        auto_ticks: Some(4),
        assigned_worker: None,
    });
    for mut w in [auto, batch_ticks(800, 2)] {
        assert!(w.view().worker.busy);
        w.step_tick();
        assert!(w.view().worker.busy);
        w.step_tick();
        assert!(!w.view().worker.busy);
        assert!(w.process(StationId(1)).is_none());
        assert!(w.view().station.active_batch.is_none());
        assert!(w.view().reservations.is_empty());
        w.validate_invariants().unwrap();
    }
}
#[test]
fn unmounted_room_sanitization_commits_only_at_the_last_tick() {
    let mut w = World::new_physical_only(chamber(400).split().0).unwrap();
    let cmd = Command::SubmitAction {
        action: PhysicalAction::SanitizeRoom {
            worker_id: WorkerId(1),
            room_id: RoomId(1),
            duration_ticks: 2,
        },
    };
    let CommandOutcome::Accepted { job_id, .. } = w.apply_command(cmd.clone()) else {
        panic!()
    };
    w.step_tick();
    w.apply_command(Command::CancelJob { job_id });
    assert_eq!(w.view().rooms[0].cleanliness_permille, 400);
    w.apply_command(cmd);
    w.advance_to(SimTick(3)).unwrap();
    assert_eq!(w.view().rooms[0].cleanliness_permille, 1000);
    assert!(matches!(manual(&mut w), CommandOutcome::Accepted { .. }));
}
