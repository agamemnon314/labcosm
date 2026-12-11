use sim_core::*;
const DEF: &str = include_str!("../../../scenarios/demos/s23_thermal.json");
const ST: StationId = StationId(1);
const W: WorkerId = WorkerId(1);
fn scene(eject: bool) -> World {
    let mut d: ScenarioDef = serde_json::from_str(DEF).unwrap();
    if eject {
        d.station
            .physical_mode
            .as_mut()
            .unwrap()
            .completion_disposition = CompletionDisposition::EjectToOutput;
    }
    World::new_physical_only(d.split().0).unwrap()
}
fn act(w: &mut World, action: PhysicalAction) -> CommandOutcome {
    w.apply_command(Command::SubmitAction { action })
}
fn load_start(w: &mut World, id: u32) -> ProcessId {
    let s = SampleId(id);
    for a in [
        PhysicalAction::PickupSample {
            worker_id: W,
            sample_id: s,
            slot_id: StorageSlotId(id),
        },
        PhysicalAction::LoadChamber {
            worker_id: W,
            station_id: ST,
            sample_id: s,
        },
    ] {
        let r = act(w, a);
        assert!(matches!(r, CommandOutcome::Accepted { .. }), "{a:?}: {r:?}");
        w.step_tick();
    }
    let process_id = w.process(ST).unwrap().id;
    let r = act(
        w,
        PhysicalAction::StartProcess {
            station_id: ST,
            process_id,
        },
    );
    assert!(!matches!(r, CommandOutcome::Rejected { .. }), "{r:?}");
    process_id
}
fn take(w: &mut World, id: u32, p: ProcessId) -> CommandOutcome {
    act(
        w,
        PhysicalAction::TakeFromRun {
            worker_id: W,
            station_id: ST,
            sample_id: SampleId(id),
            process_id: p,
        },
    )
}
#[test]
fn continuous_hold_resets_and_safe_removal_uses_existing_protocol() {
    for outage in [false, true] {
        let mut w = scene(false);
        let p = load_start(&mut w, 1);
        let end = if outage { 10 } else { 7 };
        for elapsed in 0..end {
            if outage && (elapsed == 4 || elapsed == 5) {
                w.apply_intervention(WorldIntervention::SetStationSupply {
                    station_id: ST,
                    available: elapsed == 5,
                });
            }
            assert!(matches!(
                take(&mut w, 1, p),
                CommandOutcome::Rejected { .. }
            ));
            w.step_tick();
            if elapsed == 3 || elapsed == 4 {
                w = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
            }
            let t = w.process(ST).unwrap().thermal.unwrap();
            if elapsed == 3 {
                assert_eq!((t.level, t.held), (3, 1));
            }
            if outage && elapsed == 4 {
                assert_eq!((t.level, t.held), (2, 0));
            }
        }
        assert_eq!(
            w.process(ST).unwrap().stage,
            ProcessStage::CompletedInChamber
        );
        assert_eq!(w.process(ST).unwrap().thermal.unwrap().level, 1);
        assert!(matches!(
            take(&mut w, 1, p),
            CommandOutcome::Accepted { .. }
        ));
        w.step_tick();
        assert!(w.process(ST).is_none());
    }
}
#[test]
fn full_output_retains_second_cycle_and_ejects_after_space_is_freed() {
    let mut w = scene(true);
    let first = load_start(&mut w, 1);
    for _ in 0..7 {
        w.step_tick();
    }
    assert!(w.process(ST).is_none());
    let second = load_start(&mut w, 2);
    for _ in 0..10 {
        w.step_tick();
    }
    let completed=w.physical_projection().events.into_iter().filter(|e|matches!(e.kind,PhysicalEventKind::ProcessPhysicallyCompleted{process,..} if process==second)).count();
    assert_eq!(completed, 1);
    assert_eq!(w.process(ST).unwrap().id, second);
    assert_eq!(
        w.process(ST).unwrap().stage,
        ProcessStage::CompletedInChamber
    );
    assert!(matches!(
        take(&mut w, 1, first),
        CommandOutcome::Accepted { .. }
    ));
    w.step_tick();
    w.step_tick();
    assert!(w.process(ST).is_none());
    assert_eq!(
        w.view().samples[1].location,
        SampleLocation::StationOutput { station_id: ST }
    );
}

#[test]
fn passive_cooling_continues_on_an_unpowered_station() {
    let mut w = scene(false);
    load_start(&mut w, 1);
    for _ in 0..5 {
        w.step_tick();
    }
    assert_eq!(
        w.process(ST).unwrap().thermal.unwrap().phase,
        ThermalPhase::Cooling
    );
    w.apply_intervention(WorldIntervention::SetStationSupply {
        station_id: ST,
        available: false,
    });
    w.step_tick();
    w.step_tick();
    assert_eq!(
        w.process(ST).unwrap().stage,
        ProcessStage::CompletedInChamber
    );
}
