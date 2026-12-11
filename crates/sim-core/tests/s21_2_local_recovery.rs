use sim_core::*;
const DEF: &str = include_str!("../../../scenarios/demos/s21_2_local_recovery.json");
fn scene() -> ScenarioDef {
    serde_json::from_str(DEF).unwrap()
}
fn run(policy: CourierPolicy) -> (SampleId, usize) {
    let mut w = World::new_physical_only(scene().split().0).unwrap();
    let orders = [
        (SampleId(1), StorageSlotId(3)),
        (SampleId(2), StorageSlotId(4)),
    ];
    let mut first = None;
    for tick in 0..32 {
        if tick == 1 {
            w.apply_intervention(WorldIntervention::FaultStation {
                station_id: StationId(1),
            });
        }
        let mut p = w.worker_port(WorkerId(1)).unwrap();
        let o = p.observe();
        if let Some(a) = policy.next(&o, &orders) {
            if let WorkerAction::PickupSample { sample_id, .. } = a {
                first.get_or_insert(sample_id);
            }
            let result = p.submit(a);
            assert!(
                !matches!(result, CommandOutcome::Rejected { .. }),
                "{result:?}"
            );
        }
        w.step_tick();
    }
    let replay = World::replay_physical(scene().split().0, w.command_log(), SimTick(32)).unwrap();
    assert_eq!(replay.physical_projection(), w.physical_projection());
    let v = w.view();
    assert_eq!(v.station.service.generation, 1);
    assert!(!v.station.service.fault);
    for (s, target) in orders {
        assert_eq!(
            v.samples.iter().find(|x| x.id == s).unwrap().location,
            SampleLocation::StorageSlot { slot_id: target }
        );
    }
    (
        first.unwrap(),
        v.samples.iter().filter(|s| s.thermally_compromised).count(),
    )
}
#[test]
fn local_policy_recovers_from_surprise_fault_and_replays() {
    let a = run(CourierPolicy::Fifo);
    let b = run(CourierPolicy::ExposureFirst);
    assert_eq!(a, (SampleId(1), 1));
    assert_eq!(b, (SampleId(2), 0));
}
#[test]
fn stop_requires_current_owned_execution_and_preserves_custody() {
    let mut w = World::new_physical_only(scene().split().0).unwrap();
    let get = WorkerAction::PickupSample {
        sample_id: SampleId(1),
        slot_id: StorageSlotId(1),
    };
    w.worker_port(WorkerId(1)).unwrap().submit(get);
    w.step_tick();
    let mut p = w.worker_port(WorkerId(1)).unwrap();
    let CommandOutcome::Accepted { job_id, .. } = p.submit(WorkerAction::MoveWorker {
        destination: GridPos { x: 4, y: 3 },
    }) else {
        panic!("walk")
    };
    assert!(matches!(
        p.submit(WorkerAction::Control(WorkerControl::Stop { job_id })),
        CommandOutcome::Cancelled { .. }
    ));
    assert_eq!(p.observe().carried_samples.len(), 1);
    assert!(matches!(
        p.submit(WorkerAction::Control(WorkerControl::Stop { job_id })),
        CommandOutcome::Rejected { .. }
    ));
}
