use PhysicalAction::*;
use sim_core::*;
#[path = "support/physical_route.rs"]
mod physical_route;
use physical_route::*;

#[test]
fn only_the_order_waits_and_all_three_projections_match() {
    let sc = ScenarioDef::s17_physical();
    let mut direct = World::new_physical_only(sc.clone().split().0).unwrap();
    let mut plain = World::new(sc).unwrap();
    plain.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    let mut gated = gated(PrecedenceKind::EndToEnd, 15, None);
    for tick in 0..=16 {
        if let Some(action) = direct_action(tick) {
            direct.apply_command(Command::SubmitAction { action });
        }
        assert_eq!(
            direct.physical_projection(),
            plain.physical_projection(),
            "plain t={tick}"
        );
        assert_eq!(
            direct.physical_projection(),
            gated.physical_projection(),
            "EE t={tick}"
        );
        for w in [&mut direct, &mut plain, &mut gated] {
            w.step_tick();
        }
    }
}

#[test]
fn output_ejects_at_eight_and_is_taken_before_the_order_can_close() {
    let mut sc = gated_scene(PrecedenceKind::EndToEnd, 9, None);
    sc.station
        .physical_mode
        .as_mut()
        .unwrap()
        .completion_disposition = CompletionDisposition::EjectToOutput;
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(8)).unwrap();
    assert!(w.process(E).is_none());
    assert_eq!(w.material_claim(S), Some(MaterialClaim::OutputBuffer(E)));
    w.step_tick();
    assert_eq!(w.view().worker.carried_sample, Some(S));
    w.advance_to(SimTick(12)).unwrap();
    assert!(matches!(
        status(&w),
        TaskStatus::Completed {
            completed_tick: SimTick(12),
            ..
        }
    ));
}

fn issue(w: &mut World, a: PhysicalAction) {
    let result = w.apply_command(Command::SubmitAction { action: a });
    assert!(
        matches!(
            result,
            CommandOutcome::Accepted { .. } | CommandOutcome::ProcessStarted { .. }
        ),
        "t={} {a:?}: {result:?}",
        w.now_tick()
    );
}
const ALT: StorageSlotId = StorageSlotId(2);
fn staged(handoff: bool) -> ScenarioDef {
    let mut sc = gated_scene(PrecedenceKind::EndToEnd, 15, None);
    sc.station
        .physical_mode
        .as_mut()
        .unwrap()
        .completion_disposition = CompletionDisposition::EjectToOutput;
    sc.storage_slots.push(StorageSlotDef {
        id: ALT,
        name: "备用位".into(),
        pos: GridPos { x: 3, y: 4 },
        interaction_pos: sc.station.interaction_pos,
        ..sc.storage_slots[0].clone()
    });
    sc.samples[0].max_ambient_exposure_ticks = None;
    if handoff {
        sc.extra_stations.push(StationDef {
            id: StationId(2),
            footprint_pos: GridPos { x: 5, y: 2 },
            interaction_pos: GridPos { x: 5, y: 3 },
            ..sc.station.clone()
        });
        let g = sc.task_graph.as_mut().unwrap();
        let TaskNodeDef::Atomic { spec, .. } = &g.nodes[0] else {
            unreachable!()
        };
        let mut next = (**spec).clone();
        next.facility.target = FacilityTarget::Station {
            station_id: StationId(2),
        };
        next.material.sample_flow = SampleFlowSpec::Single {
            sample_id: S,
            source_station: Some(E),
            followup: None,
        };
        g.nodes.push(node(3, next));
        g.edges.push(PrecedenceEdge {
            from: T,
            to: TaskId(3),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        });
    }
    sc
}
#[test]
fn direct_handoff_to_another_slot_is_consumed_from_its_actual_location() {
    let sc = staged(true);
    let mut w = World::new(sc.clone()).unwrap();
    w.advance_to(SimTick(8)).unwrap();
    assert!(matches!(status(&w), TaskStatus::HoldingForEndGate { .. }));
    issue(&mut w, direct_action(8).unwrap());
    w.step_tick();
    issue(
        &mut w,
        PlaceSample {
            worker_id: W,
            sample_id: S,
            slot_id: ALT,
        },
    );
    w.step_tick();
    assert_eq!(w.view().storage_slots[1].occupant, Some(S));
    let mut copy = World::load_snapshot(w.save_snapshot()).unwrap();
    for _ in 10..34 {
        w.step_tick();
        copy.step_tick();
        assert_eq!(w.save_snapshot(), copy.save_snapshot());
    }
    assert_eq!(
        w.view().samples[0].completed_stations,
        vec![E, StationId(2)]
    );
    assert_eq!(w.view().completed_count, 3);
    assert_eq!(
        w.save_snapshot(),
        World::replay(sc, w.command_log(), SimTick(34))
            .unwrap()
            .save_snapshot()
    );
}
#[test]
fn a_new_process_at_the_same_station_cannot_be_released_by_the_old_order() {
    for cancel in [true, false] {
        let mut w = World::new(staged(true)).unwrap();
        w.advance_to(SimTick(8)).unwrap();
        issue(&mut w, direct_action(8).unwrap());
        w.step_tick();
        issue(
            &mut w,
            LoadChamber {
                worker_id: W,
                sample_id: S,
                station_id: E,
            },
        );
        w.advance_to(SimTick(11)).unwrap();
        let process = w.process(E).unwrap().id;
        if cancel {
            w.apply_command(Command::CancelTask { task_id: T });
        }
        w.advance_to(SimTick(16)).unwrap();
        assert_eq!(w.process(E).unwrap().id, process);
        assert_eq!(w.process(E).unwrap().stage, ProcessStage::Loaded);
        issue(
            &mut w,
            StartProcess {
                station_id: E,
                process_id: process,
            },
        );
        w.advance_to(SimTick(24)).unwrap();
        assert_eq!(w.view().samples[0].completed_stations, vec![E, E]);
        assert_eq!(
            w.view().samples[0].location,
            SampleLocation::StationOutput { station_id: E }
        );
        assert!(
            w.view()
                .completions
                .iter()
                .all(|c| c.task_id != Some(TaskId(3)))
        );
    }
}
#[test]
fn v5_refuses_a_v4_header_and_forged_delivery_source() {
    assert!(matches!(
        World::load_snapshot_json(r#"{"schema_version":"pd-world-snapshot-v4"}"#),
        Err(SnapshotError::UnsupportedSchema { .. })
    ));
    let mut w = gated(PrecedenceKind::EndToEnd, 15, None);
    w.advance_to(SimTick(12)).unwrap();
    let mut s = serde_json::to_value(w.save_snapshot()).unwrap();
    let p = s
        .pointer_mut("/world/workflow/pending/1/source")
        .expect("serialized settlement");
    *p = serde_json::json!(999);
    assert!(World::load_snapshot_json(&s.to_string()).is_err());
}

#[test]
fn a_manual_take_supersedes_an_unreserved_walk_and_the_same_order_tracks_the_placement() {
    let v = WorkerId(2);
    let mut sc = staged(false);
    sc.extra_workers.push(WorkerDef {
        id: v,
        name: "手动取件".into(),
        pos: GridPos { x: 7, y: 3 },
        ..Default::default()
    });
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(5)).unwrap();
    issue(
        &mut w,
        MoveWorker {
            worker_id: W,
            destination: GridPos { x: 0, y: 3 },
        },
    );
    issue(
        &mut w,
        MoveWorker {
            worker_id: v,
            destination: GridPos { x: 3, y: 3 },
        },
    );
    w.advance_to(SimTick(9)).unwrap();
    assert!(matches!(status(&w), TaskStatus::InProgress { .. }));
    issue(
        &mut w,
        UnloadChamber {
            worker_id: v,
            sample_id: S,
            station_id: E,
        },
    );
    w.step_tick();
    assert_eq!(w.view().workers[1].carried_sample, Some(S));
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    issue(
        &mut w,
        PlaceSample {
            worker_id: v,
            sample_id: S,
            slot_id: ALT,
        },
    );
    w.step_tick();
    assert!(matches!(
        status(&w),
        TaskStatus::HoldingForEndGate {
            worker_id: None,
            ..
        }
    ));
    w.advance_to(SimTick(16)).unwrap();
    assert!(matches!(status(&w), TaskStatus::Completed { .. }));
    assert_eq!(
        w.view()
            .completions
            .iter()
            .find(|c| c.task_id == Some(T))
            .unwrap()
            .worker_id,
        v
    );
    assert_eq!(w.view().samples[0].completed_stations, vec![E]);
}

#[test]
fn empty_equipment_and_released_operators_accrue_no_cost_during_settlement() {
    let mut sc = staged(false);
    let TaskNodeDef::Atomic { spec, .. } = &mut sc.task_graph.as_mut().unwrap().nodes[0] else {
        unreachable!()
    };
    spec.cost.facility_rate_milli_per_tick = 3;
    spec.cost.labor_rate_milli_per_tick = 5;
    let mut w = World::new(sc).unwrap();
    let costs = |w: &World| {
        let TaskNodeView::Atomic { accrued_cost, .. } = &w.view().task_graph.nodes[0] else {
            unreachable!()
        };
        (
            accrued_cost.facility_cost_milli,
            accrued_cost.labor_cost_milli,
        )
    };
    w.advance_to(SimTick(12)).unwrap();
    let paid = costs(&w);
    assert!(paid.0 > 0 && paid.1 > 0);
    for _ in 12..16 {
        w.step_tick();
        assert_eq!(costs(&w), paid);
    }
}
#[test]
fn hard_expiry_after_a_second_process_load_cannot_touch_the_new_chamber() {
    let mut sc = staged(true);
    let g = sc.task_graph.as_mut().unwrap();
    let TaskNodeDef::Atomic { spec, .. } = &g.nodes[1] else {
        unreachable!()
    };
    g.nodes.push(node(4, (**spec).clone()));
    g.edges.insert(
        0,
        PrecedenceEdge {
            from: TaskId(4),
            to: T,
            kind: PrecedenceKind::StartToEnd,
            min_lag: 0,
            max_lag: Some(12),
            window_policy: WindowPolicy::HardExpire,
        },
    );
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(8)).unwrap();
    issue(&mut w, direct_action(8).unwrap());
    w.step_tick();
    issue(
        &mut w,
        LoadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
    );
    w.advance_to(SimTick(11)).unwrap();
    let run = w.process(E).unwrap().clone();
    w.advance_to(SimTick(18)).unwrap();
    assert!(matches!(status(&w), TaskStatus::Expired { .. }));
    assert_eq!(w.process(E).unwrap(), &run);
    assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(run.id)));
}

#[test]
fn another_order_on_the_same_sample_cannot_supply_an_explicit_predecessor() {
    let mut sc = staged(true);
    let g = sc.task_graph.as_mut().unwrap();
    let TaskNodeDef::Atomic { spec, .. } = &mut g.nodes[2] else {
        unreachable!()
    };
    spec.time.release_tick = SimTick(36);
    let TaskNodeDef::Atomic { spec, .. } = &g.nodes[0] else {
        unreachable!()
    };
    let mut second = (**spec).clone();
    second.time.release_tick = SimTick(17);
    g.nodes.push(node(4, second));
    let TaskNodeDef::Atomic { spec, .. } = &g.nodes[2] else {
        unreachable!()
    };
    let mut late = (**spec).clone();
    late.time.release_tick = SimTick(80);
    g.nodes.push(node(5, late));
    g.edges.push(PrecedenceEdge {
        from: TaskId(4),
        to: TaskId(5),
        kind: PrecedenceKind::EndToStart,
        min_lag: 0,
        max_lag: None,
        window_policy: WindowPolicy::HardExpire,
    });
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(8)).unwrap();
    issue(&mut w, direct_action(8).unwrap());
    w.step_tick();
    issue(
        &mut w,
        PlaceSample {
            worker_id: W,
            sample_id: S,
            slot_id: ALT,
        },
    );
    w.advance_to(SimTick(60)).unwrap();
    assert_eq!(w.view().samples[0].completed_stations, vec![E, E]);
    assert!(
        w.view()
            .completions
            .iter()
            .all(|c| c.task_id != Some(TaskId(3)))
    );
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StationOutput { station_id: E }
    );
    w.advance_to(SimTick(100)).unwrap();
    assert!(
        w.view()
            .completions
            .iter()
            .any(|c| c.task_id == Some(TaskId(5)))
    );
    assert!(
        w.view()
            .completions
            .iter()
            .all(|c| c.task_id != Some(TaskId(3)))
    );
}
