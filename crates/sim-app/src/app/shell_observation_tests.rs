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

#[test]
fn dismissing_a_filter_eats_the_click_before_the_toolbar() {
    use egui::{Event, PointerButton, Pos2};
    let ctx = egui::Context::default();
    let mut starts = 0;
    let mut button = Pos2::ZERO;
    let mut combo = Pos2::ZERO;
    let mut frame = |events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(800., 480.),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
                let start = ui.button("Start");
                button = start.rect.center();
                starts += usize::from(start.clicked());
            });
            egui::Window::new("Manage")
                .fixed_pos(egui::pos2(40., 66.))
                .show(ctx, |ui| {
                    combo = egui::ComboBox::from_id_salt("status")
                        .selected_text("All")
                        .show_ui(ui, |ui| ui.label("Idle"))
                        .response
                        .rect
                        .center();
                });
            super::shell_world::shield_dropdown(ctx);
        });
        (button, combo, starts)
    };
    let click = |p: Pos2| {
        [true, false].map(|pressed| {
            vec![
                Event::PointerMoved(p),
                Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        })
    };
    frame(vec![]);
    let (button, combo, _) = frame(vec![]);
    for events in click(combo) {
        frame(events);
    }
    frame(vec![]);
    assert!(ctx.memory(|m| m.any_popup_open()));
    for events in click(button) {
        assert_eq!(frame(events).2, 0);
    }
    assert!(!ctx.memory(|m| m.any_popup_open()));
    frame(vec![]);
    frame(vec![]);
    let mut started = 0;
    for events in click(button) {
        started = frame(events).2;
    }
    assert_eq!(started, 1);
}

#[test]
fn a_new_check_reports_the_submitted_command_and_preserves_pause() {
    let mut host = PdLabApp::default();
    host.replace_session(room(ScenarioPreset::S16GowningFatigue));
    let s = host.active.as_mut().unwrap();
    let v = s.world.view();
    let id = v.stations[1].id;
    s.select(Some(SelectedTarget::Station(id)), false, 2.);
    s.interaction.feedback = "移动到此处".into();
    host.dispatch(
        &egui::Context::default(),
        &v,
        hud::HudAction::EnqueueManualCheck,
        3.,
    );
    let s = host.active.as_ref().unwrap();
    let after = s.world.view();
    let added = after
        .tasks
        .iter()
        .find(|t| !v.tasks.iter().any(|old| old.id == t.id))
        .unwrap();
    assert_eq!(added.station_id, id);
    assert!(matches!(added.kind, sim_core::TaskKind::ManualCheck { .. }));
    assert!(
        s.interaction.feedback.contains("新增待办"),
        "{}",
        s.interaction.feedback
    );
    assert!(!s.interaction.feedback.contains("移动"));
    assert!(s.world.is_paused());
    assert_eq!(after.now_tick, v.now_tick);
}
