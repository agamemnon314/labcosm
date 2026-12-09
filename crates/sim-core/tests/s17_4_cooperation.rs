use PhysicalAction::*;
use sim_core::*;
const W: WorkerId = WorkerId(1);
const V: WorkerId = WorkerId(2);
const E: StationId = StationId(1);
const S: SampleId = SampleId(1);
const C: StorageSlotId = StorageSlotId(1);
fn pair() -> ScenarioDef {
    let mut sc = ScenarioDef::s17_physical();
    sc.station.extra_interaction_pos = vec![GridPos { x: 4, y: 3 }];
    sc.worker.skills = SkillMask::ALL;
    sc.extra_workers = vec![WorkerDef {
        id: V,
        name: "V".into(),
        pos: sc.worker.pos,
        skills: SkillMask::ALL,
        ..Default::default()
    }];
    sc
}
fn submit(w: &mut World, a: PhysicalAction) -> CommandOutcome {
    w.apply_command(Command::SubmitAction { action: a })
}
fn accept(w: &mut World, a: PhysicalAction) -> JobId {
    let out = submit(w, a);
    let CommandOutcome::Accepted { job_id, .. } = out else {
        panic!("{out:?}")
    };
    job_id
}
fn joint() -> PhysicalAction {
    JointCheck {
        station_id: E,
        operator: W,
        witness: V,
        witness_skill: SkillMask::ENGINEERING,
        duration_ticks: 2,
    }
}
fn restore(w: &World) -> World {
    World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap()
}

#[test]
fn a4_first_pickup_owns_exactly_one_sample() {
    let mut w = World::new_physical_only(pair().split().0).unwrap();
    let pick = |worker_id| PickupSample {
        worker_id,
        sample_id: S,
        slot_id: C,
    };
    let j = accept(&mut w, pick(W));
    let before = w.save_snapshot();
    assert!(matches!(
        submit(&mut w, pick(V)),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked {
                reason: ActionBlock::SampleClaimed
            }
        }
    ));
    assert_eq!(w.save_snapshot(), before);
    assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(j)));
    w.step_tick();
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::CarriedBy { worker_id: W }
    );
}
fn at_station() -> ScenarioDef {
    let mut sc = pair();
    sc.worker.pos = sc.station.interaction_pos;
    sc.extra_workers[0].pos = GridPos { x: 6, y: 3 };
    sc
}
#[test]
fn a5_joint_work_waits_for_both_and_restores_the_barrier() {
    let mut w = World::new_physical_only(at_station().split().0).unwrap();
    let job = accept(&mut w, joint());
    let group = &w.cooperative_sessions()[0];
    assert_eq!(group.id, CoopGroupId(job.0));
    assert_eq!(group.members[1].role, CoopRole::Witness);
    assert!(group.members[0].ready && !group.members[1].ready);
    w.step_tick();
    let mut copy = restore(&w);
    for t in 2..=4 {
        w.step_tick();
        copy.step_tick();
        assert_eq!(w.save_snapshot(), copy.save_snapshot());
        if t < 4 {
            assert_eq!(w.view().worker.ticks_remaining, 4 - t);
        }
    }
    assert!(w.cooperative_sessions().is_empty());
    assert!(w.view().reservations.is_empty());
    assert!(w.view().workers.iter().all(|v| !v.busy));
    assert!(w.view().task_graph.nodes.is_empty());
}
#[test]
fn a6_joint_rejection_and_cancellation_are_atomic() {
    let mut sc = at_station();
    sc.extra_workers[0].skills = SkillMask::NONE;
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let before = w.save_snapshot();
    assert_eq!(w.check_action(&joint()), Err(ActionBlock::MissingSkill));
    submit(&mut w, joint());
    assert_eq!(w.save_snapshot(), before);
    let mut w = World::new_physical_only(at_station().split().0).unwrap();
    let mut same = joint();
    if let JointCheck { witness, .. } = &mut same {
        *witness = W;
    }
    assert_eq!(w.check_action(&same), Err(ActionBlock::RoleMismatch));
    accept(&mut w, joint());
    let job_id = w.cooperative_sessions()[0].members[1].job;
    w.apply_command(Command::CancelJob { job_id });
    assert!(w.view().workers.iter().all(|v| !v.busy));
    assert!(w.cooperative_sessions().is_empty());
    w.validate_invariants().unwrap();
}
#[test]
fn a11_handoff_moves_load_without_restarting_equipment() {
    let mut sc = pair();
    sc.worker.shift = Some(ShiftSchedule {
        cycle_ticks: 20,
        on_duty: vec![ShiftWindow {
            start_tick: 0,
            end_tick: 7,
        }],
    });
    sc.extra_workers[0].shift = Some(ShiftSchedule {
        cycle_ticks: 20,
        on_duty: vec![ShiftWindow {
            start_tick: 7,
            end_tick: 20,
        }],
    });
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    accept(
        &mut w,
        PickupSample {
            worker_id: W,
            sample_id: S,
            slot_id: C,
        },
    );
    w.step_tick();
    accept(
        &mut w,
        MoveWorker {
            worker_id: W,
            destination: GridPos { x: 3, y: 3 },
        },
    );
    w.advance_to(SimTick(3)).unwrap();
    accept(
        &mut w,
        LoadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
    );
    w.advance_to(SimTick(5)).unwrap();
    let id = w.process(E).unwrap().id;
    submit(
        &mut w,
        StartProcess {
            station_id: E,
            process_id: id,
        },
    );
    submit(
        &mut w,
        Supervise {
            worker_id: W,
            process_id: id,
            attention_permille: 400,
        },
    );
    assert_eq!(w.supervisor(id), Some((W, 400)));
    w.step_tick();
    let mut copy = restore(&w);
    w.step_tick();
    copy.step_tick();
    assert_eq!(w.save_snapshot(), copy.save_snapshot());
    assert_eq!(w.supervisor(id), Some((V, 400)));
    assert!(w.physical_events().iter().any(|e| e.tick == SimTick(7)
        && matches!(
            e.kind,
            PhysicalEventKind::SupervisionChanged {
                previous: Some(W),
                current: Some(V),
                attention_permille: 400,
                ..
            }
        )));
    let p = w.process(E).unwrap();
    assert_eq!(
        (p.started_by, p.ticks_remaining, p.sample_id),
        (W, 1, Some(S))
    );
    w.step_tick();
    assert_eq!(w.supervisor(id), None);
    assert_eq!(w.process(E).unwrap().ticks_remaining, 0);
}

#[test]
fn course_completion_needs_an_independent_assessor_and_expires() {
    let mut sc = pair();
    let a = WorkerId(3);
    sc.worker.pos = sc.station.interaction_pos;
    sc.extra_workers[0].pos = sc.station.extra_interaction_pos[0];
    sc.extra_workers.push(WorkerDef {
        id: a,
        name: "assessor".into(),
        pos: sc.worker.pos,
        ..Default::default()
    });
    let scope = CredentialScope::Station(E);
    sc.station.equipment.course = Some(CourseDef {
        mentor: W,
        assessor: a,
        scope,
        ticks: 2.try_into().unwrap(),
        validity: 3.try_into().unwrap(),
    });
    sc.station.equipment.credential = Some(CredentialRule {
        scope,
        policy: CredentialPolicy::Continuous,
    });
    for who in [&mut sc.worker, &mut sc.extra_workers[1]] {
        who.training.credentials.push(Credential {
            issued_by_session: None,
            scope,
            expires_at: None,
        });
    }
    let mut incapable = sc.clone();
    incapable.station.required_skills = Some(SkillMask::ALL);
    incapable.extra_workers[0].skills = SkillMask::NONE;
    let incapable = World::new_physical_only(incapable.split().0).unwrap();
    assert_eq!(
        incapable.check_action(&Train {
            station_id: E,
            mentor: W,
            trainee: V
        }),
        Err(ActionBlock::MissingSkill)
    );
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let id = accept(
        &mut w,
        Train {
            station_id: E,
            mentor: W,
            trainee: V,
        },
    );
    let assess = |assessor| Assess {
        station_id: E,
        assessor,
        trainee: V,
        session: CoopGroupId(id.0),
    };
    assert!(w.check_action(&assess(a)).is_err());
    w.advance_to(SimTick(4)).unwrap();
    let mut w = restore(&w);
    assert_eq!(w.training(V).unwrap().0.courses.len(), 1);
    let rule = CredentialRule {
        scope,
        policy: CredentialPolicy::Continuous,
    };
    assert!(!w.training(V).unwrap().0.permits(rule, w.now_tick()));
    assert!(w.check_action(&assess(W)).is_err());
    assert!(w.check_action(&assess(a)).is_ok());
    let independent = Command::StartManualCheck {
        station_id: E,
        worker_id: V,
        duration_ticks: Some(1),
    };
    assert!(matches!(
        w.apply_command(independent.clone()),
        CommandOutcome::Rejected { .. }
    ));
    submit(&mut w, assess(a));
    assert!(w.training(V).unwrap().0.permits(rule, w.now_tick()));
    assert_eq!(
        w.training(V)
            .unwrap()
            .0
            .credentials
            .last()
            .unwrap()
            .issued_by_session,
        Some(CoopGroupId(id.0))
    );
    let mut tampered: serde_json::Value =
        serde_json::from_str(&w.save_snapshot_json().unwrap()).unwrap();
    let issued =
        &mut tampered["world"]["workers"][1]["training"]["credentials"][0]["issued_by_session"];
    assert!(issued.is_number());
    *issued = serde_json::json!(9999);
    assert!(World::load_snapshot_json(&tampered.to_string()).is_err());
    assert!(w.check_action(&assess(a)).is_err());
    let mut certified = restore(&w);
    assert!(matches!(
        certified.apply_command(independent),
        CommandOutcome::Accepted { .. }
    ));
    w.advance_to(SimTick(7)).unwrap();
    assert!(!w.training(V).unwrap().0.permits(rule, w.now_tick()));
}
