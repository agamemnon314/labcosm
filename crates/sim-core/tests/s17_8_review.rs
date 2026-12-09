use PhysicalAction::*;
use sim_core::*;
#[path = "support/physical_route.rs"]
pub mod physical_route;
use physical_route::*;
#[path = "support/settlement_fixture.rs"]
pub mod settlement_fixture;
use settlement_fixture::*;

#[test]
fn cancellation_while_running_survives_manual_take_and_placement() {
    let mut w = approaching_workers();
    let v = WorkerId(2);
    w.advance_to(SimTick(6)).unwrap();
    w.apply_command(Command::CancelTask { task_id: T });
    w.advance_to(SimTick(9)).unwrap();
    issue(
        &mut w,
        UnloadChamber {
            worker_id: v,
            sample_id: S,
            station_id: E,
        },
    );
    w.step_tick();
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    issue(
        &mut w,
        PlaceSample {
            worker_id: v,
            sample_id: S,
            slot_id: ALT,
        },
    );
    w.advance_to(SimTick(18)).unwrap();
    assert!(matches!(status(&w), TaskStatus::Cancelled { .. }));
    assert_eq!(w.view().samples[0].completed_stations, vec![E]);
    assert_eq!(w.view().storage_slots[1].occupant, Some(S));
    assert!(w.view().completions.iter().all(|c| c.task_id != Some(T)));
}
#[test]
fn the_next_round_cannot_retroactively_fail_quality_at_delivery() {
    for lag in [11, 15] {
        let mut sc = gated_scene(PrecedenceKind::EndToEnd, lag, None);
        sc.samples[0].max_ambient_exposure_ticks = Some(9);
        let mut w = World::new(sc).unwrap();
        w.advance_to(SimTick(12)).unwrap();
        assert!(!w.view().samples[0].thermally_compromised);
        issue(&mut w, direct_action(0).unwrap());
        w.advance_to(SimTick(16)).unwrap();
        assert!(w.view().samples[0].thermally_compromised);
        assert!(matches!(status(&w), TaskStatus::Completed { .. }));
    }
}
#[test]
fn physical_output_from_an_expired_or_unordered_run_requires_a_workflow_handoff() {
    for unordered in [false, true] {
        let mut sc = staged(true);
        let g = sc.task_graph.as_mut().unwrap();
        g.edges.clear();
        if unordered {
            g.nodes.remove(0);
        } else {
            g.edges.push(PrecedenceEdge {
                from: TaskId(2),
                to: T,
                kind: PrecedenceKind::StartToEnd,
                min_lag: 0,
                max_lag: Some(7),
                window_policy: WindowPolicy::HardExpire,
            });
        }
        let mut w = World::new(sc).unwrap();
        if unordered {
            for t in 0..8 {
                if let Some(a) = direct_action(t) {
                    issue(&mut w, a);
                }
                w.step_tick();
            }
        }
        w.advance_to(SimTick(25)).unwrap();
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
        if !unordered {
            assert!(matches!(status(&w), TaskStatus::Expired { .. }));
        }
    }
}

#[test]
fn a_delivered_first_order_cannot_block_the_valid_second_handoff() {
    let mut sc = staged(true);
    let mut g = sc.task_graph.clone().unwrap();
    let first = sc.task_graph.as_mut().unwrap();
    first.nodes.pop();
    first.edges.pop();
    first.edges[0].min_lag = 50;
    let TaskNodeDef::Atomic { spec, .. } = &g.nodes[0] else {
        unreachable!()
    };
    let producer = node(4, (**spec).clone());
    let consumer = g.nodes.pop().unwrap();
    let graph = TaskGraphDef {
        nodes: vec![producer, consumer],
        edges: vec![PrecedenceEdge {
            from: TaskId(4),
            to: TaskId(3),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        }],
    };
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(12)).unwrap();
    w.apply_command(Command::EnqueueTaskGraph { graph });
    w.advance_to(SimTick(45)).unwrap();
    assert!(matches!(status(&w), TaskStatus::HoldingForEndGate { .. }));
    assert_eq!(
        w.view().samples[0].completed_stations,
        vec![E, E, StationId(2)]
    );
    assert!(
        w.view()
            .completions
            .iter()
            .any(|c| c.task_id == Some(TaskId(3)))
    );
}
#[test]
fn a_receipt_from_one_station_never_admits_an_unordered_output_at_another() {
    let mut sc = staged(true);
    let g = sc.task_graph.as_mut().unwrap();
    let TaskNodeDef::Atomic { spec, .. } = &mut g.nodes[2] else {
        unreachable!()
    };
    spec.time.release_tick = SimTick(100);
    let mut stray = (**spec).clone();
    stray.time.release_tick = SimTick(0);
    stray.facility.target = FacilityTarget::Station { station_id: E };
    stray.material.sample_flow = SampleFlowSpec::Single {
        sample_id: S,
        source_station: Some(StationId(2)),
        followup: None,
    };
    g.nodes.push(node(4, stray));
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(16)).unwrap();
    issue(&mut w, direct_action(8).unwrap());
    w.step_tick();
    issue(
        &mut w,
        MoveWorker {
            worker_id: W,
            destination: GridPos { x: 5, y: 3 },
        },
    );
    w.advance_to(SimTick(19)).unwrap();
    issue(
        &mut w,
        LoadChamber {
            worker_id: W,
            sample_id: S,
            station_id: StationId(2),
        },
    );
    w.advance_to(SimTick(21)).unwrap();
    let process_id = w.process(StationId(2)).unwrap().id;
    issue(
        &mut w,
        StartProcess {
            station_id: StationId(2),
            process_id,
        },
    );
    w.advance_to(SimTick(45)).unwrap();
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(2)
        }
    );
    assert_eq!(
        w.view().samples[0].completed_stations,
        vec![E, StationId(2)]
    );
}
