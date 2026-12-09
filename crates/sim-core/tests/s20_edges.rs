use sim_core::*;
const SC: &str = include_str!("../../../scenarios/demos/s20_facilities.json");

#[test]
fn one_checkpoint_preventive_service_fault_repair_and_cancel_while_faulted() {
    fn enqueue(w: &mut World, id: u64) -> TaskId {
        let graph = serde_json::from_value(serde_json::json!({"nodes":[{
            "node_kind":"atomic","id":id,"name":"cycle","auto_claim":true,"assigned_worker":1,
            "spec":{"facility":{"target":{"kind":"station","station_id":1}},
            "personnel":{"worker_count":1,"required_skills":1},"material":{"sample_flow":{"kind":"single","sample_id":1}},
            "time":{"work_ticks":1,"auto_ticks":4,"unload_ticks":1}}
        }]}))
        .unwrap();
        let CommandOutcome::TaskGraphEnqueued { task_ids, .. } =
            w.apply_command(Command::EnqueueTaskGraph { graph })
        else {
            panic!("enqueue")
        };
        task_ids[0]
    }
    fn maintain(w: &mut World) {
        assert!(matches!(
            w.apply_command(Command::SubmitAction {
                action: PhysicalAction::Maintain {
                    station_id: StationId(1),
                    operator: WorkerId(7),
                    generation: 0,
                }
            }),
            CommandOutcome::Accepted { .. }
        ));
    }
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    let service = sc.station.equipment.service.as_mut().unwrap();
    service.max_intervals = 6.try_into().unwrap();
    service.spare = Some(ReagentId(1));
    sc.reagent = Some(serde_json::from_value(serde_json::json!({
        "name":"one spare","stock_pos":{"x":3,"y":4},"interaction_pos":{"x":3,"y":3},"initial_stock":1
    })).unwrap());
    let mut base = World::new(sc).unwrap();
    enqueue(&mut base, 1);
    base.advance_to(SimTick(10)).unwrap();
    assert_eq!(
        base.view().station.service.worked,
        4,
        "{:?}",
        base.view().task_blocks
    );
    for (prevent, cancel) in [(true, false), (false, false), (false, true)] {
        let mut w = World::load_snapshot(base.save_snapshot()).unwrap();
        if prevent {
            maintain(&mut w);
        }
        w.advance_to(SimTick(12)).unwrap();
        let order = enqueue(&mut w, 2);
        w.advance_to(SimTick(16)).unwrap();
        assert_eq!(w.view().station.service.fault, !prevent);
        if !prevent {
            let process = w.process(StationId(1)).unwrap().id;
            if cancel {
                assert!(matches!(
                    w.apply_command(Command::CancelTask { task_id: order }),
                    CommandOutcome::CancelRequested { .. }
                ));
                assert_eq!(w.process(StationId(1)).unwrap().id, process);
                assert!(matches!(
                    w.view().samples[0].location,
                    SampleLocation::InsideStation { .. }
                ));
            }
            maintain(&mut w);
            w = World::load_snapshot(w.save_snapshot()).unwrap();
        }
        w.advance_to(SimTick(24)).unwrap();
        let v = w.view();
        assert_eq!(
            v.samples[0].location,
            SampleLocation::StorageSlot {
                slot_id: StorageSlotId(1)
            }
        );
        assert_eq!(v.reagent.unwrap().total_consumed, 1);
        assert_eq!(v.station.service.generation, 1);
        let task = v.tasks.iter().find(|t| t.id == order).unwrap();
        assert!(if cancel {
            matches!(task.status, TaskStatus::Cancelled { .. })
        } else {
            matches!(task.status, TaskStatus::Completed { .. })
        });
        let times = |select: fn(PhysicalEventKind) -> bool| {
            w.physical_events()
                .iter()
                .filter(|e| select(e.kind))
                .map(|e| e.tick.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            times(|k| matches!(k, PhysicalEventKind::EquipmentServiced { .. })),
            [if prevent { 12 } else { 18 }]
        );
        assert_eq!(
            times(|k| matches!(k, PhysicalEventKind::EquipmentFault { .. })),
            if prevent { vec![] } else { vec![16] }
        );
        assert_eq!(
            times(|k| matches!(k, PhysicalEventKind::ProcessPhysicallyCompleted { .. })),
            [6, if prevent { 18 } else { 20 }]
        );
    }
}

#[test]
fn real_v5_snapshot_written_by_the_prior_engine_is_rejected_at_the_header() {
    assert!(matches!(
        World::load_snapshot_json(include_str!("fixtures/s17-original-v5.json")),
        Err(SnapshotError::UnsupportedSchema { .. })
    ));
}
#[test]
fn reorder_does_not_change_derived_room_capability_and_a_wall_opening_merges_only_with_one_seed() {
    let sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    let original = World::new_physical_only(sc.clone().split().0)
        .unwrap()
        .room_capabilities();
    let mut alt = sc;
    alt.obstacles.reverse();
    alt.extra_stations.reverse();
    alt.storage_slots.reverse();
    alt.room_zones.reverse();
    alt.doors.reverse();
    assert_eq!(
        World::new_physical_only(alt.clone().split().0)
            .unwrap()
            .room_capabilities(),
        original
    );
    alt.doors.clear();
    alt.obstacles.retain(|p| p.x != 5);
    assert!(World::new_physical_only(alt.clone().split().0).is_err());
    alt.room_zones.retain(|r| r.id == RoomId(1));
    let merged = World::new_physical_only(alt.split().0).unwrap();
    assert_eq!(merged.view().rooms.len(), 1);
}
#[test]
fn two_versioned_load_steps_in_one_sop_keep_physical_sample_history() {
    let mut sc = ScenarioDef::s17_physical();
    sc.station.physical_mode = Some(EquipmentModeSpec::immediate(1, 2, 1));
    sc.samples[0].max_ambient_exposure_ticks = None;
    sc.station.equipment.operation = Some(OperationDef::Load {
        version: 1.try_into().unwrap(),
        container: sc.samples[0].container,
    });
    let mut second = sc.station.clone();
    second.id = StationId(2);
    second.footprint_pos = GridPos { x: 4, y: 2 };
    second.interaction_pos = GridPos { x: 4, y: 3 };
    sc.extra_stations.push(second);
    sc.sops=vec![serde_json::from_value(serde_json::json!({"id":1,"name":"Two checked operations","sample_slots":1,"steps":[{"key":1,"name":"Load A","target":{"kind":"stations","station_ids":[1]},"sample_mode":{"mode":"from_storage"},"work_ticks":1,"auto_ticks":2,"unload_ticks":1},{"key":2,"name":"Load B","target":{"kind":"stations","station_ids":[2]},"sample_mode":{"mode":"from_step_output","from_step_key":1},"work_ticks":1,"auto_ticks":2,"unload_ticks":1}],"edges":[{"from_step":1,"to_step":2,"kind":"end_to_start"}]})).unwrap()];
    sc.batch_orders = vec![BatchOrderDef {
        id: BatchOrderId(1),
        name: "actual order".into(),
        sop_id: SopId(1),
        samples: vec![SampleId(1)],
        release_tick: SimTick(0),
        due_tick: None,
        priority_offset: 0,
    }];
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(5)).unwrap();
    let mut restored = World::load_snapshot(w.save_snapshot()).unwrap();
    w.advance_to(SimTick(40)).unwrap();
    restored.advance_to(SimTick(40)).unwrap();
    assert_eq!(w.physical_projection(), restored.physical_projection());
    let v = w.view();
    assert_eq!(
        v.samples[0].completed_stations,
        [StationId(1), StationId(2)],
        "{:?}",
        v.task_blocks
    );
    assert!(v.task_graph.nodes.iter().any(|n| matches!(
        n,
        TaskNodeView::Composite {
            completed_tick: Some(_),
            ..
        }
    )));
}

#[test]
fn reversed_typed_batch_and_expiry_at_start_keep_members_and_orders_consistent() {
    fn batch(expiry: Option<SimTick>) -> World {
        let mut sc = ScenarioDef::s17_physical();
        sc.worker.pos = sc.station.interaction_pos;
        sc.worker.tray_capacity = 2;
        sc.storage_slots[0].interaction_pos = sc.worker.pos;
        let mut slot = sc.storage_slots[0].clone();
        slot.id = StorageSlotId(2);
        slot.pos = GridPos { x: 4, y: 2 };
        sc.storage_slots.push(slot);
        sc.samples[0].max_ambient_exposure_ticks = None;
        let mut sample = sc.samples[0].clone();
        sample.id = SampleId(2);
        sample.home_slot = StorageSlotId(2);
        sc.samples.push(sample);
        let mut mode = EquipmentModeSpec::immediate(2, 3, 1);
        mode.start_trigger = StartTrigger::ExplicitStart;
        sc.station.physical_mode = Some(mode);
        sc.station.equipment.operation = Some(OperationDef::Load {
            version: 1.try_into().unwrap(),
            container: sc.samples[0].container,
        });
        sc.station.batch_spec.mode = BatchProcessMode::ParallelBatch;
        sc.station.batch_spec.capacity_units = 2;
        let rule = CredentialRule {
            scope: CredentialScope::Station(StationId(1)),
            policy: CredentialPolicy::StartOnly,
        };
        sc.station.equipment.credential = Some(rule);
        sc.worker.training.credentials = vec![Credential {
            scope: rule.scope,
            expires_at: expiry,
            issued_by_session: None,
        }];
        let mut replacement = sc.worker.clone();
        replacement.id = WorkerId(2);
        replacement.training.credentials[0].expires_at = None;
        sc.extra_workers.push(replacement);
        let nodes:Vec<_>=[2,1].into_iter().enumerate().map(|(i,s)|serde_json::json!({"node_kind":"atomic","id":i+1,"name":"member","assigned_worker":1,"spec":{"facility":{"target":{"kind":"station","station_id":1},"batch":{"units":1,"min_batch_units":2}},"material":{"sample_flow":{"kind":"single","sample_id":s}},"time":{"work_ticks":2,"auto_ticks":3,"unload_ticks":1}}})).collect();
        sc.task_graph = Some(serde_json::from_value(serde_json::json!({"nodes":nodes})).unwrap());
        World::new(sc).unwrap()
    }
    for expires in [None, Some(SimTick(4))] {
        let mut w = batch(expires);
        w.advance_to(SimTick(3)).unwrap();
        let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
        w.advance_to(SimTick(4)).unwrap();
        if expires.is_none() {
            let b = w.view().station.active_batch.unwrap();
            assert_eq!(
                b.members
                    .iter()
                    .filter_map(|m| m.sample_id)
                    .collect::<Vec<_>>(),
                [SampleId(1), SampleId(2)]
            );
        } else {
            assert!(
                w.view()
                    .tasks
                    .iter()
                    .all(|t| !matches!(t.status, TaskStatus::AutonomousRunning { .. }))
            );
            assert!(
                !w.physical_events()
                    .iter()
                    .any(|e| matches!(e.kind, PhysicalEventKind::BatchStarted { .. }))
            );
        }
        w.advance_to(SimTick(25)).unwrap();
        let v = w.view();
        assert!(v.station.active_batch.is_none(), "{:?}", v.task_blocks);
        assert!(v.tasks.iter().all(|t| if expires.is_none() {
            matches!(t.status, TaskStatus::Completed { .. })
        } else {
            matches!(t.status, TaskStatus::Cancelled { .. })
        }));
    }
}

#[test]
fn cancellation_on_interlock_exit_preserves_the_unfinished_gown_dwell() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.room_zones[1].kind = RoomZoneKind::CleanroomGradeB;
    let w5 = sc
        .extra_workers
        .iter_mut()
        .find(|w| w.id == WorkerId(5))
        .unwrap();
    w5.ergonomics = Some(WorkerErgonomics {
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
    w.advance_to(SimTick(4)).unwrap();
    let before = w.observe_worker(WorkerId(5)).unwrap().worker;
    assert_eq!(before.pos, GridPos { x: 6, y: 3 });
    assert!(before.gowning_ticks_left > 0);
    w.apply_command(Command::CancelJob { job_id });
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    assert_eq!(
        w.observe_worker(WorkerId(5))
            .unwrap()
            .worker
            .gowning_ticks_left,
        before.gowning_ticks_left
    );
    assert!(w.check_action(&req).is_err());
    w.advance_to(SimTick(4 + u64::from(before.gowning_ticks_left)))
        .unwrap();
    let after = w.observe_worker(WorkerId(5)).unwrap().worker;
    assert_eq!(after.pos, before.pos);
    assert_eq!(after.gown, CleanroomGown::SterileSuitB);
    assert!(after.active_job_id.is_none());
}
#[test]
fn connected_thresholds_preserve_two_chambers_backpressure_across_restore() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.room.width = 11;
    sc.room_zones.clear();
    sc.extra_stations.retain(|s| s.id != StationId(3));
    sc.doors[0].interlock.as_mut().unwrap().supply = None;
    let mut other = sc.doors[0].clone();
    other.id = DoorId(2);
    other.pos.x = 7;
    let d = other.interlock.as_mut().unwrap();
    d.side_a.x = 6;
    d.side_b.x = 8;
    d.bay_a = None;
    d.bay_b = None;
    sc.doors.push(other);
    for y in 0..6 {
        if y != 3 {
            sc.obstacles.push(GridPos { x: 7, y });
        }
    }
    sc.extra_workers
        .iter_mut()
        .find(|w| w.id == WorkerId(6))
        .unwrap()
        .pos = GridPos { x: 8, y: 3 };
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let walk = |w: &mut World, id, x, y| {
        assert!(matches!(
            w.apply_command(Command::SubmitAction {
                action: PhysicalAction::MoveWorker {
                    worker_id: WorkerId(id),
                    destination: GridPos { x, y }
                }
            }),
            CommandOutcome::Accepted { .. }
        ))
    };
    walk(&mut w, 5, 9, 3);
    w.step_tick();
    walk(&mut w, 1, 9, 3);
    w.advance_to(SimTick(12)).unwrap();
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    assert_eq!(w.airlocks()[1].gates.unwrap().phase, GatePhase::ExitBlocked);
    walk(&mut w, 6, 8, 4);
    for _ in 0..22 {
        assert!(w.airlocks().iter().all(|l| l.occupants.len() <= 1));
        w.step_tick();
    }
    for id in [1, 5] {
        assert_eq!(
            w.observe_worker(WorkerId(id)).unwrap().worker.pos,
            GridPos { x: 9, y: 3 }
        );
    }
}
