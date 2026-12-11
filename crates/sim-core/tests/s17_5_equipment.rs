use PhysicalAction::*;
use sim_core::*;
const W: WorkerId = WorkerId(1);
const E: StationId = StationId(1);
const S: SampleId = SampleId(1);
fn rig() -> ScenarioDef {
    let mut sc = ScenarioDef::s17_physical();
    sc.worker.pos = sc.station.interaction_pos;
    sc.worker.tray_capacity = 2;
    sc.storage_slots[0].interaction_pos = sc.worker.pos;
    sc.samples[0].max_ambient_exposure_ticks = Some(25);
    sc.storage_slots.push(StorageSlotDef {
        id: StorageSlotId(2),
        name: "B".into(),
        pos: GridPos { x: 4, y: 2 },
        ..sc.storage_slots[0].clone()
    });
    sc.samples.push(SampleDef {
        id: SampleId(2),
        name: "S2".into(),
        home_slot: StorageSlotId(2),
        ..sc.samples[0].clone()
    });
    sc.station.batch_spec = StationBatchSpec {
        mode: BatchProcessMode::ParallelBatch,
        capacity_units: 2,
        max_cycles_before_cip: 1,
        family_setup_ticks: 0,
    };
    sc.station.equipment.output_capacity = Some(1);
    sc.station.physical_mode = Some(EquipmentModeSpec {
        family_id: Some(FamilyId(1)),
        ..EquipmentModeSpec::immediate(2, 3, 1)
    });
    sc
}
fn submit(w: &mut World, action: PhysicalAction) -> CommandOutcome {
    let out = w.apply_command(Command::SubmitAction { action });
    assert!(!matches!(out, CommandOutcome::Rejected { .. }), "{out:?}");
    out
}
fn carry(sc: ScenarioDef, n: u32) -> World {
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    for i in 1..=n {
        submit(
            &mut w,
            PickupSample {
                worker_id: W,
                sample_id: SampleId(i),
                slot_id: StorageSlotId(i),
            },
        );
        w.step_tick();
    }
    w
}
fn load() -> PhysicalAction {
    LoadBatch {
        worker_id: W,
        station_id: E,
    }
}
fn single() -> PhysicalAction {
    LoadChamber {
        worker_id: W,
        station_id: E,
        sample_id: S,
    }
}
fn unload() -> PhysicalAction {
    UnloadChamber {
        worker_id: W,
        station_id: E,
        sample_id: S,
    }
}
fn restore(w: &World) -> World {
    World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap()
}
#[test]
fn a7_parallel_cycle_counts_once_and_backpressure_keeps_the_second_sample() {
    let mut w = carry(rig(), 2);
    submit(&mut w, load());
    w.advance_to(SimTick(3)).unwrap();
    let mut replay = restore(&w);
    w.advance_to(SimTick(7)).unwrap();
    replay.advance_to(SimTick(7)).unwrap();
    assert_eq!(w.save_snapshot(), replay.save_snapshot());
    let v = w.view();
    assert_eq!(v.station.output_samples, vec![S]);
    let b = v.station.active_batch.unwrap();
    assert_eq!(b.ticks_remaining, 0);
    assert!(b.members.iter().all(|m| m.task_ref.is_none()));
    assert!(b.members[0].released && !b.members[1].released);
    assert_eq!(w.material_claim(SampleId(2)), Some(MaterialClaim::Batch(E)));
    assert!(matches!(
        v.station.machine_state,
        MachineState::DirtyNeedsCip { cycles_used: 1, .. }
    ));
    let mut w = restore(&w);
    w.advance_to(SimTick(9)).unwrap();
    submit(&mut w, unload());
    w.step_tick();
    w.step_tick();
    assert_eq!(w.view().station.output_samples, vec![SampleId(2)]);
    assert!(w.view().station.active_batch.is_none());
    assert_eq!(
        w.physical_events()
            .iter()
            .filter(|e| matches!(e.kind, PhysicalEventKind::BatchCompleted { .. }))
            .count(),
        1
    );
    for (member, sample) in [S, SampleId(2)].into_iter().enumerate() {
        let done: Vec<_> = w
            .physical_events()
            .iter()
            .filter(|e| {
                matches!(
            e.kind, PhysicalEventKind::BatchMemberCompleted {station:E,member:i,sample:Some(s),..}
            if i==member && s==sample)
            })
            .collect();
        assert_eq!(done.len(), 1);
        assert!(done[0].tick <= SimTick(9));
        assert_eq!(
            w.physical_events()
                .iter()
                .filter(|e| matches!(e.kind,
            PhysicalEventKind::OutputAvailable {station:E,sample:s} if s==sample))
                .count(),
            1
        );
    }
    assert!(w.view().task_graph.nodes.is_empty());
}
#[test]
fn explicit_start_and_supply_loss_preserve_remaining_work() {
    let mut sc = rig();
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    sc.station.equipment.supply_loss = SupplyLossPolicy::Pause;
    let mut w = carry(sc, 2);
    let CommandOutcome::Accepted { job_id, .. } = submit(&mut w, load()) else {
        unreachable!()
    };
    w.advance_to(SimTick(6)).unwrap();
    assert!(w.view().station.active_batch.unwrap().awaiting_start);
    submit(
        &mut w,
        StartBatch {
            station_id: E,
            setup_job_id: job_id,
        },
    );
    w.step_tick();
    w.apply_intervention(WorldIntervention::SetStationSupply {
        station_id: E,
        available: false,
    });
    let mut w = restore(&w);
    let before = w.view().samples[0].ambient_exposure_ticks;
    w.advance_to(SimTick(9)).unwrap();
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, before + 2);
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 2);
    w.apply_intervention(WorldIntervention::SetStationSupply {
        station_id: E,
        available: true,
    });
    w.advance_to(SimTick(11)).unwrap();
    assert_eq!(w.view().station.output_samples, vec![S]);
}
#[test]
fn a13_same_machine_same_admission_and_boundaries() {
    let mut sc = rig();
    sc.worker.skills = SkillMask::NONE;
    sc.station.required_skills = Some(SkillMask::ENGINEERING);
    let w = carry(sc, 1);
    for a in [load(), single()] {
        assert_eq!(w.check_action(&a), Err(ActionBlock::MissingSkill));
    }
    let mut sc = rig();
    sc.room_zones=vec![serde_json::from_value(serde_json::json!({"id":1,"name":"R","seed_pos":sc.worker.pos,"initial_cleanliness_permille":400,"min_cleanliness_permille":800})).unwrap()];
    let w = carry(sc, 1);
    for a in [load(), single()] {
        assert_eq!(w.check_action(&a), Err(ActionBlock::RoomContaminated));
    }
    let mut a = carry(rig(), 1);
    let mut b = a.clone();
    submit(&mut a, single());
    submit(&mut b, load());
    for t in 2..=6 {
        a.step_tick();
        b.step_tick();
        assert_eq!(
            a.view().samples[0].location,
            b.view().samples[0].location,
            "t={t}"
        );
        assert_eq!(
            a.view().station.machine_state,
            b.view().station.machine_state
        );
    }
    assert_eq!(b.view().station.output_samples, vec![S]);
}
#[test]
fn ambient_chamber_keeps_counting_and_a_chilled_chamber_protects() {
    for (condition, delta) in [(None, 3), (Some(StorageCondition::Cold4C), 0)] {
        let mut sc = rig();
        sc.station.equipment.chamber_condition = condition;
        let mut w = carry(sc, 1);
        submit(&mut w, single());
        w.advance_to(SimTick(3)).unwrap();
        let before = w.view().samples[0].ambient_exposure_ticks;
        w.advance_to(SimTick(6)).unwrap();
        assert_eq!(w.view().samples[0].ambient_exposure_ticks, before + delta);
    }
}
#[test]
fn interrupted_load_leaves_the_whole_tray_and_releases_the_station() {
    let mut sc = rig();
    sc.samples[0].max_ambient_exposure_ticks = Some(3);
    let mut w = carry(sc, 2);
    submit(&mut w, load());
    w.advance_to(SimTick(4)).unwrap();
    assert!(w.view().samples[0].thermally_compromised);
    assert_eq!(w.view().worker.carried_samples.len(), 2);
    assert!(w.view().reservations.is_empty());
    assert!(w.view().station.active_batch.is_none());
    restore(&w).validate_invariants().unwrap();
}

#[test]
fn held_batch_can_be_unloaded_without_an_output_buffer() {
    let mut sc = rig();
    sc.station.equipment.output_capacity = Some(0);
    sc.station
        .physical_mode
        .as_mut()
        .unwrap()
        .completion_disposition = CompletionDisposition::HoldInChamber;
    let mut w = carry(sc, 2);
    submit(&mut w, load());
    w.advance_to(SimTick(7)).unwrap();
    assert!(w.view().station.output_samples.is_empty());
    for sample_id in [S, SampleId(2)] {
        submit(
            &mut w,
            UnloadChamber {
                station_id: E,
                worker_id: W,
                sample_id,
            },
        );
        w.step_tick();
    }
    assert!(w.view().station.active_batch.is_none());
    assert_eq!(w.view().worker.carried_samples.len(), 2);
    assert!(w.view().samples.iter().all(|s| s.completed_stations == [E]));
    assert_eq!(
        w.physical_events()
            .iter()
            .filter(|e| matches!(e.kind, PhysicalEventKind::BatchCompleted { .. }))
            .count(),
        1
    );
    w.validate_invariants().unwrap();
}

#[test]
fn an_unstarted_batch_withdrawal_does_not_record_a_completed_cycle() {
    let mut sc = rig();
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    let mut w = carry(sc, 1);
    submit(&mut w, load());
    w.advance_to(SimTick(3)).unwrap();
    submit(&mut w, unload());
    w.step_tick();
    assert_eq!(w.view().worker.carried_sample, Some(S));
    assert!(w.view().samples[0].completed_stations.is_empty());
    assert_eq!(w.view().station.machine_state, MachineState::CleanReady);
}

#[test]
fn batch_identity_is_independent_of_setup_job_and_persists() {
    let mut sc = rig();
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    let mut w = carry(sc, 2);
    submit(&mut w, load());
    w.advance_to(SimTick(4)).unwrap();
    let b = w.view().station.active_batch.unwrap();
    assert_ne!(b.id.0, b.setup_job_id.0);
    assert_eq!(
        w.check_action(&StartBatchRun {
            station_id: E,
            process_id: ProcessId(b.id.0 + 1)
        }),
        Err(ActionBlock::WrongProcess)
    );
    let mut w = restore(&w);
    submit(
        &mut w,
        StartBatchRun {
            station_id: E,
            process_id: b.id,
        },
    );
    submit(
        &mut w,
        Supervise {
            process_id: b.id,
            worker_id: W,
            attention_permille: 200,
        },
    );
    let mut w = restore(&w);
    assert_eq!(w.supervisor(b.id), Some((W, 200)));
    w.advance_to(SimTick(7)).unwrap();
    assert_eq!(w.supervisor(b.id), None);
    assert_eq!(w.physical_events().iter().filter(|e| matches!(e.kind, PhysicalEventKind::BatchMemberCompleted {process,..} if process == b.id)).count(),2);
    let old = w
        .save_snapshot_json()
        .unwrap()
        .replace(SNAPSHOT_SCHEMA_V8, SNAPSHOT_SCHEMA_V6);
    assert!(World::load_snapshot_json(&old).is_err());
}

#[test]
fn practice_credits_only_the_manual_skill_and_preserves_machine_time() {
    let mut sc = rig();
    let p = Practice {
        xp: 0,
        threshold: 2.try_into().unwrap(),
        trained_rate: 1500.try_into().unwrap(),
    };
    sc.worker.training.load_practice = Some(p);
    sc.worker.training.check_practice = Some(p);
    sc.station.physical_mode.as_mut().unwrap().load_ticks = 5;
    let mut w = carry(sc, 1);
    let out = submit(&mut w, load());
    assert!(matches!(
        out,
        CommandOutcome::Accepted {
            expected_end_tick: SimTick(5),
            ..
        }
    ));
    w.advance_to(SimTick(3)).unwrap();
    assert_eq!(w.training(W).unwrap().0.load_practice.unwrap().xp, 2);
    let mut w = restore(&w);
    w.advance_to(SimTick(5)).unwrap();
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 3);
    w.advance_to(SimTick(8)).unwrap();
    let profile = w.training(W).unwrap().0;
    assert_eq!(profile.load_practice.unwrap().xp, 4);
    assert_eq!(profile.check_practice.unwrap().xp, 0);
}
#[test]
fn regulated_start_requires_named_authorized_worker_at_declared_console() {
    let mut sc = rig();
    let scope = CredentialScope::Station(E);
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    sc.station.equipment.credential = Some(CredentialRule {
        scope,
        policy: CredentialPolicy::StartOnly,
    });
    sc.station.equipment.remote_console = Some(sc.worker.pos);
    sc.worker.training.credentials.push(Credential {
        issued_by_session: None,
        scope,
        expires_at: Some(SimTick(4)),
    });
    let remote_scope = CredentialScope::Operation(OperationScopeId(45));
    sc.station.equipment.remote_credential = Some(CredentialRule {
        scope: remote_scope,
        policy: CredentialPolicy::StartOnly,
    });
    sc.worker.training.credentials[0].expires_at = None;
    sc.worker.training.credentials.push(Credential {
        issued_by_session: None,
        scope: remote_scope,
        expires_at: Some(SimTick(4)),
    });
    let mut w = carry(sc, 1);
    submit(&mut w, load());
    w.advance_to(SimTick(3)).unwrap();
    let id = w.view().station.active_batch.unwrap().id;
    let action = StartRun {
        station_id: E,
        process_id: id,
        operator: W,
        remote: true,
    };
    assert!(
        w.check_action(&StartBatchRun {
            station_id: E,
            process_id: id
        })
        .is_err()
    );
    let mut alternate = restore(&w);
    submit(&mut alternate, action);
    w.step_tick();
    assert_eq!(
        w.check_action(&action),
        Err(ActionBlock::InstitutionalCredential)
    );
    assert!(
        w.check_action(&StartRun {
            station_id: E,
            process_id: id,
            operator: W,
            remote: false
        })
        .is_ok()
    );
}

#[test]
fn operation_selects_named_members_and_repair_resumes_same_run() {
    let mut sc = rig();
    sc.station.equipment.operation = Some(OperationDef::Load {
        version: 1.try_into().unwrap(),
        container: sc.samples[0].container,
    });
    sc.station.equipment.service = Some(ServiceDef {
        spare: None,
        max_intervals: 2.try_into().unwrap(),
        repair_ticks: 2.try_into().unwrap(),
        required_skill: SkillMask::NONE,
    });
    sc.station.physical_mode.as_mut().unwrap().auto_ticks = 4;
    let mut w = carry(sc, 2);
    let cmd = |samples| Command::LoadSelection {
        worker_id: W,
        station_id: E,
        version: 1,
        samples,
    };
    assert!(matches!(
        w.apply_command(cmd(vec![S, S])),
        CommandOutcome::Rejected { .. }
    ));
    assert!(w.check_action(&load()).is_err());
    assert!(matches!(
        w.apply_command(cmd(vec![S])),
        CommandOutcome::Accepted { .. }
    ));
    w.advance_to(SimTick(6)).unwrap();
    let b = w.view().station.active_batch.unwrap();
    assert_eq!(b.members.len(), 1);
    assert_eq!(b.ticks_remaining, 2);
    assert_eq!(
        w.view().samples[1].location,
        SampleLocation::CarriedBy { worker_id: W }
    );
    let repair = Maintain {
        station_id: E,
        operator: W,
        generation: 0,
    };
    submit(&mut w, repair);
    w.step_tick();
    let mut w = restore(&w);
    w.step_tick();
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 2);
    assert!(w.check_action(&repair).is_err());
    w.advance_to(SimTick(10)).unwrap();
    assert_eq!(w.physical_events().iter().filter(|e|matches!(e.kind,PhysicalEventKind::BatchMemberCompleted{process,..} if process==b.id)).count(),1);
}

#[test]
fn old_withdrawal_cannot_take_the_same_sample_in_a_new_run() {
    let mut sc = rig();
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    let mut w = carry(sc, 1);
    submit(&mut w, load());
    w.advance_to(SimTick(3)).unwrap();
    let p1 = w.sample_process(S).unwrap();
    let take = |p| TakeFromRun {
        station_id: E,
        worker_id: W,
        sample_id: S,
        process_id: p,
    };
    submit(&mut w, take(p1));
    w.step_tick();
    submit(&mut w, load());
    w.advance_to(SimTick(6)).unwrap();
    let mut w = restore(&w);
    let p2 = w.sample_process(S).unwrap();
    assert_ne!(p1, p2);
    let before = w.physical_projection();
    assert_eq!(w.check_action(&take(p1)), Err(ActionBlock::WrongProcess));
    assert!(matches!(
        w.apply_command(Command::SubmitAction { action: take(p1) }),
        CommandOutcome::Rejected { .. }
    ));
    assert_eq!(before, w.physical_projection());
    submit(&mut w, take(p2));
}

#[test]
fn monitored_cycle_pauses_without_staff_and_resumes_after_restore() {
    let mut sc = rig();
    sc.station.equipment.supervision = Some(300.try_into().unwrap());
    let mut w = carry(sc, 1);
    submit(&mut w, load());
    w.advance_to(SimTick(4)).unwrap();
    let before = w.view().station.active_batch.unwrap();
    assert_eq!(before.ticks_remaining, 3);
    submit(
        &mut w,
        Supervise {
            process_id: before.id,
            worker_id: W,
            attention_permille: 300,
        },
    );
    let mut w = restore(&w);
    w.step_tick();
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 2);
}

#[path = "support/s17_batch_identity.rs"]
mod batch_identity;
