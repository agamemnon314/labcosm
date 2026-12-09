use crate::physical_route::*;
use PhysicalAction::*;
use sim_core::*;
pub fn issue(w: &mut World, a: PhysicalAction) {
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
pub const ALT: StorageSlotId = StorageSlotId(2);
pub fn staged(handoff: bool) -> ScenarioDef {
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
pub fn approaching_workers() -> World {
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
    w
}
