use sim_core::*;
const DEMO: &str = include_str!("../../../scenarios/demos/s20_facilities.json");
fn world() -> World {
    let s: ScenarioDef = serde_json::from_str(DEMO).unwrap();
    World::new_physical_only(s.split().0).unwrap()
}

#[test]
fn scoped_requests_share_the_command_log_and_cannot_change_actor() {
    let mut w = world();
    let mut direct = w.clone();
    let id = WorkerId(1);
    assert!(w.worker_port(WorkerId(999)).is_none());
    let local = w.observe_worker(id).unwrap();
    assert_eq!(w.worker_port(id).unwrap().observe(), local);
    let submit = |w: &mut World, req| w.worker_port(id).unwrap().submit(req);
    let wrong = WorkerAction::TakeFromRun {
        station_id: StationId(1),
        sample_id: SampleId(1),
        process_id: ProcessId(987),
    };
    assert!(matches!(
        submit(&mut w, wrong),
        CommandOutcome::Rejected { .. }
    ));
    assert!(w == direct);
    let pickup = PhysicalAction::PickupSample {
        worker_id: id,
        sample_id: SampleId(1),
        slot_id: StorageSlotId(1),
    };
    let a = submit(
        &mut w,
        WorkerAction::PickupSample {
            sample_id: SampleId(1),
            slot_id: StorageSlotId(1),
        },
    );
    assert!(matches!(a, CommandOutcome::Accepted { .. }));
    assert_eq!(
        a,
        direct.apply_command(Command::SubmitAction { action: pickup })
    );
    direct.step_tick();
    w.step_tick();
    assert!(w == direct);
    let a = submit(
        &mut w,
        WorkerAction::LoadSelection {
            station_id: StationId(1),
            version: 1,
            samples: vec![SampleId(1)],
        },
    );
    assert!(matches!(a, CommandOutcome::Accepted { .. }));
    assert_eq!(
        a,
        direct.apply_command(Command::LoadSelection {
            worker_id: id,
            station_id: StationId(1),
            version: 1,
            samples: vec![SampleId(1)]
        })
    );
    assert!(w == direct);
}

#[test]
fn v7_restored_interval_retains_its_optional_client_consumption() {
    let sc: ScenarioDef = serde_json::from_str(DEMO).unwrap();
    for attached in [false, true] {
        let mut w = if attached {
            World::new(sc.clone())
        } else {
            World::new_physical_only(sc.clone().split().0)
        }
        .unwrap();
        let cmds: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../scenarios/demos/s20_commands.json"))
                .unwrap();
        for t in 0..10 {
            for c in cmds.iter().filter(|c| c["at_tick"] == t) {
                let r = w.apply_command(serde_json::from_value(c["cmd"].clone()).unwrap());
                assert!(!matches!(r, CommandOutcome::Rejected { .. }));
            }
            let mut restored = World::load_snapshot(w.save_snapshot()).unwrap();
            w.step_tick();
            restored.step_tick();
            assert!(w == restored);
        }
    }
}
