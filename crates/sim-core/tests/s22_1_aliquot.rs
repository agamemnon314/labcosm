use sim_core::*;
const DEF: &str = include_str!("../../../scenarios/demos/s22_quantities.json");
fn scene() -> World {
    let d: ScenarioDef = serde_json::from_str(DEF).unwrap();
    World::new_physical_only(d.split().0).unwrap()
}
fn submit(w: &mut World, a: WorkerAction) -> CommandOutcome {
    w.worker_port(WorkerId(1)).unwrap().submit(a)
}
fn tick(w: &mut World) {
    let a = aliquot_demo_action(&w.worker_port(WorkerId(1)).unwrap().observe());
    if let Some(a) = a {
        let r = submit(w, a);
        assert!(matches!(r, CommandOutcome::Accepted { .. }), "{r:?}");
    }
    w.step_tick();
}
fn split(dest: u32, id: u64, n: u32) -> WorkerAction {
    WorkerAction::Bench {
        station_id: StationId(1),
        operation: BenchAction::Aliquot {
            source: SampleId(1),
            portion: PortionId(id),
            destination: SampleId(dest),
            units: n,
        },
    }
}
#[test]
fn split_requires_real_capacity_custody_and_identity() {
    let mut w = scene();
    assert!(matches!(
        submit(&mut w, split(2, 1, 4)),
        CommandOutcome::Rejected { .. }
    ));
    for _ in 0..3 {
        tick(&mut w);
    }
    for bad in [
        split(2, 1, 0),
        split(2, 1, 5),
        split(2, 9, 1),
        split(1, 1, 1),
    ] {
        assert!(matches!(
            submit(&mut w, bad),
            CommandOutcome::Rejected { .. }
        ));
    }
    assert!(w.view().quantities.transfers.is_empty());
}
#[test]
fn interrupted_split_retries_once_and_conserves_units() {
    let mut w = scene();
    for _ in 0..6 {
        tick(&mut w);
    }
    let mut restored = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
    tick(&mut restored);
    assert_eq!(restored.view().quantities.transfers.len(), 2);
    let before = w.view().quantities;
    assert_eq!(
        before
            .containers
            .iter()
            .map(|c| c.units)
            .collect::<Vec<_>>(),
        [6, 4, 0]
    );
    let job_id = w.view().workers[0].active_job_id.unwrap();
    assert!(matches!(
        submit(
            &mut w,
            WorkerAction::Control(WorkerControl::Stop { job_id })
        ),
        CommandOutcome::Cancelled { .. }
    ));
    assert_eq!(w.view().quantities, before);
    for _ in 0..2 {
        tick(&mut w);
    }
    let result = w.view().quantities;
    assert_eq!(
        result
            .containers
            .iter()
            .map(|c| c.units)
            .collect::<Vec<_>>(),
        [2, 4, 4]
    );
    assert_eq!(result.transfers.len(), 2);
    assert_eq!(result.transfers[0].parent, result.transfers[1].parent);
    assert_ne!(result.transfers[0].child, result.transfers[1].child);
}
