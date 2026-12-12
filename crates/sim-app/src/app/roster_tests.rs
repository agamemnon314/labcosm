use super::{ScenarioPreset, Session, roster::Roster, save::Slot};
use sim_core::{SampleLocation::*, StationId, StorageSlotId, WorkerId};

#[test]
fn multiple_rooms_dispatch_without_a_demo_script() {
    let p = ScenarioPreset::NightShift;
    let scene = p.load_scenario();
    assert!(
        scene
            .initial_tasks
            .iter()
            .all(|t| t.assigned_worker.is_none())
    );
    let mut s = Session::build(p, scene, "多室".into(), 0.).unwrap();
    assert!(!s.demo_script_enabled);
    assert!(s.world.has_workflow());
    s.advance(4., false);
    assert_eq!(s.world.now_tick().0, 0);
    let start = s.world.view();
    assert_eq!(
        (
            start.workers.len(),
            start.stations.len(),
            start.rooms.len(),
            start.doors.len()
        ),
        (60, 34, 11, 18)
    );
    let mut crossed = false;
    let mut moved = std::collections::HashSet::new();
    for tick in 0..=120 {
        let v = s.world.view();
        if tick <= 14 {
            let expected = match tick {
                0..=4 | 11..=13 => CarriedBy {
                    worker_id: WorkerId(1),
                },
                5..=9 => InsideStation {
                    station_id: StationId(1),
                },
                10 => StationOutput {
                    station_id: StationId(1),
                },
                _ => StorageSlot {
                    slot_id: StorageSlotId(1),
                },
            };
            let item = v.samples.iter().find(|s| s.id.0 == 1).unwrap();
            assert_eq!(item.location, expected, "tick {tick}");
            assert_eq!(
                v.workers
                    .iter()
                    .filter(|w| w.carried_samples.contains(&item.id))
                    .count(),
                usize::from(matches!(expected, CarriedBy { .. }))
            );
        }
        for w in &v.workers {
            let old = start.workers.iter().find(|old| old.id == w.id).unwrap();
            if old.pos != w.pos {
                moved.insert(w.id);
            }
            if let (Some(a), Some(b)) = (v.room_at(old.pos), v.room_at(w.pos)) {
                crossed |= a.id != b.id;
            }
        }
        if tick < 120 {
            s.step_demo(1);
        }
    }
    assert!(crossed);
    assert!(moved.len() > 30);
    assert!(s.world.view().completed_count > 0);
    println!(
        "moved {} of 60, completed {} at tick 120",
        moved.len(),
        s.world.view().completed_count
    );
}

#[test]
fn removing_work_removes_motion_and_save_does_not_restore_a_filter() {
    let p = ScenarioPreset::NightShift;
    let mut scene = p.load_scenario();
    scene.initial_tasks.clear();
    let mut idle = Session::build(p, scene, "空班".into(), 0.).unwrap();
    let before = idle.world.view().workers;
    idle.step_demo(60);
    assert_eq!(before, idle.world.view().workers);
    let mut s = Session::build(p, p.load_scenario(), "运行".into(), 0.).unwrap();
    s.step_demo(8);
    s.roster = Roster::All;
    let slot = Slot {
        id: "a0000000000000000000000000000000".into(),
        millis: 1,
        tick: 8,
        name: "夜班".into(),
    };
    let mut restored = Session::from_save(&s.capture(slot).unwrap(), None, 45.).unwrap();
    assert!(restored.roster == Roster::Closed);
    assert!(!restored.demo_script_enabled);
    s.step_demo(10);
    restored.step_demo(10);
    assert_eq!(s.world.view().workers, restored.world.view().workers);
    assert_eq!(s.world.view().samples, restored.world.view().samples);
}

#[test]
fn dispatch_reacts_to_a_different_cast_and_workload() {
    let p = ScenarioPreset::NightShift;
    let mut scene = p.load_scenario();
    scene.worker.id = WorkerId(901);
    scene.extra_workers.clear();
    scene
        .initial_tasks
        .retain(|t| t.sample_id == Some(sim_core::SampleId(1)));
    let mut s = Session::build(p, scene, "单人对照".into(), 0.).unwrap();
    s.step_demo(2);
    let v = s.world.view();
    assert_eq!(v.workers.len(), 1);
    assert_eq!(
        v.samples[0].location,
        CarriedBy {
            worker_id: WorkerId(901)
        }
    );
    assert!(v.wait_queue.is_empty());
    s.step_demo(12);
    assert_eq!(s.world.view().completed_count, 1);
}
