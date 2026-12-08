use sim_core::{
    Command, CommandOutcome, GridPos, ReagentLedger, RejectReason, SampleId, SampleLocation,
    ScenarioDef, SimTick, StationId, StorageSlotId, TaskBlockReason, TaskId, TaskStatus, World,
};

fn assert_conservation(world: &World) {
    let r = world.view().reagent.expect("reagent ledger must exist");
    assert_eq!(
        r.total_received,
        r.in_stock + r.carried_unconsumed + r.total_consumed,
        "reagent conservation violated: {r:?}"
    );
    assert!(r.in_stock >= r.reserved_in_stock);
    assert_eq!(r.reservable, r.in_stock - r.reserved_in_stock);
}

#[test]
fn s9_01_two_reagents_complete_two_tasks_and_block_third_with_conservation_every_tick() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s9_reagent_consumables.json"
    ))
    .expect("s9 scenario json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s9_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    for _ in 0..45 {
        assert_conservation(&world);
        world.step_tick();
    }
    assert_conservation(&world);

    let v = world.view();
    assert_eq!(v.completed_count, 2);
    let r = v.reagent.unwrap();
    assert_eq!(r.total_received, 2);
    assert_eq!(r.total_consumed, 2);
    assert_eq!(r.in_stock, 0);
    assert_eq!(r.carried_unconsumed, 0);
    assert_eq!(r.reserved_in_stock, 0);

    assert!(matches!(v.tasks[2].status, TaskStatus::Pending));
    assert!(v.task_blocks.iter().any(|b| {
        b.task_id == TaskId(3)
            && matches!(
                b.reason,
                TaskBlockReason::MissingReagent {
                    required: 1,
                    reservable: 0
                }
            )
    }));
}

#[test]
fn s9_02_restock_immediately_unblocks_waiting_task_and_completes_third() {
    let mut world = World::new(ScenarioDef::s9_default()).unwrap();
    world.advance_to(SimTick(40)).unwrap();
    assert_eq!(world.view().completed_count, 2);
    assert!(matches!(world.view().tasks[2].status, TaskStatus::Pending));

    let bad = world.apply_command(Command::RestockReagent { amount: 0 });
    assert!(matches!(
        bad,
        CommandOutcome::Rejected {
            reason: RejectReason::InvalidAmount { amount: 0 }
        }
    ));

    let ok = world.apply_command(Command::RestockReagent { amount: 1 });
    assert!(matches!(
        ok,
        CommandOutcome::ReagentRestocked {
            amount: 1,
            in_stock: 1,
            ..
        }
    ));
    assert_conservation(&world);

    for _ in 0..40 {
        assert_conservation(&world);
        world.step_tick();
    }
    let v = world.view();
    assert_eq!(v.completed_count, 3);
    let r = v.reagent.unwrap();
    assert_eq!(r.total_received, 3);
    assert_eq!(r.total_consumed, 3);
    assert_eq!(r.in_stock, 0);
    assert_eq!(
        v.samples[2].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(3)
        }
    );
}

#[test]
fn s9_03_cancel_before_load_refunds_reagent_so_blocked_task_can_succeed() {
    let mut s = ScenarioDef::s9_default();
    s.reagent.as_mut().unwrap().initial_stock = 1;
    s.initial_tasks.truncate(2);

    let mut world = World::new(s).unwrap();
    world.advance_to(SimTick(1)).unwrap();
    let mid = world.view();
    let r_mid = mid.reagent.unwrap();
    assert_eq!(r_mid.total_consumed, 0);
    assert_eq!(r_mid.carried_unconsumed, 1);

    let cancel = world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    assert!(matches!(cancel, CommandOutcome::CancelRequested { .. }));

    for _ in 0..40 {
        assert_conservation(&world);
        world.step_tick();
    }
    let end = world.view();
    assert!(matches!(end.tasks[0].status, TaskStatus::Cancelled { .. }));
    assert!(matches!(end.tasks[1].status, TaskStatus::Completed { .. }));
    assert_eq!(end.completed_count, 1);
    let r_end = end.reagent.unwrap();
    assert_eq!(r_end.total_received, 1);
    assert_eq!(r_end.total_consumed, 1);
    assert_eq!(r_end.in_stock, 0);
}

#[test]
fn s9_04_cancel_after_load_does_not_refund_consumed_reagent() {
    let mut s = ScenarioDef::s9_default();
    s.reagent.as_mut().unwrap().initial_stock = 1;
    s.initial_tasks.truncate(2);

    let mut world = World::new(s).unwrap();
    for _ in 0..20 {
        assert_conservation(&world);
        if world.view().samples[0].location
            == (SampleLocation::InsideStation {
                station_id: StationId(1),
            })
        {
            break;
        }
        world.step_tick();
    }
    assert_eq!(
        world.view().samples[0].location,
        SampleLocation::InsideStation {
            station_id: StationId(1)
        }
    );
    assert_eq!(world.view().reagent.unwrap().total_consumed, 1);

    world.apply_command(Command::CancelTask { task_id: TaskId(1) });
    for _ in 0..35 {
        assert_conservation(&world);
        world.step_tick();
    }
    let v = world.view();
    assert!(matches!(v.tasks[0].status, TaskStatus::Cancelled { .. }));
    assert!(matches!(v.tasks[1].status, TaskStatus::Pending));
    assert!(v.task_blocks.iter().any(|b| {
        b.task_id == TaskId(2)
            && matches!(
                b.reason,
                TaskBlockReason::MissingReagent {
                    required: 1,
                    reservable: 0
                }
            )
    }));
    let r = v.reagent.unwrap();
    assert_eq!(r.total_consumed, 1);
    assert_eq!(r.in_stock, 0);
    assert_eq!(
        v.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        v.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert_ne!(SampleId(1), SampleId(2));
}

#[test]
fn s9_05_reagent_ledger_checked_arithmetic_rejects_overflow_and_conserves_every_tick() {
    let mut ledger = ReagentLedger {
        id: Default::default(),
        name: "Buffer".to_owned(),
        stock_pos: GridPos { x: 0, y: 0 },
        interaction_pos: GridPos { x: 0, y: 1 },
        total_received: u32::MAX,
        total_produced: 0,
        in_stock: u32::MAX,
        reserved_in_stock: 0,
        carried_unconsumed: 1,
        total_consumed: 0,
        unit_cost_milli: 0,
        container: Default::default(),
        storage_condition: Default::default(),
    };
    assert!(
        ledger.check_conservation().is_err(),
        "overflowing conservation sum must return Err rather than saturating to u32::MAX"
    );
    assert!(
        ledger.try_restock(1).is_err(),
        "restock overflow must return Err atomically"
    );
    assert_eq!(ledger.total_received, u32::MAX);

    let mut world = World::new(ScenarioDef::s9_default()).unwrap();
    let before = world.clone();
    let rejected = world.apply_command(Command::RestockReagent { amount: u32::MAX });
    assert!(matches!(
        rejected,
        CommandOutcome::Rejected {
            reason: RejectReason::InvalidAmount { amount: u32::MAX }
        }
    ));
    assert_eq!(world, before);

    for _ in 0..45 {
        world.step_tick();
        world.validate_invariants().unwrap();
        assert_conservation(&world);
    }
}
