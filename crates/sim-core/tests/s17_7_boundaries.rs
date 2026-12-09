use PhysicalAction::*;
use sim_core::*;

fn paired() -> ScenarioDef {
    let mut sc = ScenarioDef::s17_physical();
    sc.extra_workers = vec![WorkerDef {
        id: WorkerId(2),
        name: "W2".into(),
        ..sc.worker.clone()
    }];
    sc.storage_slots.push(StorageSlotDef {
        id: StorageSlotId(2),
        name: "Backup".into(),
        pos: GridPos { x: 0, y: 3 },
        ..sc.storage_slots[0].clone()
    });
    sc.samples.push(SampleDef {
        id: SampleId(2),
        name: "S2".into(),
        home_slot: StorageSlotId(2),
        ..sc.samples[0].clone()
    });
    sc
}
fn issue(w: &mut World, action: PhysicalAction) {
    let result = w.apply_command(Command::SubmitAction { action });
    assert!(
        matches!(result, CommandOutcome::Accepted { .. }),
        "{result:?}"
    );
}
#[test]
fn legacy_unload_with_an_occupied_home_slot_holds_its_sample_instead_of_overwriting() {
    occupied_return(false);
}

#[test]
fn timed_return_blocked_after_completion_does_not_cancel_the_order() {
    occupied_return(true);
}

fn occupied_return(timed: bool) {
    let mut sc = paired();
    sc.samples[0].max_ambient_exposure_ticks = Some(40);
    if !timed {
        sc.station.physical_mode = None;
    }
    let mut w = World::new(sc).unwrap();
    issue(
        &mut w,
        PickupSample {
            worker_id: WorkerId(2),
            sample_id: SampleId(2),
            slot_id: StorageSlotId(2),
        },
    );
    let request = w.apply_command(Command::EnqueueSampleProcess {
        station_id: StationId(1),
        sample_id: SampleId(1),
        load_ticks: Some(2),
        auto_ticks: Some(3),
        unload_ticks: Some(1),
        reagent_cost: 0,
        assigned_worker: Some(WorkerId(1)),
        followup: None,
    });
    assert!(matches!(request, CommandOutcome::TaskEnqueued { .. }));
    w.step_tick();
    issue(
        &mut w,
        PlaceSample {
            worker_id: WorkerId(2),
            sample_id: SampleId(2),
            slot_id: StorageSlotId(1),
        },
    );
    w.advance_to(SimTick(14)).unwrap();
    let held = w.recovery_hold(WorkerId(1)).expect("blocked return");
    assert_eq!(held.sample, SampleId(1));
    assert_eq!(w.view().storage_slots[0].occupant, Some(SampleId(2)));
    let mut restored = World::load_snapshot(w.save_snapshot()).unwrap();
    issue(
        &mut restored,
        PlaceSample {
            worker_id: WorkerId(1),
            sample_id: SampleId(1),
            slot_id: StorageSlotId(2),
        },
    );
    restored.advance_to(SimTick(20)).unwrap();
    assert_eq!(restored.view().storage_slots[1].occupant, Some(SampleId(1)));
    restored.validate_invariants().unwrap();
    assert!(matches!(
        restored.view().task_graph.nodes[0],
        TaskNodeView::Atomic {
            status: TaskStatus::Completed { .. },
            ..
        }
    ));
}

#[test]
fn both_constructors_reject_two_initial_occupants_of_one_slot() {
    let mut sc = paired();
    sc.samples[1].home_slot = StorageSlotId(1);
    assert!(World::new(sc.clone()).is_err());
    assert!(World::new_physical_only(sc.split().0).is_err());
}

#[test]
fn direct_interruption_without_an_order_waits_for_a_place_and_allows_redirection() {
    let mut w = World::new_physical_only(paired().split().0).unwrap();
    for n in [1, 2] {
        issue(
            &mut w,
            PickupSample {
                worker_id: WorkerId(n),
                sample_id: SampleId(n),
                slot_id: StorageSlotId(n),
            },
        );
    }
    w.step_tick();
    issue(
        &mut w,
        MoveWorker {
            worker_id: WorkerId(1),
            destination: GridPos { x: 3, y: 3 },
        },
    );
    issue(
        &mut w,
        PlaceSample {
            worker_id: WorkerId(2),
            sample_id: SampleId(2),
            slot_id: StorageSlotId(1),
        },
    );
    w.step_tick();
    let job_id = w.view().worker.active_job_id.unwrap();
    w.apply_command(Command::CancelJob { job_id });
    assert!(w.recovery_hold(WorkerId(1)).is_some());
    let mut w = World::load_snapshot(w.save_snapshot()).unwrap();
    issue(
        &mut w,
        PlaceSample {
            worker_id: WorkerId(1),
            sample_id: SampleId(1),
            slot_id: StorageSlotId(2),
        },
    );
    w.advance_to(SimTick(5)).unwrap();
    assert_eq!(w.view().storage_slots[1].occupant, Some(SampleId(1)));
    assert!(!w.has_workflow());
    w.validate_invariants().unwrap();
}

#[test]
fn timed_station_with_a_reagent_preserves_pickup_start_and_return_boundaries() {
    let mut sc = ScenarioDef::s17_physical();
    sc.reagents.push(TypedReagentSupplyDef {
        id: ReagentId(1),
        name: "R".into(),
        stock_pos: GridPos { x: 1, y: 4 },
        interaction_pos: sc.worker.pos,
        initial_stock: 2,
        ..Default::default()
    });
    let mut w = World::new(sc).unwrap();
    let outcome = w.apply_command(Command::EnqueueSampleProcess {
        station_id: StationId(1),
        sample_id: SampleId(1),
        load_ticks: Some(10),
        auto_ticks: Some(8),
        unload_ticks: Some(5),
        reagent_cost: 1,
        assigned_worker: Some(WorkerId(1)),
        followup: None,
    });
    assert!(matches!(outcome, CommandOutcome::TaskEnqueued { .. }));
    assert_eq!(w.view().storage_slots[0].occupant, Some(SampleId(1)));
    w.step_tick();
    assert_eq!(w.view().worker.carried_sample, Some(SampleId(1)));
    w.advance_to(SimTick(5)).unwrap();
    let p = w.process(StationId(1)).unwrap();
    assert_eq!((p.stage, p.ticks_remaining), (ProcessStage::Running, 3));
    w.advance_to(SimTick(12)).unwrap();
    assert_eq!(w.view().storage_slots[0].occupant, Some(SampleId(1)));
    let v = w.view();
    let c = &v.completions[0];
    assert_eq!((c.walk_ticks, c.duration_ticks, c.auto_ticks), (4, 5, 3));
    w.validate_invariants().unwrap();
}
