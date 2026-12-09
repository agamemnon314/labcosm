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
    submit(
        &mut w,
        SetSupply {
            station_id: E,
            available: false,
        },
    );
    let mut w = restore(&w);
    let before = w.view().samples[0].ambient_exposure_ticks;
    w.advance_to(SimTick(9)).unwrap();
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, before + 2);
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 2);
    submit(
        &mut w,
        SetSupply {
            station_id: E,
            available: true,
        },
    );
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
