use sim_core::*;

const S20_SCENARIO: &str = include_str!("../../../scenarios/demos/s20_facilities.json");
const S20_CMDS: &str = include_str!("../../../scenarios/demos/s20_commands.json");

#[derive(serde::Deserialize)]
struct ScriptInput {
    at_tick: u64,
    cmd: Command,
}

#[test]
fn counterexample_1_operator_channel_cannot_mutate_station_supply() {
    let bad_action = serde_json::json!({
        "kind": "set_supply",
        "station_id": 4,
        "available": false
    });
    assert!(serde_json::from_value::<PhysicalAction>(bad_action).is_err());

    let bad_cmd = serde_json::json!({
        "kind": "submit_action",
        "action": {
            "kind": "set_supply",
            "station_id": 4,
            "available": false
        }
    });
    assert!(serde_json::from_value::<Command>(bad_cmd).is_err());

    let sc: ScenarioDef = serde_json::from_str(S20_SCENARIO).unwrap();
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let out = w.apply_intervention(WorldIntervention::SetStationSupply {
        station_id: StationId(4),
        available: false,
    });
    assert_eq!(
        out,
        CommandOutcome::EquipmentUpdated {
            station_id: StationId(4)
        }
    );
    assert!(
        w.view()
            .stations
            .iter()
            .any(|s| s.id == StationId(4) && s.supply_interrupted)
    );
    assert!(matches!(
        w.physical_events().last().unwrap().kind,
        PhysicalEventKind::SupplyChanged {
            station: StationId(4),
            available: false
        }
    ));
}

#[test]
fn counterexample_2_three_layer_admissibility_and_emergency_off_shift_transfer() {
    let mut base = ScenarioDef::s17_physical();
    base.room = RoomRect {
        width: 6,
        height: 4,
    };
    base.worker.pos = GridPos { x: 1, y: 1 };
    base.worker.shift = Some(ShiftSchedule {
        cycle_ticks: 20,
        on_duty: vec![ShiftWindow {
            start_tick: 10,
            end_tick: 20,
        }],
    });
    base.worker.ergonomics = Some(WorkerErgonomics {
        initial_fatigue_permille: 850,
        work_fatigue_per_tick_permille: 10,
        move_fatigue_per_tick_permille: 5,
        sterile_suit_fatigue_bonus_permille: 0,
        idle_recovery_per_tick_permille: 1,
        rest_room_recovery_per_tick_permille: 2,
        rest_threshold_permille: 700,
        resume_threshold_permille: 200,
        enforce_cleanroom_gown: false,
    });
    base.storage_slots[0].pos = GridPos { x: 1, y: 0 };
    base.storage_slots[0].interaction_pos = GridPos { x: 1, y: 1 };
    let mut dest = base.storage_slots[0].clone();
    dest.id = StorageSlotId(2);
    dest.name = "紧急冷柜".into();
    dest.pos = GridPos { x: 3, y: 0 };
    dest.interaction_pos = GridPos { x: 3, y: 1 };
    base.storage_slots.push(dest);

    // 2a. Default physical-only mode: off-shift & fatigued worker can perform emergency transfer.
    let mut w = World::new_physical_only(base.clone().split().0).unwrap();
    assert!(!w.view().worker.on_duty);
    assert!(w.view().worker.recovering_fatigue);

    let pickup = PhysicalAction::PickupSample {
        worker_id: WorkerId(1),
        sample_id: SampleId(1),
        slot_id: StorageSlotId(1),
    };
    assert!(!matches!(
        w.apply_command(Command::SubmitAction { action: pickup }),
        CommandOutcome::Rejected { .. }
    ));
    w.step_tick();
    assert!(!matches!(
        w.apply_command(Command::SubmitAction {
            action: PhysicalAction::MoveWorker {
                worker_id: WorkerId(1),
                destination: GridPos { x: 3, y: 1 },
            },
        }),
        CommandOutcome::Rejected { .. }
    ));
    w.advance_to(SimTick(3)).unwrap();
    assert!(!matches!(
        w.apply_command(Command::SubmitAction {
            action: PhysicalAction::PlaceSample {
                worker_id: WorkerId(1),
                sample_id: SampleId(1),
                slot_id: StorageSlotId(2),
            },
        }),
        CommandOutcome::Rejected { .. }
    ));
    w.step_tick();
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );

    // 2b. Explicit SchedulePolicy gates physical actions with OffShiftPolicy / FatigueRestPolicy.
    let mut shift_locked = base.clone();
    shift_locked
        .schedule_policy
        .enforce_shift_on_physical_actions = true;
    let w_shift = World::new_physical_only(shift_locked.split().0).unwrap();
    assert_eq!(
        w_shift.check_action(&pickup),
        Err(ActionBlock::OffShiftPolicy)
    );
    assert_eq!(
        ActionBlock::OffShiftPolicy.category(),
        ActionCategory::Workflow
    );

    let mut fatigue_locked = base.clone();
    fatigue_locked.worker.shift = None;
    fatigue_locked
        .schedule_policy
        .enforce_fatigue_rest_on_physical_actions = true;
    let w_fat = World::new_physical_only(fatigue_locked.split().0).unwrap();
    assert_eq!(
        w_fat.check_action(&pickup),
        Err(ActionBlock::FatigueRestPolicy)
    );
    assert_eq!(
        ActionBlock::FatigueRestPolicy.category(),
        ActionCategory::Workflow
    );

    // 2c. Layer 2 InstitutionProfile toggles vs Layer 1 immutable natural laws.
    let mut relaxed = base;
    relaxed.worker.skills = SkillMask::NONE;
    relaxed.station.required_skills = Some(SkillMask::ENGINEERING);
    relaxed.station.equipment.supply_loss = SupplyLossPolicy::Pause;
    relaxed.institution = InstitutionProfile {
        enforce_skills: false,
        enforce_credentials: false,
        enforce_cleanliness: false,
        enforce_thermal_compromise: false,
    };
    let mut w_relaxed = World::new_physical_only(relaxed.split().0).unwrap();
    assert!(w_relaxed.check_action(&pickup).is_ok());
    // Layer 1 still rejects non-existent worker or supply-interrupted station.
    w_relaxed.apply_intervention(WorldIntervention::SetStationSupply {
        station_id: StationId(1),
        available: false,
    });
    w_relaxed.apply_command(Command::SubmitAction { action: pickup });
    w_relaxed.step_tick();
    w_relaxed.apply_command(Command::SubmitAction {
        action: PhysicalAction::MoveWorker {
            worker_id: WorkerId(1),
            destination: w_relaxed.view().station.interaction_pos,
        },
    });
    w_relaxed.advance_to(SimTick(6)).unwrap();
    assert_eq!(
        w_relaxed.check_action(&PhysicalAction::LoadChamber {
            worker_id: WorkerId(1),
            sample_id: SampleId(1),
            station_id: StationId(1),
        }),
        Err(ActionBlock::MachineUnavailable)
    );
}

#[test]
fn counterexample_2d_airlock_passage_returns_in_airlock_passage() {
    let mut sc: ScenarioDef = serde_json::from_str(S20_SCENARIO).unwrap();
    sc.room_zones[1].kind = RoomZoneKind::CleanroomGradeB;
    sc.extra_workers
        .iter_mut()
        .find(|w| w.id == WorkerId(5))
        .unwrap()
        .ergonomics = Some(WorkerErgonomics {
        initial_fatigue_permille: 0,
        work_fatigue_per_tick_permille: 0,
        move_fatigue_per_tick_permille: 0,
        sterile_suit_fatigue_bonus_permille: 0,
        idle_recovery_per_tick_permille: 1,
        rest_room_recovery_per_tick_permille: 2,
        rest_threshold_permille: 900,
        resume_threshold_permille: 300,
        enforce_cleanroom_gown: true,
    });
    sc.extra_workers
        .iter_mut()
        .find(|w| w.id == WorkerId(6))
        .unwrap()
        .pos = GridPos { x: 6, y: 4 };
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let req = PhysicalAction::MoveWorker {
        worker_id: WorkerId(5),
        destination: GridPos { x: 7, y: 3 },
    };
    let CommandOutcome::Accepted { job_id, .. } =
        w.apply_command(Command::SubmitAction { action: req })
    else {
        panic!()
    };
    // At t=2, worker 5 is inside the airlock; after CancelJob they must exit before accepting new actions.
    w.advance_to(SimTick(2)).unwrap();
    let mut inside_copy = w.clone();
    inside_copy.apply_intervention(WorldIntervention::CancelJob { job_id });
    assert_eq!(
        inside_copy.check_action(&req),
        Err(ActionBlock::InAirlockPassage)
    );

    // At t=4, worker 5 is in CleanroomGradeB gowning transition; CancelJob still enforces InAirlockPassage.
    w.advance_to(SimTick(4)).unwrap();
    w.apply_intervention(WorldIntervention::CancelJob { job_id });
    assert_eq!(w.check_action(&req), Err(ActionBlock::InAirlockPassage));
    assert_eq!(
        ActionBlock::InAirlockPassage.category(),
        ActionCategory::Physical
    );
}

#[test]
fn counterexample_3_worker_observation_sees_local_facts_without_cross_room_leaks() {
    let sc: ScenarioDef = serde_json::from_str(S20_SCENARIO).unwrap();
    let inputs: Vec<ScriptInput> = serde_json::from_str(S20_CMDS).unwrap();
    let mut w = World::new_physical_only(sc.split().0).unwrap();

    for t in 0..5 {
        for entry in inputs.iter().filter(|e| e.at_tick == t) {
            let outcome = w.apply_command(entry.cmd.clone());
            assert!(
                !matches!(outcome, CommandOutcome::Rejected { .. }),
                "{outcome:?}"
            );
        }
        if t < 4 {
            w.step_tick();
        }
    }

    let obs = w.observe_worker(WorkerId(1)).unwrap();
    assert_eq!(obs.room, Some(RoomId(1)));
    assert!(obs.equipment.contains(&StationId(1)));
    assert!(obs.equipment.contains(&StationId(4)));
    assert!(!obs.equipment.contains(&StationId(3)));

    // Station 1 fault lamp and operation version visible locally; Station 3 absent.
    let panel_1 = obs
        .stations
        .iter()
        .find(|p| p.station_id == StationId(1))
        .unwrap();
    assert!(panel_1.fault);
    assert!(panel_1.under_repair);
    assert!(matches!(panel_1.operation, Some(OperationDef::Load { .. })));
    assert!(!obs.stations.iter().any(|p| p.station_id == StationId(3)));

    // Room protection outage + reserve_left == 0 visible for Room 1 only.
    assert_eq!(obs.room_capabilities.len(), 1);
    assert_eq!(obs.room_capabilities[0].room, RoomId(1));
    assert_eq!(obs.room_capabilities[0].station, StationId(4));
    assert!(obs.room_capabilities[0].supply_interrupted);
    assert_eq!(obs.room_capabilities[0].reserve_left, 0);

    // Local storage slots & exposure visible; sample 2 in Room 1 is compromised at t=4.
    assert!(
        obs.visible_slots
            .iter()
            .any(|s| s.slot_id == StorageSlotId(2))
    );
    let s2 = obs
        .visible_samples
        .iter()
        .find(|s| s.sample_id == SampleId(2))
        .unwrap();
    assert!(s2.thermally_compromised);
    assert_eq!(s2.max_ambient_exposure_ticks, Some(2));
    assert_eq!(
        s2.protection,
        (ProtectionSource::Ambient, StorageCondition::Ambient)
    );

    // Adjacent airlock door visibility (phase/queue/occupant), zero remote room workers.
    assert_eq!(obs.adjacent_doors.len(), 1);
    assert_eq!(obs.adjacent_doors[0].door_id, DoorId(1));
    assert!(obs.adjacent_doors[0].interlock_phase.is_some());
    assert!(
        !obs.colocated_workers
            .iter()
            .any(|p| p.worker_id == WorkerId(6))
    );
    assert!(
        obs.colocated_workers
            .iter()
            .any(|p| p.worker_id == WorkerId(7))
    );

    // Remote console in East room grants panel visibility ONLY for the networked station.
    let mut sc_remote: ScenarioDef = serde_json::from_str(S20_SCENARIO).unwrap();
    sc_remote.station.equipment.remote_console = Some(GridPos { x: 6, y: 3 });
    let w_remote = World::new_physical_only(sc_remote.split().0).unwrap();
    let east_obs = w_remote.observe_worker(WorkerId(6)).unwrap();
    assert_eq!(east_obs.room, Some(RoomId(2)));
    assert!(east_obs.equipment.contains(&StationId(1)));
    assert!(east_obs.equipment.contains(&StationId(3)));
    assert!(!east_obs.equipment.contains(&StationId(2)));
    assert!(!east_obs.equipment.contains(&StationId(4)));
    assert!(east_obs.room_capabilities.is_empty());
}
