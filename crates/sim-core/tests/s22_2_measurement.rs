use sim_core::*;
const DEF: &str = include_str!("../../../scenarios/demos/s22_quantities.json");
fn def() -> ScenarioDef {
    serde_json::from_str(DEF).unwrap()
}
fn run_to(w: &mut World, end: u64, outage: bool) {
    while w.now_tick().0 < end {
        if outage && w.now_tick().0 == 7 {
            w.apply_intervention(WorldIntervention::SetStationSupply {
                station_id: StationId(1),
                available: false,
            });
        }
        let mut p = w.worker_port(WorkerId(1)).unwrap();
        if let Some(a) = aliquot_demo_action(&p.observe()) {
            let r = p.submit(a);
            assert!(matches!(r, CommandOutcome::Accepted { .. }), "{r:?}");
        }
        w.step_tick();
    }
}
#[test]
fn measured_value_alone_selects_confirmation_and_replays() {
    for outage in [false, true] {
        let mut w = World::new_physical_only(def().split().0).unwrap();
        run_to(&mut w, 14, outage);
        let q = w.worker_port(WorkerId(1)).unwrap().observe().quantities;
        let values: Vec<_> = q.readings.iter().map(|r| (r.tick.0, r.value)).collect();
        assert_eq!(
            values,
            if outage {
                vec![(12, 97), (14, 100)]
            } else {
                vec![(12, 100)]
            }
        );
        assert_eq!(
            q.containers.iter().map(|c| c.units).sum::<u32>() + q.withdrawals.len() as u32,
            10
        );
        let replay = World::replay_physical(def().split().0, w.command_log(), SimTick(14)).unwrap();
        assert_eq!(w.physical_projection(), replay.physical_projection());
    }
}
#[test]
fn cancelled_measurement_keeps_the_sink_and_never_publishes() {
    let mut w = World::new_physical_only(def().split().0).unwrap();
    run_to(&mut w, 11, false);
    let mut w = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
    let mut p = w.worker_port(WorkerId(1)).unwrap();
    let o = p.observe();
    assert_eq!(o.quantities.withdrawals.len(), 1);
    assert!(o.quantities.readings.is_empty());
    let json = serde_json::to_string(&o).unwrap();
    assert!(!json.contains("signal") && !json.contains("warm"));
    let job_id = o.worker.active_job_id.unwrap();
    assert!(matches!(
        p.submit(WorkerAction::Control(WorkerControl::Stop { job_id })),
        CommandOutcome::Cancelled { .. }
    ));
    for _ in 0..4 {
        w.step_tick();
    }
    assert!(w.view().quantities.readings.is_empty());
    assert_eq!(w.view().quantities.containers[1].units, 3);
}

#[test]
fn instrument_outage_holds_drawn_sample_until_power_returns() {
    let mut d = def();
    d.extra_stations[0].equipment.supply_loss = SupplyLossPolicy::Pause;
    let mut w = World::new_physical_only(d.split().0).unwrap();
    run_to(&mut w, 11, false);
    let power = |available| WorldIntervention::SetStationSupply {
        station_id: StationId(2),
        available,
    };
    w.apply_intervention(power(false));
    run_to(&mut w, 14, false);
    let q = w.view().quantities;
    assert_eq!(q.withdrawals.len(), 1);
    assert!(q.readings.is_empty());
    let mut w = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
    w.apply_intervention(power(true));
    run_to(&mut w, 15, false);
    let q = w.view().quantities;
    assert_eq!(q.withdrawals.len(), 1);
    assert_eq!(q.readings[0].tick, SimTick(15));
}

#[test]
fn off_room_worker_cannot_read_the_instrument_or_carried_quantities() {
    let mut d = def();
    d.obstacles = (0..6).map(|y| GridPos { x: 6, y }).collect();
    let mut room = d.room_zones[0].clone();
    room.id = RoomId(2);
    room.seed_pos = GridPos { x: 7, y: 0 };
    d.room_zones.push(room);
    let mut observer = d.worker.clone();
    observer.id = WorkerId(2);
    observer.pos = GridPos { x: 7, y: 1 };
    d.extra_workers.push(observer);
    let mut w = World::new_physical_only(d.split().0).unwrap();
    run_to(&mut w, 14, true);
    assert_eq!(w.view().quantities.readings.len(), 2);
    let remote = w.worker_port(WorkerId(2)).unwrap().observe();
    assert!(remote.stations.is_empty());
    assert!(remote.quantities.is_empty());
}
