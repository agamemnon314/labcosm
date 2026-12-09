use super::*;

#[test]
fn withdrawing_first_loaded_member_preserves_second_members_original_address() {
    let mut sc = rig();
    sc.station.physical_mode.as_mut().unwrap().start_trigger = StartTrigger::ExplicitStart;
    sc.station.equipment.legacy_device_commands = false;
    let mut w = carry(sc, 2);
    submit(&mut w, load());
    w.advance_to(SimTick(4)).unwrap();
    let p = w.sample_process(S).unwrap();
    assert!(
        w.check_action(&StartBatchRun {
            station_id: E,
            process_id: p
        })
        .is_err()
    );
    assert!(w.check_action(&unload()).is_err());
    submit(
        &mut w,
        TakeFromRun {
            worker_id: W,
            sample_id: S,
            station_id: E,
            process_id: p,
        },
    );
    w.step_tick();
    let mut w = restore(&w);
    assert_eq!(w.view().station.active_batch.unwrap().member_ordinal(0), 1);
    submit(
        &mut w,
        StartRun {
            station_id: E,
            process_id: p,
            operator: W,
            remote: false,
        },
    );
    w.advance_to(SimTick(8)).unwrap();
    assert!(w.physical_events().iter().any(|e|matches!(e.kind,PhysicalEventKind::BatchMemberCompleted{member:1,sample:Some(SampleId(2)),process,..} if process==p)));
}

#[test]
fn serial_item_available_in_chamber_while_next_member_is_still_running() {
    let mut sc = rig();
    sc.station.batch_spec.mode = BatchProcessMode::SerialBatch {
        availability: AvailabilityMode::ItemAvailability,
    };
    sc.station.batch_spec.max_cycles_before_cip = 0;
    sc.station
        .physical_mode
        .as_mut()
        .unwrap()
        .completion_disposition = CompletionDisposition::HoldInChamber;
    let mut w = carry(sc, 2);
    submit(&mut w, load());
    w.advance_to(SimTick(7)).unwrap();
    let id = w.sample_process(S).unwrap();
    assert_eq!(w.view().station.active_batch.unwrap().ticks_remaining, 3);
    let mut w = restore(&w);
    submit(
        &mut w,
        TakeFromRun {
            worker_id: W,
            station_id: E,
            sample_id: S,
            process_id: id,
        },
    );
    w.step_tick();
    assert_eq!(w.view().worker.carried_samples, vec![S]);
    w.advance_to(SimTick(10)).unwrap();
    assert!(w.physical_events().iter().any(|e| matches!(
        e.kind,
        PhysicalEventKind::BatchMemberCompleted { member: 1, .. }
    )));
}
