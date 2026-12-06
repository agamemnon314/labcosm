use sim_core::{
    AuthorityLevel, AutoRestockRule, BacklogStandbyRule, Command, DirtyCleaningBoostRule, GridPos,
    MaterialId, OrderPriority, Orientation, Scenario, ScheduledIncidentDef, StandingPolicySet,
    StationKind, TileEdit, TileKind, WorkCategory, WorkerDef, World,
    ids::{StationId, WorkerId},
    time::SimTime,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn load_scenario(name: &str) -> Scenario {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios")
        .join(format!("{name}.json"));
    let raw = fs::read_to_string(&path).expect("read scenario");
    serde_json::from_str(&raw).expect("parse scenario")
}

#[test]
fn t24_authority_ring_isolation_blocks_cheats_and_marks_god_mode_tainted() {
    let scenario = load_scenario("pd_campus_v3");
    let mut world = World::new(scenario).expect("pd_campus_v3 valid");

    let agent_space = world.legal_actions(AuthorityLevel::AgentPolicy);
    assert!(!agent_space.god_mode_active);
    assert!(!agent_space.god_mode_tainted);
    let spawn_aff = agent_space
        .global_actions
        .iter()
        .find(|a| a.action_key == "spawn_worker")
        .unwrap();
    assert!(!spawn_aff.allowed);
    assert_eq!(spawn_aff.reason_code, "DIRECTOR_MODE_REQUIRED");

    let extra_worker = WorkerDef {
        id: WorkerId::new("w-temp").unwrap(),
        name_zh: "外援研究员".into(),
        start_pos: GridPos::new(2, 11),
        walk_ms_per_tile: 1000,
        initially_active: true,
        preferences: BTreeMap::from([(WorkCategory::Prep, 1), (WorkCategory::Cleaning, 2)]),
        initial_schedule: None,
        shift_label_zh: Some("临时增援".into()),
    };

    let blocked_cmds = vec![
        Command::InjectFault {
            station_id: StationId::new("ana-1").unwrap(),
            auto_repair_after_ms: None,
            reason: Some("作弊".into()),
        },
        Command::RepairStation {
            station_id: StationId::new("ana-1").unwrap(),
        },
        Command::PaintTiles {
            edits: vec![TileEdit {
                pos: GridPos::new(35, 3),
                tile: TileKind::Floor,
            }],
            room_label_zh: None,
        },
        Command::PlaceStation {
            station_id: None,
            name_zh: None,
            station_kind: StationKind::Prep,
            top_left: GridPos::new(35, 3),
            orientation: Orientation::South,
        },
        Command::DemolishStation {
            station_id: StationId::new("ana-2").unwrap(),
        },
        Command::SpawnWorker {
            worker: extra_worker.clone(),
        },
        Command::RemoveWorker {
            worker_id: WorkerId::new("w-lin").unwrap(),
        },
        Command::DirectorGrantMaterial {
            material_id: MaterialId::new("prep_kit").unwrap(),
            quantity: 10,
        },
        Command::SetGodMode { enabled: true },
    ];

    for cmd in blocked_cmds {
        let out = world
            .apply_command_checked(cmd, AuthorityLevel::AgentPolicy)
            .unwrap();
        assert!(!out.accepted);
        assert_eq!(out.reason_code, "DIRECTOR_MODE_REQUIRED");
    }

    assert!(!world.god_mode());
    assert!(!world.view().god_mode_tainted);
    assert_eq!(world.view().workers.len(), 5);

    // Enable God Mode via Director authority
    let gm_on = world
        .apply_command_checked(
            Command::SetGodMode { enabled: true },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    assert!(gm_on.accepted);
    assert!(world.god_mode());
    assert!(world.view().god_mode_tainted);

    // Director commands now succeed
    let spawned = world
        .apply_command_checked(
            Command::SpawnWorker {
                worker: extra_worker,
            },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    assert!(spawned.accepted);
    assert_eq!(world.view().workers.len(), 6);

    // Turning God Mode off keeps god_mode_tainted permanently true across snapshots
    let gm_off = world
        .apply_command_checked(
            Command::SetGodMode { enabled: false },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    assert!(gm_off.accepted);
    assert!(!world.god_mode());
    assert!(world.view().god_mode_tainted);

    let snap = world.snapshot().unwrap();
    let restored = World::restore(snap).unwrap();
    assert!(!restored.god_mode());
    assert!(restored.view().god_mode_tainted);
    assert_eq!(restored.view().workers.len(), 6);
}

#[test]
fn t25_standing_policies_and_scheduled_incidents_chunk_invariant() {
    let mut scenario = load_scenario("pd_baseline");
    scenario.procurement_lead_time_ms = Some(30_000);
    scenario.standing_policies = StandingPolicySet {
        auto_restock: vec![AutoRestockRule {
            material_id: MaterialId::new("prep_kit").unwrap(),
            enabled: true,
            trigger_at_or_below: 2,
            order_qty: 2,
            lead_time_ms: 30_000,
            max_pending: 2,
        }],
        backlog_standby: vec![BacklogStandbyRule {
            station_kind: StationKind::Analytics,
            enabled: true,
            activate_at_backlog: 1,
            drain_at_or_below: 0,
        }],
        dirty_cleaning_boost: DirtyCleaningBoostRule {
            enabled: true,
            trigger_dirty_count: 1,
        },
    };
    let first_recipe_id = scenario.recipes[0].id.clone();
    scenario.scheduled_incidents = vec![
        ScheduledIncidentDef::ArriveOrder {
            at_ms: SimTime(20_000),
            order_code: "INC-URGENT-01".into(),
            recipe_id: first_recipe_id,
            priority: OrderPriority::Urgent,
        },
        ScheduledIncidentDef::InjectStationFault {
            at_ms: SimTime(45_000),
            station_id: StationId::new("prep-1").unwrap(),
            auto_repair_after_ms: Some(15_000),
            reason_zh: "剧本预定故障".into(),
        },
    ];

    let val_rep = scenario.validate_report();
    assert!(val_rep.valid, "diagnostics: {:?}", val_rep.diagnostics);

    let mut w_direct = World::new(scenario.clone()).expect("valid direct");
    w_direct.advance_to(SimTime(600_000)).unwrap();

    let mut w_chunked = World::new(scenario).expect("valid chunked");
    for t in (10_000..=600_000).step_by(10_000) {
        w_chunked.advance_to(SimTime(t as u64)).unwrap();
    }

    assert_eq!(w_direct.state_hash(), w_chunked.state_hash());

    let v = w_direct.view();
    assert_eq!(v.summary.total_orders, 7);
    assert!(
        v.materials[0].total_received >= 6,
        "auto_restock should trigger replenishment with lead_time_ms"
    );
    assert!(
        v.recent_events
            .iter()
            .any(|e| matches!(e.kind, sim_core::view::AuditEventKind::PolicyAutoAction))
    );
    assert!(v.recent_events.iter().any(|e| matches!(
        e.kind,
        sim_core::view::AuditEventKind::ScheduledIncidentTriggered
    )));
}

#[test]
fn t26_scenario_validation_report_and_god_mode_export_loop() {
    let mut broken = load_scenario("single_order");
    broken.scenario_id = "".into();
    broken.stations[0].id = broken.stations[1].id.clone();
    broken.workers[0].start_pos = GridPos::new(0, 0); // wall
    let report = broken.validate_report();
    assert!(!report.valid);
    assert!(
        report.diagnostics.len() >= 3,
        "should emit all diagnostics instead of failing fast: {:?}",
        report.diagnostics
    );

    // Edit pd_campus_v3 in God Mode and reverse-export clean Scenario
    let scenario = load_scenario("pd_campus_v3");
    let mut world = World::new(scenario).unwrap();
    world
        .apply_command_checked(
            Command::SetGodMode { enabled: true },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    let mut floor_edits = vec![TileEdit {
        pos: GridPos::new(33, 5),
        tile: TileKind::Door,
    }];
    for y in 2..=8 {
        for x in 34..=39 {
            floor_edits.push(TileEdit {
                pos: GridPos::new(x, y),
                tile: TileKind::Floor,
            });
        }
    }
    assert!(
        world
            .apply_command_checked(
                Command::PaintTiles {
                    edits: floor_edits,
                    room_label_zh: Some("东区扩展室".into()),
                },
                AuthorityLevel::DirectorGodMode,
            )
            .unwrap()
            .accepted
    );
    let placed = world
        .apply_command_checked(
            Command::PlaceStation {
                station_id: Some("prep-exported".into()),
                name_zh: Some("扩展制备台".into()),
                station_kind: StationKind::Prep,
                top_left: GridPos::new(35, 3),
                orientation: Orientation::South,
            },
            AuthorityLevel::DirectorGodMode,
        )
        .unwrap();
    assert!(placed.accepted, "place rejected: {}", placed.message_zh);

    let exported = world.export_as_scenario("custom_v4".into(), "自定义导出演示剧本".into());
    assert!(exported.validate_report().valid);
    let restarted = World::new(exported).expect("exported scenario restarts cleanly");
    assert!(
        restarted
            .view()
            .stations
            .iter()
            .any(|s| s.id.as_str() == "prep-exported")
    );
}
