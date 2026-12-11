use super::*;
use crate::app::maps::Tool;
use crate::app::{
    Page, PdLabApp, ScenarioPreset, Session, save::Slot, save_io::Reply,
    save_transaction::Operation,
};
use sim_core::{EquipmentArchetype, GridPos};

fn prepared() -> MapEditor {
    let mut e = MapEditor::builtin();
    e.tool = Tool::Place;
    e.kind = EquipmentArchetype::Balance;
    e.click(GridPos { x: 14, y: 39 }).unwrap();
    e
}

fn slot() -> Slot {
    Slot {
        id: "0123456789abcdef0123456789abcdef".into(),
        name: "旧运行".into(),
        tick: 0,
        millis: 100,
    }
}

#[test]
fn preview_is_read_only_and_a_repeated_placement_has_one_undo() {
    let mut e = MapEditor::builtin();
    let pos = GridPos { x: 14, y: 39 };
    e.tool = Tool::Place;
    e.kind = EquipmentArchetype::Balance;
    let candidate = e.proposal(pos).unwrap().unwrap();
    assert!(layout::preview(&candidate).is_ok());
    assert!(e.history.is_empty() && !e.dirty);
    let occupied = e.plan.station.footprint_pos;
    assert!(layout::preview(&e.proposal(occupied).unwrap().unwrap()).is_err());
    assert!(e.cancel_tool() && !e.dirty);
    e.tool = Tool::Place;
    e.click(pos).unwrap();
    assert!(e.click(pos).is_err());
    assert_eq!(e.history.len(), 1);
    e.undo();
    assert_eq!(e.plan, e.baseline);
    assert!(!e.dirty);
}

#[test]
fn back_open_and_import_can_be_cancelled_and_a_failed_write_keeps_both_documents_dirty() {
    let preset = ScenarioPreset::S17Physical;
    let s = Session::build(preset, preset.load_scenario(), "旧运行".into(), 0.).unwrap();
    let e = &mut prepared();
    let original = e.plan.clone();
    let persisted = e.baseline.clone();
    let text = encode(&persisted).unwrap();
    assert!(e.request_back() == MapAction::Stay && e.cancel_overlay());
    for (candidate, saved) in [(persisted.clone(), true), (decode(&text).unwrap(), false)] {
        e.request_open(Ok(candidate), saved);
        assert!(e.cancel_overlay());
        assert_eq!(e.plan, original);
        assert!(e.dirty && s.is_dirty());
    }
    e.request_back();
    assert!(e.save_and_continue(|_| Err("disk full".into())) == MapAction::Stay);
    assert!(e.error && e.intent.is_some() && e.dirty && s.is_dirty());
    assert_eq!(e.baseline, persisted);
    assert_eq!(e.plan, original);
    let mut bytes = String::new();
    assert!(
        e.save_and_continue(|raw| {
            bytes = raw.into();
            Ok(())
        }) == MapAction::Back
    );
    assert!(!e.dirty && s.is_dirty());
    let mut fresh = MapEditor::builtin();
    fresh.import(&bytes).unwrap();
    assert_eq!(fresh.plan, original);
}

#[test]
fn save_before_reopening_the_same_slot_and_discarding_back_restore_the_right_baseline() {
    let e = &mut prepared();
    let edited = e.plan.clone();
    e.request_open(Ok(e.baseline.clone()), true);
    e.save_and_continue(|_| Ok(()));
    assert_eq!(e.plan, edited);
    assert_eq!(e.baseline, edited);
    e.selected = Some(e.plan.station.id);
    e.name = "未保存的名字".into();
    e.rename().unwrap();
    e.request_back();
    assert!(e.finish_draft(true) == MapAction::Back && !e.is_dirty());
    assert_eq!(e.plan, edited);
}

#[test]
fn formats_cannot_be_misloaded_and_legacy_layout_is_validated() {
    let mut e = prepared();
    let p = ScenarioPreset::S17Physical;
    let session = Session::build(p, p.load_scenario(), "旧运行".into(), 0.).unwrap();
    let current = e.plan.clone();
    assert!(e.import(&session.capture(slot()).unwrap()).is_err());
    assert!(Session::from_save(&encode(&e.plan).unwrap(), None, 0.).is_err());
    let mut bad = current.clone();
    bad.room.width = 257;
    assert!(e.import(&serde_json::to_string(&bad).unwrap()).is_err());
    assert_eq!(e.plan, current);
    assert!(
        e.import(&serde_json::to_string(&e.baseline).unwrap())
            .is_ok()
    );
}

#[test]
fn candidate_cancel_and_failed_world_save_keep_the_running_world_and_layout_edits() {
    let mut app = PdLabApp::default();
    let preset = ScenarioPreset::S17Physical;
    let mut s = Session::build(preset, preset.load_scenario(), "旧运行".into(), 0.).unwrap();
    s.world.set_paused(false);
    app.replace_session(s);
    let old = app
        .active
        .as_ref()
        .unwrap()
        .world
        .save_snapshot_json()
        .unwrap();
    let e = prepared();
    let draft = e.plan.clone();
    app.editor = Some(e);
    app.open_editor();
    let generation = app.generation;
    app.active.as_mut().unwrap().advance(100., true);
    app.prepare(
        ScenarioPreset::FacilityMap,
        Ok(draft.clone()),
        "新运行".into(),
        101.,
    );
    assert_eq!(app.page, Page::Confirm);
    let ticket = app
        .saves
        .begin(
            generation,
            Operation::Write {
                slot: slot(),
                point: app.active.as_ref().unwrap().revision(),
                leave: true,
            },
        )
        .unwrap();
    app.finish_save(
        Reply {
            ticket,
            result: Err("storage denied".into()),
        },
        &egui::Context::default(),
        102.,
    );
    assert_eq!(app.page, Page::Confirm);
    assert!(app.pending.is_some());
    assert!(app.active.as_ref().unwrap().is_dirty() && app.editor.as_ref().unwrap().dirty);
    app.cancel();
    assert_eq!(app.page, Page::Editor);
    assert_eq!(app.generation, generation);
    assert_eq!(&app.editor.as_ref().unwrap().plan, &draft);
    let s = app.active.as_ref().unwrap();
    assert_eq!(s.world.save_snapshot_json().unwrap(), old);
    assert!(!s.world.is_paused() && s.last_time_secs.is_none());
    app.prepare(
        ScenarioPreset::FacilityMap,
        Ok(draft.clone()),
        "新运行".into(),
        103.,
    );
    app.discard(&egui::Context::default());
    assert_eq!(app.generation, generation + 1);
    assert_eq!(app.active.as_ref().unwrap().scenario, draft);
}

#[test]
fn escape_dismisses_only_the_layout_picker_and_document_replacement_refits_the_camera() {
    let mut app = PdLabApp::default();
    let mut e = MapEditor::builtin();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 640.));
    e.camera.fit_if_needed(viewport, e.plan.room);
    let original = e.camera.projection_in(viewport, e.plan.room).cell_px;
    e.choosing_layout = true;
    app.editor = Some(e);
    app.page = Page::Editor;
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        assert!(app.consume_escape(ctx));
    });
    assert_eq!(app.page, Page::Editor);
    let e = app.editor.as_mut().unwrap();
    assert!(!e.choosing_layout && !e.dirty);
    e.request_open(Ok(ScenarioPreset::S17Physical.load_scenario()), false);
    e.camera.fit_if_needed(viewport, e.plan.room);
    assert!(e.camera.projection_in(viewport, e.plan.room).cell_px > original * 2.);
}
