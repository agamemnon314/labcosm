use sim_core::{
    Command, CommandLogFile, CommandLogOrigin, CommandLogRecord, ENGINE_SEMANTICS_VERSION,
    MaterialId, OrderId, OrderPriority, RecipeId, Scenario, SimTime, StationAvailability,
    StationId, StationKind, ToolId, WaitingKind, WorkCategory, WorkerId, World,
    ids::{AssignmentId, IdCounters},
    lab::{WorkerState, try_reserve_all},
    resources::{MaterialLedger, ReservationIndex, ReservationOwner, ResourceRequest, Sample},
    scenario::InitialOrderDef,
    spatial::GridPos,
};
use std::collections::BTreeMap;

fn load_scenario(name: &str) -> Scenario {
    let path = format!("{}/../../scenarios/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {path}: {e}"))
}

fn load_command_log(name: &str) -> CommandLogFile {
    let path = format!(
        "{}/../../fixtures/commands/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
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
fn m2_invalid_scenarios_are_rejected() {
    // 1. Unsupported stage / station mismatch
    let mut bad_stage = load_scenario("single_order");
    bad_stage.recipes[0].stages[0].station_kind = StationKind::Chromatography;
    assert!(World::new(bad_stage).is_err());

    // 2. Disconnected room (remove the door)
    let mut disconnected = load_scenario("single_order");
    for tile in &mut disconnected.map.tiles {
        if *tile == sim_core::spatial::TileKind::Door {
            *tile = sim_core::spatial::TileKind::Wall;
        }
    }
    assert!(World::new(disconnected).is_err());

    // 3. Zero duration
    let mut zero_dur = load_scenario("single_order");
    zero_dur.recipes[0].stages[0].manual_ms = 0;
    assert!(World::new(zero_dur).is_err());

    // 4. Out-of-bounds station entry
    let mut bad_entry = load_scenario("single_order");
    bad_entry.stations[0].entry_pos = GridPos::new(99, 99);
    assert!(World::new(bad_entry).is_err());
}

#[test]
fn t02_pd_baseline_shortage_add_order_and_restock_recovery() {
    let scenario = load_scenario("pd_baseline");
    let mut world = World::new(scenario).unwrap();

    world.advance_to(SimTime(86_400_000)).unwrap();
    let v1 = world.view();
    assert_eq!(v1.summary.total_orders, 6);
    assert_eq!(v1.summary.completed_orders, 4);
    assert_eq!(v1.summary.in_progress_orders, 2);
    assert_eq!(v1.summary.blocked_orders, 2);
    assert!(!v1.summary.all_orders_completed);

    let mat = &v1.materials[0];
    assert_eq!(mat.total_received, 4);
    assert_eq!(mat.consumed, 4);
    assert_eq!(mat.shelf_available_total, 0);
    assert_eq!(mat.issued_unconsumed, 0);

    // Remaining 2 orders explicitly report MissingMaterial
    let incomplete: Vec<_> = v1.orders.iter().filter(|o| !o.completed).collect();
    assert_eq!(incomplete.len(), 2);
    for o in incomplete {
        assert!(
            o.waiting_reasons
                .iter()
                .any(|w| w.kind == WaitingKind::MissingMaterial && w.resource_id == "prep_kit")
        );
    }

    // AddOrder receives 1 new raw sample and creates 7th order WITHOUT adding consumables
    let add_out = world
        .apply_command_now(Command::AddOrder {
            order_code: Some("ORD-EXTRA-7".into()),
            recipe_id: RecipeId::new("rcp-pd-standard").unwrap(),
            priority: OrderPriority::Urgent,
        })
        .unwrap();
    assert!(add_out.accepted);
    let v_added = world.view();
    assert_eq!(v_added.summary.total_orders, 7);
    assert_eq!(v_added.samples.len(), 7);
    assert_eq!(v_added.materials[0].total_received, 4);

    // Restock 2 kits -> 6 completed, 1 still missing material
    let r1 = world
        .apply_command_now(Command::RestockMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 2,
        })
        .unwrap();
    assert!(r1.accepted);
    world.advance_to(SimTime(120_000_000)).unwrap();
    assert_eq!(world.view().summary.completed_orders, 6);

    // Restock final 1 kit -> all 7 complete and lab clean
    world
        .apply_command_now(Command::RestockMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 1,
        })
        .unwrap();
    world.advance_to(SimTime(160_000_000)).unwrap();
    let v_final = world.view();
    assert_eq!(v_final.summary.completed_orders, 7);
    assert!(v_final.summary.all_orders_completed);
    assert!(v_final.summary.lab_settled_and_clean);
    assert_eq!(v_final.materials[0].total_received, 7);
    assert_eq!(v_final.materials[0].consumed, 7);
}

#[test]
fn t04_atomic_multi_resource_reservation_rollback() {
    let scenario = load_scenario("single_order");
    let world = World::new(scenario.clone()).expect("valid");
    let snap = world.snapshot().unwrap();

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
            colony: None,
        },
    );
    let samples: BTreeMap<_, Sample> = snap.state.samples.clone();
    let mut stations = snap.state.stations.clone();
    let prep_id = StationId::new("prep-1").unwrap();
    stations.get_mut(&prep_id).unwrap().availability = StationAvailability::Standby;

    let res = try_reserve_all(
        ReservationOwner::Assignment {
            id: AssignmentId(99),
        },
        &[
            ResourceRequest::Worker(wid),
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
fn t05_and_t03_single_slot_capacity_and_multi_worker_contention() {
    let mut scenario = load_scenario("single_order");
    scenario.initial_orders.push(InitialOrderDef {
        order_code: "ORD-SINGLE-2".into(),
        recipe_id: RecipeId::new("rcp-single").unwrap(),
        priority: OrderPriority::Normal,
    });
    // Add 2 more workers and ONLY 1 prep_kit so 3 workers contend for 1 consumable + 1 station.
    scenario.materials[0].initial_stock = 1;
    for extra in ["w-2", "w-3"] {
        let mut w = scenario.workers[0].clone();
        w.id = WorkerId::new(extra).unwrap();
        scenario.workers.push(w);
    }

    let mut world = World::new(scenario).unwrap();
    let v0 = world.view();
    // Only 1 worker can carry a sample & material; the other 2 must remain idle.
    let carriers: Vec<_> = v0
        .workers
        .iter()
        .filter(|w| w.carried_sample.is_some() || !w.carried_materials.is_empty())
        .collect();
    assert_eq!(carriers.len(), 1);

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
    assert_eq!(world.view().summary.completed_orders, 1);
}

#[test]
fn t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order() {
    let scenario = load_scenario("blocked_analysis");
    let mut world = World::new(scenario).unwrap();

    world.advance_to(SimTime(7_200_000)).unwrap();
    let v_blk = world.view();
    assert_eq!(v_blk.summary.completed_orders, 0);
    assert!(v_blk.summary.blocked_orders > 0);
    assert!(
        v_blk.workers.iter().all(|w| w.assignment_id.is_none()),
        "all workers must become idle once upstream slots saturate"
    );
    let output_blocked_stations: Vec<_> = v_blk
        .stations
        .iter()
        .filter(|s| s.slot_kind == "output_ready")
        .collect();
    assert!(
        output_blocked_stations.len() >= 4,
        "prep-1/2 and chrom-1/2 outputs should block upstream"
    );
    assert!(
        world.advance_next_event().unwrap().is_none(),
        "no future events until external intervention"
    );

    // Re-enable ana-1 and verify chrom station becomes Dirty ONLY after physical pickup,
    // and cannot take a new sample until tool-clean-1 is returned!
    world
        .apply_command_now(Command::SetStationActive {
            station_id: StationId::new("ana-1").unwrap(),
            active: true,
        })
        .unwrap();

    let mut saw_dirty_chrom = false;
    let mut saw_cleaning_chrom = false;
    let mut saw_waiting_tool_return = false;
    for _ in 0..5000 {
        let Some(rep) = world.advance_next_event().unwrap() else {
            break;
        };
        let v = world.view();
        for st in v
            .stations
            .iter()
            .filter(|s| s.kind == StationKind::Chromatography)
        {
            if st.cleanliness_kind == "dirty" {
                saw_dirty_chrom = true;
                assert!(
                    st.sample_id.is_none(),
                    "dirty station must be empty at t={}",
                    rep.to_ms
                );
            }
            if st.cleanliness_kind == "cleaning_in_progress" {
                saw_cleaning_chrom = true;
            }
            if st.cleanliness_kind == "waiting_tool_return" {
                saw_waiting_tool_return = true;
                // While tool hasn't been returned yet, station still cannot accept new sample!
                assert!(st.sample_id.is_none());
            }
        }
    }

    assert!(saw_dirty_chrom);
    assert!(saw_cleaning_chrom);
    assert!(saw_waiting_tool_return);
    let v_done = world.view();
    assert_eq!(v_done.summary.completed_orders, 6);
    assert!(v_done.summary.lab_settled_and_clean);
}

#[test]
fn t08_cleaning_tool_exclusivity_under_contention() {
    let scenario = load_scenario("cleaning_contention");
    let mut world = World::new(scenario).unwrap();

    for t in (0..=150_000).step_by(500) {
        world.advance_to(SimTime(t)).unwrap();
        let v = world.view();
        let cleaning_stations = v
            .stations
            .iter()
            .filter(|s| {
                s.cleanliness_kind == "cleaning_in_progress"
                    || s.cleanliness_kind == "waiting_tool_return"
            })
            .count();
        assert!(
            cleaning_stations <= 1,
            "only 1 shared tool exists, found {cleaning_stations} active cleanings at t={t}"
        );
        let carriers = v
            .workers
            .iter()
            .filter(|w| w.carried_tool.is_some())
            .count();
        assert!(carriers <= 1);
    }

    let v_end = world.view();
    assert_eq!(v_end.summary.completed_orders, 4);
    assert!(v_end.summary.lab_settled_and_clean);
}

#[test]
fn t09_worker_deactivation_finishes_committed_assignment_safely() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).unwrap();

    // At t=2000, w-1 is mid-walk to prep-1 carrying sample + prep_kit.
    world.advance_to(SimTime(2000)).unwrap();
    assert!(world.view().workers[0].carried_sample.is_some());

    let out = world
        .apply_command_now(Command::SetWorkerActive {
            worker_id: WorkerId::new("w-1").unwrap(),
            active: false,
        })
        .unwrap();
    assert!(out.accepted);

    // Must complete walk (4000) and manual load (9000), then stop taking new tasks.
    world.advance_to(SimTime(9000)).unwrap();
    assert!(world.view().workers[0].assignment_id.is_none());

    // Even after auto run finishes at t=19000, deactivated w-1 must NOT claim pickup.
    world.advance_to(SimTime(25000)).unwrap();
    let v25 = world.view();
    assert!(v25.workers[0].assignment_id.is_none());
    assert_eq!(v25.stations[1].slot_kind, "output_ready");

    // Re-enable worker -> finishes order and cleans lab.
    world
        .apply_command_now(Command::SetWorkerActive {
            worker_id: WorkerId::new("w-1").unwrap(),
            active: true,
        })
        .unwrap();
    world.advance_to(SimTime(60_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn t10_worker_deactivation_does_not_stop_unattended_auto_run() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).expect("valid");
    world.advance_to(SimTime(9000)).unwrap();
    assert_eq!(world.view().stations[1].slot_kind, "auto_running");

    let out = world
        .apply_command_now(Command::SetWorkerActive {
            worker_id: WorkerId::new("w-1").unwrap(),
            active: false,
        })
        .unwrap();
    assert!(out.accepted);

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
fn t11_fault_pause_remaining_work_and_stale_generation_invalidation() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).unwrap();

    // Auto run begins at t=9000 (10000ms -> original completion scheduled at t=19000).
    // Inject manual-repair fault at t=12000 -> remaining_ms = 7000ms.
    world.advance_to(SimTime(12000)).unwrap();
    let prep_id = StationId::new("prep-1").unwrap();
    let f_out = world
        .apply_command_now(Command::InjectFault {
            station_id: prep_id.clone(),
            auto_repair_after_ms: None,
            reason: Some("温控故障".into()),
        })
        .unwrap();
    assert!(f_out.accepted);

    // Advance past stale original completion timestamp (19000) to t=25000.
    world.advance_to(SimTime(25000)).unwrap();
    let v25 = world.view();
    let prep25 = v25
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap();
    assert!(prep25.faulted);
    assert_eq!(prep25.slot_kind, "auto_running");
    assert_eq!(prep25.operation_remaining_ms, Some(7000));
    assert_eq!(prep25.metrics.faulted_ms, 13000);

    // Manual repair at t=25000 -> resumes with remaining 7000ms -> finishes at exact t=32000!
    let r_out = world
        .apply_command_now(Command::RepairStation {
            station_id: prep_id.clone(),
        })
        .unwrap();
    assert!(r_out.accepted);

    world.advance_to(SimTime(31999)).unwrap();
    assert_eq!(
        world
            .view()
            .stations
            .iter()
            .find(|s| s.id.as_str() == "prep-1")
            .unwrap()
            .slot_kind,
        "auto_running"
    );

    world.advance_to(SimTime(32000)).unwrap();
    let prep32 = world
        .view()
        .stations
        .iter()
        .find(|s| s.id.as_str() == "prep-1")
        .unwrap()
        .clone();
    assert_eq!(prep32.cleanliness_kind, "dirty");
    assert_eq!(prep32.metrics.auto_run_ms, 10000);

    // Also verify early manual repair invalidates scheduled auto-repair event.
    world
        .apply_command_now(Command::InjectFault {
            station_id: prep_id.clone(),
            auto_repair_after_ms: Some(5000),
            reason: Some("测试自动修复序号".into()),
        })
        .unwrap();
    world.advance_to(SimTime(33000)).unwrap();
    world
        .apply_command_now(Command::RepairStation {
            station_id: prep_id,
        })
        .unwrap();
    world.advance_to(SimTime(60_000)).unwrap();
    assert!(world.view().summary.lab_settled_and_clean);
}

#[test]
fn t12_after_settle_same_timestamp_boundary() {
    let scenario = load_scenario("single_order");
    let mut world = World::new(scenario).unwrap();

    // At t=19000, phase 0 (auto_run completion) AND phase 1 (dispatch pickup & archive walk) have settled.
    world.advance_to(SimTime(19000)).unwrap();
    assert_eq!(world.view().workers[0].carried_sample.unwrap().0, 1);

    // Applying SetWorkerActive(false) at the same timestamp 19000 does NOT undo already-claimed delivery!
    let out = world
        .apply_command_now(Command::SetWorkerActive {
            worker_id: WorkerId::new("w-1").unwrap(),
            active: false,
        })
        .unwrap();
    assert!(out.accepted);

    world.advance_to(SimTime(26000)).unwrap();
    let v26 = world.view();
    assert!(v26.orders[0].completed);
    // And worker does NOT start cleaning prep-1 afterwards because active=false.
    assert!(v26.workers[0].assignment_id.is_none());
    assert_eq!(
        v26.stations
            .iter()
            .find(|s| s.id.as_str() == "prep-1")
            .unwrap()
            .cleanliness_kind,
        "dirty"
    );
}

#[test]
fn t13_chunked_advance_and_1000_views_invariant() {
    let scenario = load_scenario("pd_baseline");

    let mut direct = World::new(scenario.clone()).unwrap();
    direct.advance_to(SimTime(1_800_000)).unwrap();
    let direct_hash = direct.state_hash();
    let direct_view = direct.view();

    let mut chunked_17ms = World::new(scenario.clone()).unwrap();
    let mut t = 0u64;
    while t < 1_800_000 {
        t = (t + 17_123).min(1_800_000);
        chunked_17ms.advance_to(SimTime(t)).unwrap();
    }
    for _ in 0..1000 {
        let _ = chunked_17ms.view();
    }
    assert_eq!(chunked_17ms.state_hash(), direct_hash);
    assert_eq!(chunked_17ms.view(), direct_view);

    let mut stepped = World::new(scenario).unwrap();
    while let Some(rep) = stepped.advance_next_event().unwrap() {
        if rep.to_ms.as_u64() >= 1_800_000 {
            break;
        }
    }
    if stepped.now() < SimTime(1_800_000) {
        stepped.advance_to(SimTime(1_800_000)).unwrap();
    }
    assert_eq!(stepped.state_hash(), direct_hash);
}

#[test]
fn t14_mid_action_snapshot_and_restore_five_states() {
    let scenario = load_scenario("single_order");

    // Baseline uninterrupted final hash at t=38000
    let mut baseline = World::new(scenario.clone()).unwrap();
    baseline.advance_to(SimTime(38_000)).unwrap();
    let expected_final_hash = baseline.state_hash();

    // 1. Walking (t=2000)
    // 2. ManualLoading (t=6000)
    // 3. AutoRunning (t=12000)
    // 5. WaitingToolReturn (t=37500)
    for (label, t, expected_check) in [
        ("walking", 2_000u64, "walking"),
        ("manual", 6_000u64, "manual"),
        ("auto", 12_000u64, "auto"),
        ("tool_return", 37_500u64, "tool_return"),
    ] {
        let mut w = World::new(scenario.clone()).unwrap();
        w.advance_to(SimTime(t)).unwrap();
        let v = w.view();
        match expected_check {
            "walking" => assert!(v.workers[0].motion.is_some()),
            "manual" => assert_eq!(v.stations[1].slot_kind, "manual_loading"),
            "auto" => assert_eq!(v.stations[1].slot_kind, "auto_running"),
            "tool_return" => assert_eq!(
                v.stations
                    .iter()
                    .find(|s| s.id.as_str() == "prep-1")
                    .unwrap()
                    .cleanliness_kind,
                "waiting_tool_return"
            ),
            _ => unreachable!(),
        }
        let snap = w.snapshot().unwrap();
        let mut restored = World::restore(snap).unwrap();
        assert_eq!(restored.state_hash(), w.state_hash(), "mismatch on {label}");
        restored.advance_to(SimTime(38_000)).unwrap();
        assert_eq!(
            restored.state_hash(),
            expected_final_hash,
            "final hash mismatch after restoring {label}"
        );
    }

    // 4. Faulted pause state snapshot & restore
    let mut fault_base = World::new(scenario.clone()).unwrap();
    fault_base.advance_to(SimTime(12_000)).unwrap();
    fault_base
        .apply_command_now(Command::InjectFault {
            station_id: StationId::new("prep-1").unwrap(),
            auto_repair_after_ms: Some(10_000),
            reason: Some("断电".into()),
        })
        .unwrap();
    fault_base.advance_to(SimTime(15_000)).unwrap();
    let fault_snap = fault_base.snapshot().unwrap();

    fault_base.advance_to(SimTime(60_000)).unwrap();
    let mut restored_fault = World::restore(fault_snap).unwrap();
    restored_fault.advance_to(SimTime(60_000)).unwrap();
    assert_eq!(restored_fault.state_hash(), fault_base.state_hash());
    assert!(restored_fault.view().summary.lab_settled_and_clean);
}

#[test]
fn t15_command_log_replay_with_same_ts_and_rejections() {
    let scenario = load_scenario("pd_baseline");
    let log = load_command_log("fault_recovery");

    let (replayed_world, report) =
        World::replay_from_scenario(scenario.clone(), &log, SimTime(86_400_000)).unwrap();
    assert_eq!(report.commands_replayed, log.records.len());
    assert!(replayed_world.view().summary.all_orders_completed);

    // Check that tampered expected outcome fails replay
    let mut bad_log = log.clone();
    bad_log.records.last_mut().unwrap().accepted = true;
    assert!(World::replay_from_scenario(scenario, &bad_log, SimTime(86_400_000)).is_err());
}

#[test]
fn t17_corrupted_snapshots_fail_without_mutating_live_world() {
    let scenario = load_scenario("single_order");
    let mut live = World::new(scenario).unwrap();
    live.advance_to(SimTime(10_000)).unwrap();
    let valid_snap = live.snapshot().unwrap();

    // 1. Tampered state hash
    let mut bad_hash = valid_snap.clone();
    bad_hash.expected_state_hash.0 =
        "sha256:v1:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".into();
    assert!(World::restore(bad_hash).is_err());

    // 2. Wrong schema version
    let mut bad_ver = valid_snap.clone();
    bad_ver.schema_version = "pd-world-snapshot-v99".into();
    assert!(World::restore(bad_ver).is_err());

    // 3. Broken material conservation
    let mut bad_mat = valid_snap.clone();
    bad_mat
        .state
        .materials
        .get_mut(&MaterialId::new("prep_kit").unwrap())
        .unwrap()
        .scrapped = 999;
    assert!(World::restore(bad_mat).is_err());

    // 4. Event in the past
    let mut bad_ev = valid_snap.clone();
    bad_ev.state.event_queue[0].time_ms = SimTime(100);
    assert!(World::restore(bad_ev).is_err());

    // Live world still works normally!
    live.advance_to(SimTime(38_000)).unwrap();
    assert!(live.view().summary.lab_settled_and_clean);
}

#[test]
fn t18_seeded_generative_command_sequence_preserves_invariants() {
    let scenario = load_scenario("pd_baseline");
    let mut world = World::new(scenario).unwrap();
    let mut rng = 0x9E37_79B9_7F4A_7C15u64;
    let mut next_rand = || -> u64 {
        rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };

    let stations = ["prep-1", "prep-2", "chrom-1", "chrom-2", "ana-1", "ana-2"];
    let workers = ["w-lin", "w-chen", "w-zhou"];

    for step in 0..80 {
        let delta = 5_000 + (next_rand() % 45_000);
        let target = SimTime(world.now().as_u64() + delta);
        world.advance_to(target).unwrap();

        let cmd = match next_rand() % 9 {
            0 => Command::RestockMaterial {
                material_id: MaterialId::new("prep_kit").unwrap(),
                quantity: 1 + (next_rand() % 3),
            },
            1 => Command::AddOrder {
                order_code: Some(format!("GEN-{step}")),
                recipe_id: RecipeId::new("rcp-pd-standard").unwrap(),
                priority: match next_rand() % 4 {
                    0 => OrderPriority::Urgent,
                    1 => OrderPriority::High,
                    2 => OrderPriority::Normal,
                    _ => OrderPriority::Low,
                },
            },
            2 => Command::SetWorkerActive {
                worker_id: WorkerId::new(workers[(next_rand() as usize) % workers.len()]).unwrap(),
                active: (next_rand() % 3) != 0,
            },
            3 => Command::SetStationActive {
                station_id: StationId::new(stations[(next_rand() as usize) % stations.len()])
                    .unwrap(),
                active: (next_rand() % 4) != 0,
            },
            4 => Command::InjectFault {
                station_id: StationId::new(stations[(next_rand() as usize) % stations.len()])
                    .unwrap(),
                auto_repair_after_ms: if (next_rand() % 2) == 0 {
                    Some(10_000)
                } else {
                    None
                },
                reason: None,
            },
            5 => Command::RepairStation {
                station_id: StationId::new(stations[(next_rand() as usize) % stations.len()])
                    .unwrap(),
            },
            6 => Command::SetToolAccepting {
                tool_id: ToolId::new("tool-clean-1").unwrap(),
                accepting: (next_rand() % 2) == 0,
            },
            7 => Command::SetWorkerPreference {
                worker_id: WorkerId::new(workers[(next_rand() as usize) % workers.len()]).unwrap(),
                category: WorkCategory::Cleaning,
                rank: (next_rand() % 5) as u8,
            },
            _ => Command::CancelOrder {
                order_id: OrderId(1),
            },
        };

        let _ = world.apply_command_now(cmd).unwrap();
        world.validate_invariants().unwrap();
    }
}

#[test]
fn t19_branch_isolation_and_controlled_capacity_comparison() {
    let scenario = load_scenario("analysis_capacity_controlled");
    let mut base = World::new(scenario).unwrap();
    base.advance_to(SimTime(300_000)).unwrap();
    let snap = base.snapshot().unwrap();
    let origin_hash = snap.expected_state_hash.clone();
    let origin_t = snap.state.now_ms;
    let start_seq = snap.state.next_command_sequence;

    // Fork isolation check
    let fork_a = base.fork();
    let mut fork_b = base.fork();
    assert_eq!(fork_a.state_hash(), fork_b.state_hash());
    fork_b
        .apply_command_now(Command::EnableStandbyStation {
            station_id: StationId::new("ana-2").unwrap(),
        })
        .unwrap();
    assert_ne!(fork_a.state_hash(), fork_b.state_hash());

    // Branch A: keep 1 analyzer; Branch B: enable standby ana-2.
    let log_a = CommandLogFile {
        schema_version: sim_core::COMMAND_LOG_SCHEMA_VERSION.into(),
        engine_semantics_version: ENGINE_SEMANTICS_VERSION.into(),
        origin: CommandLogOrigin::Snapshot {
            origin_snapshot_hash: origin_hash.clone(),
            origin_time_ms: origin_t,
            start_command_sequence: start_seq,
        },
        records: vec![],
    };
    let log_b = CommandLogFile {
        schema_version: sim_core::COMMAND_LOG_SCHEMA_VERSION.into(),
        engine_semantics_version: ENGINE_SEMANTICS_VERSION.into(),
        origin: CommandLogOrigin::Snapshot {
            origin_snapshot_hash: origin_hash.clone(),
            origin_time_ms: origin_t,
            start_command_sequence: start_seq,
        },
        records: vec![CommandLogRecord {
            command_sequence: start_seq,
            sim_time_ms: origin_t,
            boundary: "after_settle".into(),
            command: Command::EnableStandbyStation {
                station_id: StationId::new("ana-2").unwrap(),
            },
            accepted: true,
            reason_code: "OK".into(),
            authority: None,
        }],
    };

    // Horizon 1_500_000ms: only some orders complete in Branch A, more complete in Branch B,
    // and incomplete orders MUST NOT be averaged into avg_completed_order_duration_ms.
    let cmp = World::compare_branches(
        snap,
        "1_analyzer",
        &log_a,
        "2_analyzers",
        &log_b,
        SimTime(1_500_000),
    )
    .unwrap();
    assert_eq!(cmp.origin_snapshot_hash, origin_hash);
    assert!(cmp.branch_b.completed_orders > cmp.branch_a.completed_orders);
    assert_eq!(
        cmp.branch_a.completed_order_durations_ms.len(),
        cmp.branch_a.completed_orders
    );
    assert_eq!(
        cmp.branch_b.completed_order_durations_ms.len(),
        cmp.branch_b.completed_orders
    );
    assert_eq!(
        cmp.branch_a.completed_orders + cmp.branch_a.in_progress_orders,
        cmp.branch_a.total_orders
    );
}
