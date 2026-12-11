use super::{
    shell_management::{Section, Table, rows},
    *,
};

fn room(p: ScenarioPreset) -> Session {
    Session::build(p, p.load_scenario(), "现场".into(), 0.).unwrap()
}

#[test]
fn search_filter_reverse_and_location_resolve_the_visible_id() {
    let mut s = room(ScenarioPreset::S16GowningFatigue);
    let v = s.world.view();
    assert_eq!(v.workers.len(), 3);
    let mut table = Table {
        reverse: true,
        ..Default::default()
    };
    let mut shown = rows(&v, Section::People);
    table.apply(&mut shown);
    let name = shown[1].name.to_owned();
    let target = shown[1].target.clone();
    table.query = name.clone();
    let mut shown = rows(&v, Section::People);
    table.apply(&mut shown);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].target, target);
    let center = s.camera.pan_cells;
    s.select(Some(target.clone()), false, 1.);
    assert_eq!(s.camera.pan_cells, center);
    let worker = v.workers.iter().find(|w| w.name == name).unwrap();
    assert_eq!(target.position(&v, false), Some(worker.pos));
    table.filter = Some("不存在的状态".into());
    let mut empty = rows(&v, Section::People);
    table.apply(&mut empty);
    assert!(empty.is_empty());
    assert_eq!(s.selected, Some(target));
}

#[test]
fn world_capability_keeps_empty_work_available_and_replacement_clears_panel_and_identity() {
    let mut app = PdLabApp::default();
    let mut s = room(ScenarioPreset::S16GowningFatigue);
    let mut v = s.world.view();
    assert!(v.has_workflow);
    v.tasks.clear();
    assert!(Section::Work.available(&v));
    s.select(Some(SelectedTarget::Worker(v.worker.id)), false, 0.);
    app.replace_session(s);
    app.observation.open = true;
    app.observation.cleanliness = true;
    let small = room(ScenarioPreset::S17Physical);
    assert_eq!(small.world.view().worker.id, v.worker.id);
    assert!(!Section::Work.available(&small.world.view()));
    app.replace_session(small);
    assert!(app.active.as_ref().unwrap().selected.is_none());
    assert!(!app.observation.open && !app.observation.cleanliness);
}

#[test]
fn overlay_reads_room_threshold_equality_unknown_and_zero_without_mutating_world() {
    let s = room(ScenarioPreset::S16GowningFatigue);
    let snapshot = s.world.save_snapshot_json().unwrap();
    let v = s.world.view();
    let mut r = v
        .rooms
        .iter()
        .find(|r| r.min_cleanliness_permille > 0)
        .unwrap()
        .clone();
    let at = r.cells[0];
    assert_eq!(
        crate::art::cleanliness::reading(v.room_at(at)),
        Some((r.cleanliness_permille, r.min_cleanliness_permille, true))
    );
    r.min_cleanliness_permille = 650;
    for (level, met) in [(649, false), (650, true), (651, true)] {
        r.cleanliness_permille = level;
        assert_eq!(
            crate::art::cleanliness::reading(Some(&r)),
            Some((level, 650, met))
        );
    }
    r.min_cleanliness_permille = 0;
    r.cleanliness_permille = 0;
    assert_eq!(
        crate::art::cleanliness::reading(Some(&r)),
        Some((0, 0, true))
    );
    r.kind = sim_core::RoomZoneKind::Unmapped;
    assert_eq!(crate::art::cleanliness::reading(Some(&r)), None);
    let small = room(ScenarioPreset::S17Physical);
    assert_eq!(
        crate::art::cleanliness::reading(small.world.view().room_at(at)),
        None
    );
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        let p = ctx.layer_painter(egui::LayerId::background());
        let proj = s.camera.projection_in(ctx.screen_rect(), v.room);
        crate::art::cleanliness::draw(&p, &proj, &v);
    });
    assert_eq!(s.world.save_snapshot_json().unwrap(), snapshot);
}

#[test]
fn materials_inventory_retains_distinct_slots_and_samples_with_real_positions() {
    let s = room(ScenarioPreset::S17Physical);
    let v = s.world.view();
    let entries = rows(&v, Section::Materials);
    let sample = entries
        .iter()
        .find(|r| r.name == v.samples[0].name)
        .unwrap();
    let rack = entries
        .iter()
        .find(|r| r.name == v.storage_slots[0].name)
        .unwrap();
    assert_ne!(sample.target, rack.target);
    assert_eq!(sample.status, "在库");
    assert_eq!(rack.status, "储位有样品");
    assert_eq!(
        sample.target.position(&v, false),
        rack.target.position(&v, false)
    );
}
