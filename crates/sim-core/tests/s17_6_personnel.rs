use PhysicalAction::*;
use sim_core::*;
const W: WorkerId = WorkerId(1);
const V: WorkerId = WorkerId(2);
const E: StationId = StationId(1);
const S: SampleId = SampleId(1);
fn rig(rate: u16) -> ScenarioDef {
    let mut sc = ScenarioDef::s17_physical();
    sc.worker.training.proficiency.rate_permille = rate;
    sc.worker.pos = sc.station.interaction_pos;
    sc.storage_slots[0].interaction_pos = sc.worker.pos;
    sc.station.physical_mode = Some(EquipmentModeSpec::immediate(3, 3, 1));
    sc
}
fn issue(w: &mut World, action: PhysicalAction) -> CommandOutcome {
    let result = w.apply_command(Command::SubmitAction { action });
    assert!(
        !matches!(result, CommandOutcome::Rejected { .. }),
        "{result:?}"
    );
    result
}
fn carry(sc: ScenarioDef) -> World {
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    issue(
        &mut w,
        PickupSample {
            worker_id: W,
            sample_id: S,
            slot_id: StorageSlotId(1),
        },
    );
    w.step_tick();
    w
}
fn load() -> PhysicalAction {
    LoadChamber {
        worker_id: W,
        sample_id: S,
        station_id: E,
    }
}
fn restore(w: &World) -> World {
    World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap()
}
#[test]
fn manual_work_is_fixed_point_and_automation_never_learns() {
    for (rate, ticks) in [(1500, 2), (750, 4), (1100, 3)] {
        let mut w = carry(rig(rate));
        let out = issue(&mut w, load());
        assert!(
            matches!(out,CommandOutcome::Accepted{expected_end_tick,..}if expected_end_tick==SimTick(ticks+1))
        );
        w.step_tick();
        assert_eq!(w.training(W).unwrap().1, 1);
        let mut copy = restore(&w);
        for t in 3..=ticks + 4 {
            w.step_tick();
            copy.step_tick();
            assert_eq!(w.save_snapshot(), copy.save_snapshot());
            if t < ticks + 1 {
                assert!(w.process(E).is_none());
            } else if t < ticks + 4 {
                assert_eq!(w.process(E).unwrap().ticks_remaining, ticks + 4 - t);
            }
        }
        assert_eq!(w.training(W).unwrap().1, ticks);
        assert_eq!(w.view().station.output_samples, vec![S]);
    }
}
fn licensed(policy: CredentialPolicy) -> ScenarioDef {
    let mut sc = rig(1000);
    sc.station.physical_mode.as_mut().unwrap().load_ticks = 2;
    let scope = CredentialScope::Station(E);
    sc.station.equipment.credential = Some(CredentialRule { scope, policy });
    sc.worker.training.credentials = vec![Credential {
        issued_by_session: None,
        scope,
        expires_at: Some(SimTick(3)),
    }];
    sc
}
#[test]
fn a12_scope_and_expiration_are_independent_of_capability() {
    let mut sc = licensed(CredentialPolicy::Continuous);
    sc.worker.skills = SkillMask::ALL;
    sc.worker.training.credentials[0].scope = CredentialScope::Operation(OperationScopeId(1));
    let mut w = carry(sc);
    let block = w.check_action(&load()).unwrap_err();
    assert_eq!(block, ActionBlock::InstitutionalCredential);
    assert_eq!(block.category(), ActionCategory::Credential);
    assert!(matches!(
        w.apply_command(Command::StartManualCheck {
            worker_id: W,
            station_id: E,
            duration_ticks: None
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked {
                reason: ActionBlock::InstitutionalCredential
            }
        }
    ));
    for policy in [CredentialPolicy::StartOnly, CredentialPolicy::Continuous] {
        let mut w = carry(licensed(policy));
        issue(&mut w, load());
        w.step_tick();
        let mut w = restore(&w);
        w.step_tick();
        if policy == CredentialPolicy::Continuous {
            assert_eq!(w.view().worker.carried_sample, Some(S));
            assert_eq!(w.training(W).unwrap().1, 1);
            assert!(w.process(E).is_none());
            assert!(w.view().reservations.is_empty());
            assert_eq!(
                w.check_action(&load()),
                Err(ActionBlock::InstitutionalCredential)
            );
            assert!(matches!(
                w.physical_events().last().unwrap().kind,
                PhysicalEventKind::AuthorizationExpired { .. }
            ));
        } else {
            assert_eq!(w.process(E).unwrap().ticks_remaining, 3);
            assert_eq!(w.training(W).unwrap().1, 2);
        }
    }
}
fn corridor(capacity: u8) -> World {
    corridor_size(capacity, false)
}
fn corridor_size(capacity: u8, double: bool) -> World {
    let mut sc = ScenarioDef::s17_physical();
    sc.samples.clear();
    sc.storage_slots.clear();
    sc.station.footprint_pos = GridPos { x: 6, y: 2 };
    sc.station.interaction_pos = GridPos { x: 6, y: 3 };
    sc.worker.pos = GridPos { x: 2, y: 3 };
    sc.extra_workers.push(WorkerDef {
        id: V,
        name: "V".into(),
        pos: GridPos { x: 4, y: 3 },
        ..Default::default()
    });
    sc.obstacles = (0..6)
        .filter(|&y| y != 3)
        .map(|y| GridPos { x: 3, y })
        .collect();
    sc.doors = vec![DoorDef {
        interlock: None,
        id: DoorId(1),
        name: "Gate".into(),
        pos: GridPos { x: 3, y: 3 },
        kind: DoorKind::Airlock,
        traversal_ticks: Some(2),
        max_occupants: capacity,
    }];
    sc.extra_workers[0].ergonomics = Some(WorkerErgonomics {
        initial_fatigue_permille: 80,
        work_fatigue_per_tick_permille: 11,
        move_fatigue_per_tick_permille: 7,
        sterile_suit_fatigue_bonus_permille: 0,
        idle_recovery_per_tick_permille: 3,
        rest_room_recovery_per_tick_permille: 5,
        rest_threshold_permille: 900,
        resume_threshold_permille: 100,
        enforce_cleanroom_gown: false,
    });
    let end = if double { 5 } else { 4 };
    if double {
        sc.extra_workers[0].pos.x = end;
        sc.doors.push(DoorDef {
            interlock: None,
            id: DoorId(2),
            pos: GridPos { x: 4, y: 3 },
            ..sc.doors[0].clone()
        });
        sc.obstacles
            .extend((0..6).filter(|&y| y != 3).map(|y| GridPos { x: 4, y }));
    }
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    for (worker_id, x) in [(V, 2), (W, end)] {
        issue(
            &mut w,
            MoveWorker {
                worker_id,
                destination: GridPos { x, y: 3 },
            },
        );
    }
    w
}
#[test]
fn finite_airlock_reserves_the_interval_and_restores_fifo() {
    for capacity in [1, 2] {
        let mut w = corridor(capacity);
        w.step_tick();
        let gate = w.airlocks().remove(0);
        assert_eq!(gate.occupants.len(), capacity as usize);
        assert_eq!(gate.occupants[0].0, W);
        if capacity == 1 {
            assert_eq!(gate.queue, vec![V]);
            assert_eq!(w.view().workers[1].fatigue_permille, 80);
        }
        let mut copy = restore(&w);
        for t in 2..=6 {
            w.step_tick();
            copy.step_tick();
            assert_eq!(w.save_snapshot(), copy.save_snapshot());
            let v = w.view();
            assert_eq!(v.worker.busy, t < 3);
            assert_eq!(v.workers[1].busy, t < if capacity == 1 { 6 } else { 3 });
            assert!(w.airlocks()[0].occupants.len() <= capacity as usize);
        }
    }
}
#[test]
fn cancelling_a_waiter_releases_its_place() {
    let mut w = corridor(1);
    w.step_tick();
    let job_id = w.view().workers[1].active_job_id.unwrap();
    w.apply_command(Command::CancelJob { job_id });
    assert!(w.airlocks()[0].queue.is_empty());
    assert_eq!(w.airlocks()[0].occupants.len(), 1);
    restore(&w).validate_invariants().unwrap();
}

#[test]
fn workflow_and_direct_admission_require_the_same_scope() {
    let mut sc = licensed(CredentialPolicy::StartOnly);
    sc.station.equipment.credential.as_mut().unwrap().scope =
        CredentialScope::Operation(OperationScopeId(42));
    let mut w = World::new(sc.clone()).unwrap();
    let cmd = Command::EnqueueManualCheck {
        station_id: E,
        duration_ticks: Some(2),
    };
    w.apply_command(cmd.clone());
    assert!(!w.view().worker.busy);
    assert!(w.view().task_blocks.iter().any(|b| matches!(
        b.reason,
        TaskBlockReason::CredentialRequired { station_id: E }
    )));
    sc.worker.training.credentials[0].scope = CredentialScope::Operation(OperationScopeId(42));
    let mut w = World::new(sc).unwrap();
    w.apply_command(cmd);
    assert!(w.view().worker.busy);
}
#[test]
fn expired_witness_prevents_a_joint_commit() {
    let mut sc = licensed(CredentialPolicy::Continuous);
    sc.worker.training.credentials[0].expires_at = None;
    sc.station.extra_interaction_pos = vec![GridPos { x: 4, y: 3 }];
    let mut other = sc.worker.clone();
    other.id = V;
    other.pos = sc.station.extra_interaction_pos[0];
    other.training.credentials[0].expires_at = Some(SimTick(2));
    sc.extra_workers.push(other);
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    issue(
        &mut w,
        JointCheck {
            station_id: E,
            operator: W,
            witness: V,
            witness_skill: SkillMask::NONE,
            duration_ticks: 2,
        },
    );
    w.advance_to(SimTick(2)).unwrap();
    assert!(w.view().reservations.is_empty());
    assert_eq!(w.view().completed_count, 0);
    assert!(w.cooperative_sessions().is_empty());
}

#[test]
fn cancel_in_gate_preserves_dwell_and_frees_the_corridor() {
    let mut w = corridor(1);
    w.step_tick();
    let job_id = w.view().worker.active_job_id.unwrap();
    w.apply_command(Command::CancelJob { job_id });
    let mut w = restore(&w);
    w.step_tick();
    assert_eq!(w.airlocks()[0].occupants[0].0, W);
    w.step_tick();
    assert!(w.airlocks()[0].occupants.is_empty());
    w.advance_to(SimTick(6)).unwrap();
    assert_eq!(w.view().workers[1].pos.x, 2);
}
#[test]
fn adjacent_airlocks_serialize_opposing_trips() {
    let mut w = corridor_size(1, true);
    w.step_tick();
    let mut w = restore(&w);
    w.advance_to(SimTick(10)).unwrap();
    assert_eq!(w.view().workers[0].pos.x, 5);
    assert_eq!(w.view().workers[1].pos.x, 2);
    assert!(
        w.airlocks()
            .iter()
            .all(|d| d.queue.is_empty() && d.occupants.is_empty())
    );
}
