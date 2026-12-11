use super::shell_notices::{Notices, Problem, RecordType, Subject};
use super::*;
use sim_core::{Command, PhysicalAction, StationId, WorkerId, WorldIntervention};

fn fixture() -> PdLabApp {
    let mut app = PdLabApp::default();
    app.replace_session(PdLabApp::maintenance_fixture(0.).unwrap());
    app
}
#[test]
fn acknowledgement_and_repair_do_not_clear_a_fault_before_completion() {
    let mut app = fixture();
    let s = app.active.as_mut().unwrap();
    let key = (Problem::Fault, StationId(1));
    let a = s.notices.active.get_mut(&key).unwrap();
    assert_eq!(a.started, 0);
    a.acknowledged = true;
    let world_view = s.world.view();
    for i in 0..10 {
        s.notices.update(&world_view, f64::from(i));
    }
    assert_eq!(s.notices.changes.len(), 1);
    assert!(s.notices.messages.is_empty());
    let worker = WorkerId(1);
    let station = world_view.stations[0].id;
    let submit = |s: &mut Session, action| {
        let result = s.world.apply_command(Command::SubmitAction { action });
        assert!(
            !matches!(result, sim_core::CommandOutcome::Rejected { .. }),
            "{result:?}"
        );
    };
    submit(
        s,
        PhysicalAction::MoveWorker {
            worker_id: worker,
            destination: world_view.stations[0].interaction_pos,
        },
    );
    s.step_demo(2);
    submit(
        s,
        PhysicalAction::Maintain {
            station_id: station,
            operator: worker,
            generation: 0,
        },
    );
    s.notices.update(&s.world.view(), 2.);
    assert_eq!(s.notices.active[&key].detail, "维修进行中");
    assert!(s.notices.active[&key].acknowledged);
    s.step_demo(1);
    s.notices.update(&s.world.view(), 3.);
    assert!(s.notices.active.contains_key(&key));
    s.step_demo(1);
    let v = s.world.view();
    s.notices.update(&v, 4.);
    assert!(!s.notices.active.contains_key(&key));
    assert_eq!(s.notices.changes.back().unwrap().tick, 4);
    assert!(s.notices.messages.back().unwrap().text.contains("维修完成"));
    let rebound = Notices::bound(app.generation + 1, &v);
    assert_eq!(rebound.cursor, v.physical_events.len());
    assert!(rebound.messages.is_empty() && rebound.active.is_empty());
    s.run_command(
        Command::ApplyIntervention {
            intervention: WorldIntervention::FaultStation {
                station_id: station,
            },
        },
        4.,
    );
    assert_eq!(s.notices.active[&key].started, 4);
    assert!(!s.notices.active[&key].acknowledged);
    let size = s.notices.messages.len();
    s.notices.update(&s.world.view(), 5.);
    assert_eq!(s.notices.messages.len(), size);
}
#[test]
fn binding_uses_current_facts_without_reannouncing_saved_events_and_old_subjects_cannot_navigate() {
    let mut app = fixture();
    let s = app.active.as_ref().unwrap();
    let mut v = s.world.view();
    let old = Subject::new(app.generation, SelectedTarget::Station(StationId(1)), &v);
    v.physical_events.push(sim_core::PhysicalEvent {
        tick: v.now_tick,
        kind: sim_core::PhysicalEventKind::EquipmentServiced {
            station: StationId(1),
            job: sim_core::JobId(8),
        },
    });
    let mut notices = Notices::bound(app.generation + 1, &v);
    notices.update(&v, 50.);
    assert!(notices.messages.is_empty() && notices.brief.is_none());
    assert!(notices.active.contains_key(&(Problem::Fault, StationId(1))));
    assert!(!old.live(notices.generation, &v));
    v.stations.clear();
    assert!(!old.live(old.generation, &v));
    notices.update(&v, 51.);
    assert!(notices.changes.back().unwrap().text.contains("离场"));
    let original_name = &notices
        .changes
        .back()
        .unwrap()
        .subject
        .as_ref()
        .unwrap()
        .name;
    assert!(original_name.contains("分析仪"));
    app.replace_session(PdLabApp::maintenance_fixture(53.).unwrap());
    assert!(!old.live(app.generation, &app.active.unwrap().world.view()));
}
#[test]
fn messages_merge_and_evict_while_independent_station_and_room_conditions_survive() {
    let mut v = fixture().active.unwrap().world.view();
    let mut records = Notices::bound(1, &v);
    for _ in 0..40 {
        records.message(RecordType::Commands, 1, "人员尚未到操作位".into(), None, 1.);
    }
    assert_eq!(records.messages.len(), 1);
    assert_eq!(records.messages.front().unwrap().count, 40);
    for i in 0..40 {
        records.message(RecordType::Commands, i, i.to_string(), None, 2.);
    }
    assert_eq!(records.messages.len(), 32);
    assert_eq!(records.messages.front().unwrap().tick, 8);
    v.stations[0].supply_interrupted = true;
    let mut room = sim_core::RoomCapability {
        station: v.stations[0].id,
        room: sim_core::RoomId(17),
        storage: vec![],
        doors: vec![],
        supplied: false,
        supply_interrupted: true,
        fault: false,
        under_repair: false,
        reserve_left: 1,
        reserve_max: 1,
        effective: sim_core::StorageCondition::Cold4C,
    };
    let p = (Problem::Protection, v.stations[0].id);
    v.room_capabilities = vec![room.clone()];
    records.update(&v, 3.);
    assert_eq!(records.active.len(), 2);
    room.reserve_left = 0;
    room.effective = sim_core::StorageCondition::Ambient;
    v.room_capabilities = vec![room];
    records.update(&v, 4.);
    assert!(records.active.contains_key(&p));
    v.stations[0].supply_interrupted = false;
    v.room_capabilities[0].supplied = true;
    records.update(&v, 5.);
    assert_eq!(records.active.len(), 1);
}

#[test]
fn supply_ending_and_reappearing_between_frames_produces_distinct_occurrences() {
    let mut v = fixture().active.unwrap().world.view();
    let station = v.stations[0].id;
    v.stations[0].supply_interrupted = true;
    let mut n = Notices::bound(5, &v);
    let key = (Problem::Supply, station);
    n.active.get_mut(&key).unwrap().acknowledged = true;
    for (tick, available) in [(2, true), (3, false)] {
        v.physical_events.push(sim_core::PhysicalEvent {
            tick: sim_core::SimTick(tick),
            kind: sim_core::PhysicalEventKind::SupplyChanged { station, available },
        });
    }
    v.now_tick = sim_core::SimTick(6);
    n.update(&v, 6.);
    assert_eq!(n.active[&key].started, 3);
    assert!(!n.active[&key].acknowledged);
    assert!(
        n.changes
            .iter()
            .any(|e| e.tick == 2 && e.text.contains("已解除"))
    );
}

#[test]
fn host_feedback_has_no_subject_even_with_a_station_selected() {
    let mut app = fixture();
    let s = app.active.as_mut().unwrap();
    s.selected = Some(SelectedTarget::Station(StationId(1)));
    s.interaction.feedback = "已保存维修演练".into();
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.show_world(ctx, 1.));
    let e = app
        .active
        .as_ref()
        .unwrap()
        .notices
        .messages
        .back()
        .unwrap();
    assert_eq!(e.text, "已保存维修演练");
    assert!(e.subject.is_none());
}
