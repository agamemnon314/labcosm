use sim_core::jobs::WorkRequestKind;
use sim_core::rooms::{RoomTuning, recompute_enclosed_rooms};
use sim_core::scenario::{InitialOrderDef, WorkCategory};
use sim_core::spatial::{MapDef, TileKind};
use sim_core::{Command, OrderPriority, RecipeId, Scenario, SimTime, WorkSelectionMode, World};
use std::collections::BTreeMap;

fn scenario() -> Scenario {
    serde_json::from_str(include_str!("../../../scenarios/single_order.json")).unwrap()
}

#[test]
fn worker_work_givers_and_optional_global_matching_have_distinct_choice_boundaries() {
    let mut s = scenario();
    let mut archive_recipe = s.recipes[0].clone();
    archive_recipe.id = RecipeId::new("archive-raw").unwrap();
    archive_recipe.stages.remove(0);
    s.initial_orders.push(InitialOrderDef {
        order_code: "URGENT-ARCHIVE".into(),
        recipe_id: archive_recipe.id.clone(),
        priority: OrderPriority::Urgent,
    });
    s.recipes.push(archive_recipe);
    s.workers[0].preferences.insert(WorkCategory::Prep, 1);
    s.workers[0].preferences.insert(WorkCategory::Archive, 1);
    s.work_selection_mode = WorkSelectionMode::Autonomous;
    let local = World::new(s.clone()).unwrap();
    let local_job = local.view().workers[0].assignment_kind.clone().unwrap();
    assert!(
        matches!(
            local_job,
            WorkRequestKind::AdvanceSampleStage {
                category: WorkCategory::Prep,
                ..
            }
        ),
        "equal work-type ranks use the declared giver order before scanning targets"
    );
    s.work_selection_mode = WorkSelectionMode::Greedy;
    let central = World::new(s).unwrap();
    assert!(
        matches!(
            central.view().workers[0].assignment_kind,
            Some(WorkRequestKind::AdvanceSampleStage {
                category: WorkCategory::Archive,
                ..
            })
        ),
        "the explicit global adapter may compare urgency across work types"
    );
    local.validate_invariants().unwrap();
    central.validate_invariants().unwrap();
}

#[test]
fn old_engine_logs_and_snapshots_are_rejected_instead_of_reinterpreted() {
    let s = scenario();
    let mut world = World::new(s.clone()).unwrap();
    world.advance_to(SimTime(1500)).unwrap();
    world
        .apply_command_now(Command::SetWorkSelectionMode {
            mode: WorkSelectionMode::Managed,
        })
        .unwrap();
    let mut log = world.command_log();
    log.engine_semantics_version = "0.2.0".into();
    let error = World::replay_from_scenario(s, &log, SimTime(10_000))
        .unwrap_err()
        .to_string();
    assert!(error.contains("engine semantics"), "{error}");
    let mut snapshot = world.snapshot().unwrap();
    assert_eq!(snapshot.schema_version, "pd-world-snapshot-v2");
    snapshot.engine_semantics_version = "0.2.0".into();
    assert!(
        World::restore(snapshot)
            .unwrap_err()
            .to_string()
            .contains("engine_semantics_version")
    );
}

#[test]
fn new_enclosures_cannot_reuse_the_id_of_a_retained_room() {
    let mut map = MapDef {
        width: 10,
        height: 5,
        tiles: vec![TileKind::Wall; 50],
        rooms: Vec::new(),
    };
    for y in 1..=2 {
        for x in 1..=2 {
            map.tiles[y * 10 + x] = TileKind::Floor;
        }
    }
    recompute_enclosed_rooms(
        &mut map,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &RoomTuning::default(),
    );
    let retained_id = map.rooms[0].room_id.clone();
    for y in 1..=2 {
        for x in 6..=7 {
            map.tiles[y * 10 + x] = TileKind::Floor;
        }
    }
    recompute_enclosed_rooms(
        &mut map,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &RoomTuning::default(),
    );
    assert_eq!(map.rooms.len(), 2);
    assert_eq!(map.rooms[0].room_id, retained_id);
    assert_ne!(map.rooms[0].room_id, map.rooms[1].room_id);
    let stable = map.clone();
    recompute_enclosed_rooms(
        &mut map,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &RoomTuning::default(),
    );
    assert_eq!(map, stable);
}

#[test]
fn uncalibrated_room_speed_has_a_neutral_default_and_invalid_parameters_fail() {
    let s = scenario();
    assert_eq!(s.room_tuning.dedicated_speed_permille, 1000);
    assert_eq!(s.room_tuning.contaminated_speed_permille, 1000);
    let mut invalid = s.clone();
    invalid.room_tuning.dedicated_speed_permille = 0;
    assert!(World::new(invalid).is_err());
    let mut invalid = s;
    invalid.activity_tuning.eat_meal.duration_ms = 0;
    assert!(World::new(invalid).is_err());
}

#[test]
fn laboratory_settles_while_personal_life_and_future_calendar_checks_continue() {
    let mut s = scenario();
    s.day_cycle = Some(sim_core::DayCycleConfig {
        ms_per_game_hour: 60_000,
        start_hour: 8,
        apply_room_speed_effects: false,
    });
    s.work_selection_mode = WorkSelectionMode::Autonomous;
    let mut world = World::new(s).unwrap();
    world.advance_to(SimTime(50_000)).unwrap();
    let view = world.view();
    assert!(view.summary.all_orders_completed);
    assert!(view.summary.lab_settled_and_clean);
    assert!(view.summary.has_pending_effective_events);
    assert!(
        view.workers
            .iter()
            .any(|w| matches!(w.assignment_kind, Some(WorkRequestKind::Personal { .. })))
    );
    let snapshot = world.snapshot().unwrap();
    assert!(
        snapshot
            .state
            .tools
            .values()
            .all(|t| matches!(t.state, sim_core::resources::SharedToolState::Docked { .. }))
    );
    assert!(
        snapshot
            .state
            .materials
            .values()
            .all(|m| m.issued_unconsumed == 0 && m.reserved_on_shelf.is_empty())
    );
    world.validate_invariants().unwrap();
}
