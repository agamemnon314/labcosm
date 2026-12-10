#[path = "facility/driver.rs"]
mod driver;
#[path = "facility/measure.rs"]
mod measure;
#[path = "../tests/common/nibrt_dynamic.rs"]
mod nibrt_dynamic;
use driver::{Lane, STATIONS};
use measure::Window;
use nibrt_dynamic::{NibrtDynamicConfig, build_nibrt_dynamic_scenario};
use sim_core::*;
use std::{collections::BTreeSet, time::Instant};

fn main() {
    let mut sc = build_nibrt_dynamic_scenario(NibrtDynamicConfig {
        num_workers: 40,
        num_samples: 210,
        with_workflow: false,
    });
    driver::stock_local_parts(&mut sc);
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let legacy = std::env::args().any(|s| s == "--legacy-unload");
    let mut v = w.view();
    let mut used = BTreeSet::new();
    let mut lanes: Vec<_> = STATIONS
        .iter()
        .enumerate()
        .map(|(i, &s)| Lane::new(i, StationId(s), &v, &mut used))
        .collect();
    let mut window = Window::default();
    let (mut kernels, mut total) = (Vec::new(), Vec::new());
    let mut served = BTreeSet::new();
    let mut max_gap = [0; 7];
    let mut last = [0; 7];
    let mut distinct = BTreeSet::new();
    let mut cursor = 0;
    let start = Instant::now();
    for t in 0..5000 {
        let tick = Instant::now();
        if matches!(t % 250, 120 | 135) {
            let out = w.apply_intervention(WorldIntervention::SetStationSupply {
                station_id: StationId(30),
                available: t % 250 == 135,
            });
            assert!(!matches!(out, CommandOutcome::Rejected { .. }), "{out:?}");
        }
        for lane in &mut lanes {
            lane.drive(&mut w, &v, t, legacy, &mut window, &mut served);
        }
        let run: Vec<_> = STATIONS
            .iter()
            .filter_map(|&s| {
                w.process(StationId(s))
                    .filter(|r| r.stage == ProcessStage::Running)
                    .map(|r| (StationId(s), r.id, r.ticks_remaining))
            })
            .collect();
        let k = Instant::now();
        w.step_tick();
        kernels.push(k.elapsed().as_nanos() as u64);
        let events = &w.physical_events()[cursor..];
        cursor += events.len();
        let running = run.iter().filter(|(s,p,remaining)|w.process(*s).is_some_and(|r|r.id==*p && r.ticks_remaining<*remaining)
            || events.iter().any(|e|matches!(e.kind,PhysicalEventKind::ProcessPhysicallyCompleted{process,..} if process==*p))).count();
        window.machine_ticks += running;
        window.peak = window.peak.max(running);
        for event in events {
            if matches!(
                event.kind,
                PhysicalEventKind::ProcessPhysicallyCompleted { .. }
            ) {
                window.finished += 1;
            }

            for (i, lane) in lanes.iter_mut().enumerate() {
                if let Some(s) = lane.observe(event) {
                    let sm = v.samples.iter().find(|smp| smp.id == s).unwrap();
                    assert!(
                        matches!(event.kind,PhysicalEventKind::SamplePlaced{slot,..} if slot==sm.home_slot)
                    );
                    window.turns[i] += 1;
                    max_gap[i] = max_gap[i].max(event.tick.0 - last[i]);
                    last[i] = event.tick.0;
                    distinct.insert(s);
                }
            }
        }
        let next = w.view();
        window.record_workers(&v, &next);
        v = next;
        if (t + 1) % 500 == 0 {
            check_balances(&w, &v, &lanes);
            window.finish(t + 1, t >= 500);
            window = Window::default();
        }
        total.push(tick.elapsed().as_nanos() as u64);
    }
    for i in 0..7 {
        max_gap[i] = max_gap[i].max(5000 - last[i]);
    }
    println!(
        "workers=40 installed_stations=30 active_stations=7 samples=210 ticks=5000 wall_ms={:.1} physical_events={} participating_workers={} circulating_samples={} maximum_interdelivery_ticks={max_gap:?}",
        start.elapsed().as_secs_f64() * 1000.,
        cursor,
        served.len(),
        distinct.len()
    );
    measure::latency("kernel", &mut kernels);
    measure::latency("driver_view_kernel", &mut total);
}

fn check_balances(w: &World, v: &WorldView, lanes: &[Lane]) {
    w.validate_invariants().unwrap();
    assert_eq!(v.samples.len(), 210);
    for part in &v.reagent_catalog {
        assert_eq!(
            part.in_stock + part.carried_unconsumed + part.total_consumed,
            part.total_received + part.total_produced
        );
    }
    for (i, lane) in lanes.iter().enumerate() {
        let st = v.stations.iter().find(|s| s.id == lane.station).unwrap();
        let part = v
            .reagent_catalog
            .iter()
            .find(|r| r.id == ReagentId(100 + i as u32))
            .unwrap();
        assert_eq!(
            u64::from(part.total_consumed),
            st.service.generation + u64::from(st.service.spare_committed)
        );
    }
}
