use sim_core::{
    Command, MaterialId, OrderPriority, RecipeId, Scenario, SimTime, StationAvailability,
    StationId, WorkerId, World,
    ids::{AssignmentId, IdCounters},
    lab::{WorkerState, try_reserve_all},
    resources::{MaterialLedger, ReservationIndex, ReservationOwner, ResourceRequest, Sample},
};
use std::collections::BTreeMap;

fn load_scenario(name: &str) -> Scenario {
    let path = format!("{}/../../scenarios/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {path}: {e}"))
}

#[test]
fn t01_single_order_hand_calculated_timestamps() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).expect("valid single_order");

    // t=0: picked up materials + sample at storage-1 (2,1), walking 4 tiles to prep-1 (2,3) -> arrives t=4000
    let v0 = world.view();
    assert_eq!(v0.now_ms.as_u64(), 0);
    assert_eq!(v0.workers[0].carried_sample.unwrap().0, 1);
    assert_eq!(v0.materials[0].issued_unconsumed, 1);
    assert_eq!(v0.materials[0].shelf_available_total, 1);

    // t=4000: manual prep starts (5000ms -> ends t=9000)
    world.advance_to(SimTime(4000)).unwrap();
    let v4 = world.view();
    assert_eq!(v4.stations[1].slot_kind, "manual_loading");
    assert_eq!(v4.materials[0].consumed, 1);
    assert_eq!(v4.materials[0].issued_unconsumed, 0);

    // t=9000: manual prep ends, worker is released immediately, unattended auto_run starts (10000ms -> ends t=19000)
    world.advance_to(SimTime(9000)).unwrap();
    let v9 = world.view();
    assert!(
        v9.workers[0].assignment_id.is_none(),
        "worker must be released during auto run"
    );
    assert_eq!(v9.stations[1].slot_kind, "auto_running");
    assert_eq!(v9.stations[1].operation_remaining_ms, Some(10000));

    // t=19000: auto_run finishes -> worker at (2,3) picks up sample synchronously -> prep-1 becomes Dirty!
    world.advance_to(SimTime(19000)).unwrap();
    let v19 = world.view();
    let prep = v19
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap();
    assert_eq!(prep.cleanliness_kind, "dirty");
    assert_eq!(prep.slot_kind, "empty");
    assert_eq!(v19.workers[0].carried_sample.unwrap().0, 1);

    // t=26000: walked 5 tiles to archive-1 (t=24000) + manual 2000ms -> order completed at exact 26000ms!
    world.advance_to(SimTime(26000)).unwrap();
    let v26 = world.view();
    assert!(v26.orders[0].completed);
    assert_eq!(v26.orders[0].completed_at_ms, Some(SimTime(26000)));
    assert!(
        !v26.summary.lab_settled_and_clean,
        "prep-1 still needs cleaning"
    );

    // t=32000: walked 6 tiles to tool-dock-1, checked out tool-clean-1
    world.advance_to(SimTime(32000)).unwrap();
    assert_eq!(world.view().tools[0].state_kind, "checked_out");

    // t=37000: walked 1 tile to prep-1 (33000) + clean 4000ms -> waiting tool return
    world.advance_to(SimTime(37000)).unwrap();
    let prep37 = world
        .view()
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap()
        .clone();
    assert_eq!(prep37.cleanliness_kind, "waiting_tool_return");

    // t=38000: returned tool-clean-1 to tool-dock-1 -> prep-1 Clean and lab settled!
    world.advance_to(SimTime(38000)).unwrap();
    let v38 = world.view();
    let prep38 = v38
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap();
    assert_eq!(prep38.cleanliness_kind, "clean");
    assert_eq!(v38.tools[0].state_kind, "docked");
    assert!(v38.summary.lab_settled_and_clean);
    assert!(world.advance_next_event().unwrap().is_none());

    // Exact worker & station metrics conservation at t=38000
    let wm = &v38.workers[0].metrics;
    assert_eq!(wm.walking_ms, 17000);
    assert_eq!(wm.manual_work_ms, 7000);
    assert_eq!(wm.cleaning_ms, 4000);
    assert_eq!(wm.idle_ms, 10000);
    assert_eq!(wm.waiting_fault_ms, 0);

    let pm = &prep38.metrics;
    assert_eq!(pm.reserved_ms, 4000);
    assert_eq!(pm.manual_work_ms, 5000);
    assert_eq!(pm.auto_run_ms, 10000);
    assert_eq!(pm.output_blocked_ms, 0);
    assert_eq!(pm.dirty_wait_ms, 14000);
    assert_eq!(pm.cleaning_ms, 5000);
    assert_eq!(pm.faulted_ms, 0);
}

#[test]
fn t04_atomic_multi_resource_reservation_rollback() {
    let scenario = load_scenario("single_order");
    let world = World::new(scenario.clone()).expect("valid");
    let snap = world.snapshot().unwrap();

    // Build a clean isolated reservation check where material is sufficient (2)
    // but target station is already reserved -> try_reserve_all must reserve NOTHING.
    let mut counters = IdCounters::default();
    let mut reservations = ReservationIndex::default();
    let mut materials = BTreeMap::new();
    let mat_id = MaterialId::new("prep_kit").unwrap();
    materials.insert(
        mat_id.clone(),
        MaterialLedger::new(mat_id.clone(), "kit".into(), "ea".into(), 2),
    );
    let mut workers = BTreeMap::new();
    let wid = WorkerId::new("w-1").unwrap();
    workers.insert(
        wid.clone(),
        WorkerState {
            id: wid.clone(),
            name_zh: "w1".into(),
            pos: scenario.workers[0].start_pos,
            walk_ms_per_tile: 1000,
            active: true,
            preferences: BTreeMap::new(),
            assignment_id: None,
            motion: None,
            carried_sample: None,
            carried_tool: None,
            metrics_base: Default::default(),
            metrics_last_updated_ms: SimTime::ZERO,
        },
    );
    let samples: BTreeMap<_, Sample> = snap.state.samples.clone();
    let mut stations = snap.state.stations.clone();
    // Mark prep-1 Standby so StationCapacity fails while MaterialShelf and Worker would succeed.
    let prep_id = StationId::new("prep-1").unwrap();
    stations.get_mut(&prep_id).unwrap().availability = StationAvailability::Standby;

    let res = try_reserve_all(
        ReservationOwner::Assignment {
            id: AssignmentId(99),
        },
        &[
            ResourceRequest::Worker(wid.clone()),
            ResourceRequest::MaterialShelf {
                material_id: mat_id.clone(),
                qty: 1,
            },
            ResourceRequest::StationCapacity(prep_id),
        ],
        SimTime::ZERO,
        &mut counters,
        &mut reservations,
        &workers,
        &samples,
        &stations,
        &mut materials,
        &snap.state.tools,
    );
    assert!(res.is_err());
    assert!(reservations.records.is_empty());
    assert!(reservations.worker_tokens.is_empty());
    assert_eq!(materials[&mat_id].reservable(), 2);
}

#[test]
fn t10_worker_deactivation_does_not_stop_unattended_auto_run() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).expect("valid");
    // Advance to t=9000 when manual finishes and auto_run has started.
    world.advance_to(SimTime(9000)).unwrap();
    assert_eq!(world.view().stations[1].slot_kind, "auto_running");

    // Pause the only worker while unattended run is active.
    let out = world
        .apply_command_now(Command::SetWorkerActive {
            worker_id: WorkerId::new("w-1").unwrap(),
            active: false,
        })
        .unwrap();
    assert!(out.accepted);

    // Unattended operation MUST finish at t=19000 even with all workers paused.
    world.advance_to(SimTime(19000)).unwrap();
    let v19 = world.view();
    let prep = v19
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap();
    assert_eq!(prep.slot_kind, "output_ready");
    assert_eq!(prep.sample_id.unwrap().0, 1);
}

#[test]
fn t05_and_t03_single_slot_capacity_and_sample_uniqueness() {
    let mut scenario = load_scenario("single_order");
    // Give 2 orders and 2 prep_kit so two orders compete for 1 prep station.
    scenario
        .initial_orders
        .push(sim_core::scenario::InitialOrderDef {
            order_code: "ORD-SINGLE-2".into(),
            recipe_id: RecipeId::new("rcp-single").unwrap(),
            priority: OrderPriority::Normal,
        });
    let mut world = World::new(scenario).unwrap();
    for t in (0..=45_000).step_by(1000) {
        world.advance_to(SimTime(t)).unwrap();
        let v = world.view();
        let on_prep: Vec<_> = v
            .samples
            .iter()
            .filter(|s| s.location_kind == "on_station" && s.holder_id == "prep-1")
            .collect();
        assert!(on_prep.len() <= 1, "prep-1 cannot hold >1 sample at t={t}");
    }
}
