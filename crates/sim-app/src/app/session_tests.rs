use super::*;
use eframe::egui::{Key, Modifiers, Pos2, Rect, Vec2};

fn manual(now: f64) -> Session {
    let p = ScenarioPreset::S17Physical;
    Session::build(p, p.load_scenario(), "样品处理室".into(), now).unwrap()
}

#[test]
fn new_session_is_explicit_and_a_rejected_or_cancelled_replacement_keeps_the_original() {
    let mut host = PdLabApp::default();
    assert!(host.active.is_none());
    let mut first = manual(0.0);
    first.selected = Some(SelectedTarget::Worker(first.scenario.worker.id));
    first.world.step_tick();
    host.replace_session(first);
    let previous = host
        .active
        .as_ref()
        .unwrap()
        .world
        .save_snapshot_json()
        .unwrap();
    host.page = Page::New;
    let mut invalid = ScenarioPreset::S17Physical.load_scenario();
    invalid.room.width = 0;
    host.prepare(
        ScenarioPreset::S17Physical,
        Ok(invalid),
        "invalid".into(),
        1.0,
    );
    assert!(host.error.is_some());
    assert_eq!(host.generation, 1);
    assert_eq!(
        host.active
            .as_ref()
            .unwrap()
            .world
            .save_snapshot_json()
            .unwrap(),
        previous
    );
    host.prepare(
        ScenarioPreset::S17Physical,
        Ok(ScenarioPreset::S17Physical.load_scenario()),
        "B".into(),
        2.0,
    );
    assert_eq!(host.page, Page::Confirm);
    host.cancel();
    assert_eq!(host.page, Page::New);
    assert!(host.pending.is_none());
    assert_eq!(host.generation, 1);
    assert!(host.active.as_ref().unwrap().selected.is_some());
    host.prepare(
        ScenarioPreset::S17Physical,
        Ok(ScenarioPreset::S17Physical.load_scenario()),
        "B".into(),
        3.0,
    );
    host.discard(&egui::Context::default());
    let installed = host.active.as_ref().unwrap();
    assert_eq!(host.generation, 2);
    assert!(installed.selected.is_none() && installed.open_drawer.is_none());
    assert!(installed.world.is_paused());
    assert!(!installed.demo_script_enabled);
    assert_eq!(installed.world.now_tick().0, 0);
}

#[test]
fn menu_visibility_and_speed_preserve_pause_and_do_not_replay_elapsed_time() {
    let mut s = manual(0.0);
    s.dispatch_world_action(&s.world.view(), HudAction::SetSpeed(5), 0.0);
    assert!(s.world.is_paused());
    assert_eq!(s.advance(15.0, false), 0.0);
    s.dispatch_world_action(&s.world.view(), HudAction::TogglePause, 15.0);
    assert_eq!(s.advance(16.0, false), 0.0);
    s.advance(16.24, false);
    assert_eq!(s.world.now_tick().0, 1);
    s.advance(20.0, true);
    s.advance(220.0, true);
    assert_eq!(s.advance(400.0, false), 0.0);
    assert_eq!(s.world.now_tick().0, 1);
    s.advance(400.24, false);
    assert_eq!(s.world.now_tick().0, 2);
    s.dispatch_world_action(&s.world.view(), HudAction::TogglePause, 401.0);
    s.advance(402.0, true);
    s.advance(450.0, false);
    assert!(s.world.is_paused());
    assert_eq!(s.world.now_tick().0, 2);
}

#[test]
fn resize_and_drawer_changes_preserve_actual_zoom_and_world_anchor_until_fit() {
    let room = manual(0.0).world.view().room;
    let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(780.0, 480.0));
    let large = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1000.0));
    let mut camera = MapCamera::default();
    camera.fit_if_needed(MapCamera::world_viewport(small), room);
    camera.pan_cells = egui::vec2(1.0, -2.0);
    camera.zoom = 1.4;
    let p = camera.projection(small, room, false);
    camera.fit_if_needed(MapCamera::world_viewport(large), room);
    let resized = camera.projection(large, room, true);
    assert_eq!(p.cell_px, resized.cell_px);
    let anchor = p.screen_to_world(MapCamera::world_viewport(small).center());
    assert!(
        (anchor - resized.screen_to_world(MapCamera::world_viewport(large).center())).length()
            < 1e-4
    );
    let at = resized.world_to_screen(egui::vec2(3.5, 2.5));
    assert_eq!(
        resized.screen_to_grid(at),
        Some(sim_core::GridPos { x: 3, y: 2 })
    );
    camera.fit_next_frame();
    camera.fit_if_needed(MapCamera::world_viewport(large), room);
    assert_ne!(
        camera.projection(large, room, false).cell_px,
        resized.cell_px
    );
}

#[test]
fn system_key_chords_are_left_for_the_host_and_plain_space_is_consumed_once() {
    for modifiers in [Modifiers::ALT, Modifiers::SHIFT, Modifiers::CTRL] {
        let ctx = egui::Context::default();
        let press = |mods| egui::Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed: true,
            repeat: false,
            modifiers: mods,
        };
        let input = egui::RawInput {
            events: vec![press(modifiers), press(Modifiers::NONE)],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            assert!(input::InputRouter::key(ctx, Key::Space));
            assert!(!input::InputRouter::key(ctx, Key::Space));
            assert!(ctx.input(|i| i.events.iter().any(|event| {
                matches!(event, egui::Event::Key { modifiers: held, .. } if *held == modifiers)
            })));
        });
    }
}

#[test]
fn one_key_event_has_one_consumer() {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        assert!(input::InputRouter::key(ctx, Key::Space));
        assert!(!input::InputRouter::key(ctx, Key::Space));
    });
}

#[test]
fn a_complete_pointer_gesture_in_one_frame_pans_exactly_once() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    let mut camera = MapCamera::default();
    let scene = manual(0.0);
    let room = scene.world.view().room;
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 720.0));
    let from = egui::pos2(100.0, 110.0);
    let to = egui::pos2(140.0, 130.0);
    let cell = camera.projection_in(screen, room).cell_px;
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let events = vec![click(from, true), Event::PointerMoved(to), click(to, false)];
    let _ = ctx.run(
        egui::RawInput {
            events,
            ..Default::default()
        },
        |ctx| {
            camera.update_in(ctx, screen, room, false, true, 0.0);
        },
    );
    assert!((camera.pan_cells + (to - from) / cell).length() < 0.001);
}

#[test]
fn regression_scenarios_keep_their_controller_only_at_the_explicit_development_entry() {
    let mut host = PdLabApp::default();
    host.replace_session(manual(0.0));
    host.developer = true;
    let preset = ScenarioPreset::S21Recovery;
    let view = host.active.as_ref().unwrap().world.view();
    host.dispatch(
        &egui::Context::default(),
        &view,
        HudAction::SelectPreset(preset),
        0.0,
    );
    assert_eq!(host.page, Page::Confirm);
    host.discard(&egui::Context::default());
    let s = host.active.as_mut().unwrap();
    assert!(host.developer && s.demo_script_enabled);
    s.step_demo(2);
    assert!(!s.world.command_log().is_empty());
    host.open_catalog();
    host.prepare(
        ScenarioPreset::S17Physical,
        Ok(ScenarioPreset::S17Physical.load_scenario()),
        "new".into(),
        0.0,
    );
    host.discard(&egui::Context::default());
    assert!(!host.developer && !host.active.as_ref().unwrap().demo_script_enabled);
}
