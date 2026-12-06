use sim_core::{
    Command, GridPos, Orientation, Scenario, StationKind, TileEdit, TileKind, TimeAssignment,
    World,
    ids::{StationId, WorkerId},
    time::SimTime,
};
use std::fs;
use std::path::PathBuf;

fn load_campus_v3() -> Scenario {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = manifest_dir
        .join("..")
        .join("..")
        .join("scenarios")
        .join("pd_campus_v3.json");
    let raw = fs::read_to_string(path).expect("read pd_campus_v3.json");
    serde_json::from_str(&raw).expect("parse pd_campus_v3.json")
}

#[test]
fn t21_architect_room_enclosure_role_detection_and_path_safety() {
    let scenario = load_campus_v3();
    let mut world = World::new(scenario).expect("pd_campus_v3 valid");

    // 1. Enclose a 6x6 room on the East Expansion Outdoor lot (x: 34..40, y: 9..15)
    // leaving a door at (33, 11)/(33, 12) connecting straight from the central corridor!
    let mut edits = Vec::new();
    for y in 9..=14u16 {
        for x in 34..=39u16 {
            let is_border = y == 9 || y == 14 || x == 39;
            edits.push(TileEdit {
                pos: GridPos::new(x, y),
                tile: if is_border {
                    TileKind::Wall
                } else {
                    TileKind::Floor
                },
            });
        }
    }
    let paint_out = world
        .apply_command_now(Command::PaintTiles {
            edits,
            room_label_zh: Some("东翼扩建实验室".to_string()),
        })
        .unwrap();
    assert!(paint_out.accepted, "{}", paint_out.message_zh);

    // 2. Place a new UPLC Analytics station inside (35, 10) facing South (entry at (36, 12))
    let place_ana = world
        .apply_command_now(Command::PlaceStation {
            station_id: Some("ana-east-1".to_string()),
            name_zh: Some("东翼 UPLC 03".to_string()),
            station_kind: StationKind::Analytics,
            top_left: GridPos::new(35, 10),
            orientation: Orientation::South,
        })
        .unwrap();
    assert!(place_ana.accepted, "{}", place_ana.message_zh);

    let view1 = world.view();
    let east_st = view1
        .stations
        .iter()
        .find(|s| s.id.as_str() == "ana-east-1")
        .expect("placed station visible");
    assert_eq!(east_st.work_speed_permille, 1050);

    // 3. Building a Restroom inside the same cleanroom (without blocking doorway to ana-east-1) triggers contaminated penalty (850)
    let place_wc = world
        .apply_command_now(Command::PlaceStation {
            station_id: Some("wc-bad".to_string()),
            name_zh: Some("混建卫生间".to_string()),
            station_kind: StationKind::Restroom,
            top_left: GridPos::new(37, 12),
            orientation: Orientation::West,
        })
        .unwrap();
    assert!(place_wc.accepted, "{}", place_wc.message_zh);

    let view2 = world.view();
    let east_st2 = view2
        .stations
        .iter()
        .find(|s| s.id.as_str() == "ana-east-1")
        .unwrap();
    assert_eq!(east_st2.work_speed_permille, 850);
    let room = view2
        .map
        .rooms
        .iter()
        .find(|r| r.room_id == east_st2.room_id.as_deref().unwrap())
        .unwrap();
    assert_eq!(room.role_kind.as_deref(), Some("contaminated_lab"));

    // Demolish the misplaced restroom -> restores sterile 1050 bonus
    let demo = world
        .apply_command_now(Command::DemolishStation {
            station_id: StationId::new("wc-bad").unwrap(),
        })
        .unwrap();
    assert!(demo.accepted, "{}", demo.message_zh);
    let view3 = world.view();
    let east_st3 = view3
        .stations
        .iter()
        .find(|s| s.id.as_str() == "ana-east-1")
        .unwrap();
    assert_eq!(east_st3.work_speed_permille, 1050);

    // 4. Attempting to wall off the Cafeteria door (3, 10) to seal cafe-1 from storage must fail cleanly
    let block = world
        .apply_command_now(Command::PaintTiles {
            edits: vec![TileEdit {
                pos: GridPos::new(3, 10),
                tile: TileKind::Wall,
            }],
            room_label_zh: None,
        })
        .unwrap();
    assert!(!block.accepted);
    assert_eq!(block.reason_code, "PATH_BLOCKED");
}

#[test]
fn t22_multiday_timetable_clock_in_out_and_safe_sample_handoff() {
    let scenario = load_campus_v3();
    let mut world = World::new(scenario).expect("pd_campus_v3 valid");

    // Initially at 08:00, swing-shift worker 苏微 (w-su) starts OffSite while day workers are OnDuty
    let v0 = world.view();
    let cal0 = v0.calendar.as_ref().expect("calendar present");
    assert_eq!(cal0.day_index, 1);
    assert_eq!(cal0.hour_of_day, 8);
    let w_su_0 = v0.workers.iter().find(|w| w.id.as_str() == "w-su").unwrap();
    assert_eq!(w_su_0.attendance.as_deref(), Some("off_site"));

    // Advance into 14:30 (6.5 hours = 390_000 ms) -> 苏微 should have punched in!
    world.advance_to(SimTime(390_000)).unwrap();
    let v_mid = world.view();
    let w_su_mid = v_mid
        .workers
        .iter()
        .find(|w| w.id.as_str() == "w-su")
        .unwrap();
    assert!(
        w_su_mid.needs.as_ref().unwrap().punch_in_count >= 1,
        "swing worker must clock in for afternoon shift"
    );

    // Advance across two full days (48 game hours = 2_880_000 ms) checking invariants at intervals
    for step_ms in (450_000..=2_880_000).step_by(30_000) {
        world.advance_to(SimTime(step_ms)).unwrap();
        world.validate_invariants().unwrap();
    }

    let v_end = world.view();
    let cal_end = v_end.calendar.as_ref().unwrap();
    assert_eq!(cal_end.day_index, 3);
    assert!(
        v_end
            .workers
            .iter()
            .any(|w| w.needs.as_ref().unwrap().punch_out_count >= 1),
        "workers must clock out cleanly across days"
    );
    assert!(
        v_end.summary.completed_orders >= 4,
        "multi-day shifts should advance and complete orders, got {}",
        v_end.summary.completed_orders
    );
}

#[test]
fn t23_think_tree_needs_involuntary_slack_nudge_and_chunk_hash_parity() {
    let scenario = load_campus_v3();
    let mut world_single = World::new(scenario.clone()).expect("pd_campus_v3 valid");
    let mut world_chunked = World::new(scenario).expect("pd_campus_v3 valid");

    // Step in fine chunks vs direct jumps -> must retain 100% identical state hash (T13 invariance)
    for t in (15_000..=240_000).step_by(15_000) {
        world_chunked.advance_to(SimTime(t)).unwrap();
        let _ = world_chunked.view();
    }
    world_single.advance_to(SimTime(240_000)).unwrap();
    assert_eq!(
        world_chunked.state_hash(),
        world_single.state_hash(),
        "needs decay & think tree must be 100% chunk-invariant"
    );

    // Advance 5000ms ticks until overworked 沈墨 (w-shen) triggers involuntary slack, then test NudgeWorker + Snapshot!
    let mut observed_slack = false;
    for t in (245_000..=720_000).step_by(5_000) {
        world_single.advance_to(SimTime(t)).unwrap();
        let v = world_single.view();
        if let Some(w_shen) = v.workers.iter().find(|w| w.id.as_str() == "w-shen")
            && w_shen.is_slacking
        {
            observed_slack = true;
            // Snapshot while slacking -> restore -> hashes match
            let snap = world_single.snapshot().unwrap();
            let restored = World::restore(snap).unwrap();
            assert_eq!(restored.state_hash(), world_single.state_hash());

            // Player nudges 沈墨 back to work
            let nudge = world_single
                .apply_command_now(Command::NudgeWorker {
                    worker_id: WorkerId::new("w-shen").unwrap(),
                })
                .unwrap();
            assert!(nudge.accepted, "{}", nudge.message_zh);
            let v_after = world_single.view();
            let w_shen_after = v_after
                .workers
                .iter()
                .find(|w| w.id.as_str() == "w-shen")
                .unwrap();
            assert!(!w_shen_after.is_slacking);
            break;
        }
    }
    assert!(
        observed_slack,
        "overworked worker w-shen with zero joy slots should naturally trigger involuntary slack"
    );

    // Verify Schedule command works cleanly
    let sched_out = world_single
        .apply_command_now(Command::SetWorkerSchedule {
            worker_id: WorkerId::new("w-shen").unwrap(),
            hours: vec![12, 15],
            assignment: TimeAssignment::Joy,
        })
        .unwrap();
    assert!(sched_out.accepted, "{}", sched_out.message_zh);
}
