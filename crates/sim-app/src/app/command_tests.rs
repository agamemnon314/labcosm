use super::{
    ScenarioPreset, SelectedTarget as Target, Session,
    command_provider::{Draft, options},
};
use sim_core::{
    Command, GridPos, PhysicalAction, ProcessStage, SampleId, SampleLocation, StationId,
    StorageSlotId, WorkerId,
};

const W: WorkerId = WorkerId(1);
const SLOT: StorageSlotId = StorageSlotId(1);
const SAMPLE: SampleId = SampleId(1);
const ST: StationId = StationId(1);
fn manual() -> Session {
    let p = ScenarioPreset::S17Physical;
    Session::build(p, p.load_scenario(), "手动".into(), 0.).unwrap()
}
fn action(s: &Session, target: Target, actor: Option<WorkerId>, title: &str) -> Draft {
    options(&s.world.view(), &s.world, 1, actor, &target)
        .into_iter()
        .find(|d| d.title.starts_with(title))
        .unwrap()
}
fn issue(s: &mut Session, target: Target, title: &str, ticks: u64) {
    let d = action(s, target, Some(W), title);
    assert_eq!(d.check(&s.world, &s.world.view(), 1), Ok(()));
    s.submit_draft(d, 1);
    assert!(s.world.is_paused());
    assert!(!s.interaction.feedback.contains("拒绝"));
    s.step_demo(ticks);
}
#[test]
fn shared_commands_complete_the_manual_twelve_tick_cycle() {
    let mut s = manual();
    assert!(s.selected.is_none() && !s.demo_script_enabled);
    let slot = Target::Slot(SLOT);
    let station = Target::Station(ST);
    issue(&mut s, slot.clone(), "拾取", 1);
    assert_eq!(
        s.world.view().samples[0].location,
        SampleLocation::CarriedBy { worker_id: W }
    );
    assert!(
        action(&s, station.clone(), Some(W), "装载")
            .check(&s.world, &s.world.view(), 1)
            .unwrap_err()
            .contains("操作位")
    );
    issue(&mut s, station.clone(), "前往", 2);
    issue(&mut s, station.clone(), "装载", 2);
    let run = s.world.process(ST).unwrap().id;
    assert_eq!(s.world.process(ST).unwrap().stage, ProcessStage::Loaded);
    let start = action(&s, station.clone(), None, "设备启动");
    assert_eq!(
        start.command,
        Command::SubmitAction {
            action: PhysicalAction::StartProcess {
                station_id: ST,
                process_id: run
            }
        }
    );
    s.submit_draft(start, 1);
    assert_eq!(s.world.now_tick().0, 5);
    assert_eq!(s.world.process(ST).unwrap().stage, ProcessStage::Running);
    s.step_demo(3);
    issue(&mut s, station, "取回", 1);
    issue(&mut s, slot.clone(), "前往", 2);
    issue(&mut s, slot, "放回", 1);
    let view = s.world.view();
    assert_eq!(view.now_tick.0, 12);
    assert_eq!(view.storage_slots[0].occupant, Some(SAMPLE));
    assert_eq!(view.samples[0].completed_stations, vec![ST]);
    assert!(view.tasks.is_empty() && view.workers[0].carried_samples.is_empty());
}
#[test]
fn menus_and_inspectors_share_the_actor_and_revalidate_before_submission() {
    let mut s = manual();
    let slot = Target::Slot(SLOT);
    let v = s.world.view();
    s.select(Some(Target::Worker(W)), false, 0.);
    s.open_context(&v, 1, Default::default(), vec![slot.clone()], false, false);
    let menu = s.interaction.panel.as_ref().unwrap();
    assert_eq!(s.selected, Some(Target::Worker(W)));
    let inspector = options(&v, &s.world, 1, Some(W), &slot);
    assert_eq!(menu.drafts, inspector);
    let stale = action(&s, slot.clone(), Some(W), "拾取");
    let walk = action(&s, Target::Cell(GridPos { x: 3, y: 3 }), Some(W), "前往");
    s.submit_draft(walk, 1);
    s.submit_draft(stale, 1);
    assert!(s.interaction.feedback.contains("人员正在执行其他作业"));
    assert_eq!(
        s.world.view().samples[0].location,
        SampleLocation::StorageSlot { slot_id: SLOT }
    );
    s.select(Some(slot.clone()), false, 0.);
    assert_eq!(s.interaction.inspector_actor, None);
    assert!(options(&v, &s.world, 1, None, &slot).is_empty());
}
#[test]
fn generation_cancellation_and_multi_selection_do_not_issue_jobs() {
    let mut s = manual();
    let d = action(&s, Target::Sample(SAMPLE), Some(W), "拾取");
    let before = s.world.save_snapshot_json().unwrap();
    s.submit_draft(d, 2);
    assert!(s.interaction.feedback.contains("会话或目标已变更"));
    s.interaction.moving = Some((1, W));
    s.interaction.clear();
    s.select(Some(Target::Worker(W)), false, 0.);
    s.select(Some(Target::Worker(WorkerId(2))), true, 0.);
    assert!(matches!(s.selected,Some(Target::Workers(ref ids)) if ids.len()==2));
    assert_eq!(s.selected.as_ref().and_then(Target::worker), None);
    s.select(Some(Target::Worker(W)), true, 0.);
    assert_eq!(s.selected, Some(Target::Worker(WorkerId(2))));
    s.select(None, false, 0.);
    assert_eq!(s.world.save_snapshot_json().unwrap(), before);
}
#[test]
fn stop_targets_exact_job_and_completed_process_identity_cannot_be_reused() {
    let mut s = manual();
    let move_order = action(&s, Target::Station(ST), Some(W), "前往");
    s.submit_draft(move_order, 1);
    let stop = action(&s, Target::Worker(W), Some(W), "停止");
    s.step_demo(2);
    let old = s.world.save_snapshot_json().unwrap();
    s.submit_draft(stop, 1);
    assert!(s.interaction.feedback.contains("作业已改变"));
    assert_eq!(old, s.world.save_snapshot_json().unwrap());
    let mut s = manual();
    issue(&mut s, Target::Slot(SLOT), "拾取", 1);
    issue(&mut s, Target::Station(ST), "前往", 2);
    issue(&mut s, Target::Station(ST), "装载", 2);
    let stale = action(&s, Target::Station(ST), None, "设备启动");
    s.submit_draft(stale.clone(), 1);
    s.step_demo(3);
    issue(&mut s, Target::Station(ST), "取回", 1);
    s.submit_draft(stale, 1);
    assert!(s.interaction.feedback.contains("未受理"));
}

#[test]
fn outside_click_dismisses_context_without_starting_the_clock() {
    use super::PdLabApp;
    use eframe::egui::{self, Event, PointerButton, Pos2};
    fn frame(host: &mut PdLabApp, ctx: &egui::Context, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1280., 720.),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| host.show_world(ctx, 0.));
    }
    fn click(host: &mut PdLabApp, ctx: &egui::Context, pos: Pos2) {
        frame(host, ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                host,
                ctx,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    }
    let mut host = PdLabApp::default();
    host.replace_session(manual());
    let ctx = egui::Context::default();
    frame(&mut host, &ctx, vec![]);
    // Calibrate against the live toolbar so font metrics do not define the assertion.
    let start = (40..400)
        .step_by(5)
        .map(|x| egui::pos2(x as f32, 12.))
        .find(|pos| {
            click(&mut host, &ctx, *pos);
            !host.active.as_ref().unwrap().world.is_paused()
        })
        .expect("normal toolbar starts simulation");
    click(&mut host, &ctx, start);
    let s = host.active.as_mut().unwrap();
    assert!(s.world.is_paused());
    s.open_context(
        &s.world.view(),
        1,
        egui::pos2(480., 360.),
        vec![Target::Station(ST)],
        false,
        false,
    );
    frame(&mut host, &ctx, vec![]);
    click(&mut host, &ctx, start);
    let s = host.active.as_ref().unwrap();
    assert!(s.interaction.panel.is_none());
    assert!(s.world.is_paused());
    click(&mut host, &ctx, start);
    assert!(!host.active.as_ref().unwrap().world.is_paused());
}

#[test]
fn releasing_a_single_frame_box_uses_the_original_press_and_no_click_follows() {
    use super::targeting::Interaction;
    use eframe::egui::{self, Event, PointerButton};
    let mut interaction = Interaction::default();
    let ctx = egui::Context::default();
    let start = egui::pos2(50., 100.);
    let end = egui::pos2(150., 160.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let viewport = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(900., 700.));
    let input = egui::RawInput {
        events: vec![
            button(start, true),
            Event::PointerMoved(end),
            button(end, false),
        ],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        let selection = interaction
            .selection_box(ctx, false, true, viewport)
            .unwrap();
        assert!(selection.released);
        assert_eq!(selection.bounds, egui::Rect::from_two_pos(start, end));
        assert!(interaction.box_origin.is_none());
    });
    let cancelled = egui::RawInput {
        events: vec![button(start, true), Event::PointerGone, button(end, false)],
        ..Default::default()
    };
    let _ = ctx.run(cancelled, |ctx| {
        assert!(
            interaction
                .selection_box(ctx, false, true, viewport)
                .is_none()
        )
    });
}

#[test]
fn secondary_click_outside_the_room_cancels_target_before_the_next_map_click() {
    use super::world_canvas::{MapClick, MapGesture};
    let mut s = manual();
    s.select(Some(Target::Worker(W)), false, 0.);
    s.interaction.moving = Some((1, W));
    let v = s.world.view();
    let before = s.world.save_snapshot_json().unwrap();
    s.map_input(MapGesture::Background { secondary: true }, &v, 1, 0.);
    assert!(s.interaction.moving.is_none());
    s.map_input(
        MapGesture::Click(MapClick {
            cell: GridPos { x: 5, y: 4 },
            pos: Default::default(),
            targets: vec![],
            secondary: false,
            shift: false,
        }),
        &v,
        1,
        0.,
    );
    assert!(s.selected.is_none());
    assert_eq!(s.world.save_snapshot_json().unwrap(), before);
}
