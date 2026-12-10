use serde::Deserialize;
use sim_core::*;
const SC: &str = include_str!("../../../scenarios/demos/s20_facilities.json");
const CMDS: &str = include_str!("../../../scenarios/demos/s20_commands.json");
#[derive(Deserialize)]
struct Input {
    at_tick: u64,
    cmd: Command,
}
fn game(overlay: bool) -> World {
    let sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    if overlay {
        World::new(sc)
    } else {
        World::new_physical_only(sc.split().0)
    }
    .unwrap()
}
fn run_inputs(w: &mut World, inputs: &[Input]) {
    for i in inputs
        .iter()
        .filter(|i| i.at_tick == w.now_tick().0)
        .map(|i| i.cmd.clone())
        .collect::<Vec<_>>()
    {
        let out = w.apply_command(i.clone());
        assert!(
            !matches!(out, CommandOutcome::Rejected { .. }),
            "t{} {i:?} -> {out:?}",
            w.now_tick().0
        );
    }
}
fn restore(w: &World) -> World {
    World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap()
}
#[test]
fn two_rooms_no_orders_training_service_gate_and_exposure() {
    let mut a = game(false);
    let mut b = game(true);
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for t in 0u64..=10 {
        run_inputs(&mut a, &inputs);
        run_inputs(&mut b, &inputs);
        assert_eq!(a.physical_projection(), b.physical_projection(), "t{t}");
        let v = a.view();
        let cap = &v.room_capabilities[0];
        let sensor = &v.samples[1];
        let gate = a.airlocks()[0].gates.unwrap();
        assert_eq!(cap.room, RoomId(1));
        assert_eq!(cap.doors, vec![DoorId(1)]);
        assert!(!cap.supplied);
        assert_eq!(cap.reserve_left, 2u16.saturating_sub(t as u16));
        assert_eq!(sensor.ambient_exposure_ticks, t.saturating_sub(2) as u32);
        assert_eq!(sensor.thermally_compromised, t >= 4);
        match t {
            0 => assert_eq!(gate.phase, GatePhase::Entering),
            1 | 2 => assert_eq!(gate.phase, GatePhase::Dwelling),
            3 | 4 => assert_eq!(gate.phase, GatePhase::ExitBlocked),
            5 => assert_eq!(gate.phase, GatePhase::Exiting),
            _ => {}
        }
        if t == 4 {
            assert!(
                v.station
                    .action_refusals
                    .iter()
                    .any(|(id, phase, _)| *id == WorkerId(1) && *phase == ActionPhase::Start)
            );
        }
        if t == 4 || t == 6 {
            assert_eq!(a.process(StationId(1)).unwrap().ticks_remaining, 2);
            b = restore(&b);
        }
        if t == 3 {
            a = restore(&a);
        }
        if t >= 8 {
            assert!(!v.samples[0].completed_stations.is_empty());
            assert!(v.station.service.job.is_none());
        }
        if t < 10 {
            a.step_tick();
            b.step_tick();
        }
    }
    assert!(a.view().tasks.is_empty());
    assert_eq!(
        a.physical_events()
            .iter()
            .filter(|e| matches!(
                e.kind,
                PhysicalEventKind::SampleCompromisedAtRest {
                    sample: SampleId(2),
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(
        a.physical_events()
            .iter()
            .filter(|e| matches!(e.kind, PhysicalEventKind::EquipmentServiced { .. }))
            .count(),
        1
    );
}

#[test]
fn opposing_requests_use_physical_passing_bay_and_restore_fifo() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    let d = sc.doors[0].interlock.as_mut().unwrap();
    d.bay_a = None;
    d.bay_b = None;
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    for (id, x) in [(6, 3), (5, 7)] {
        let out = w.apply_command(Command::SubmitAction {
            action: PhysicalAction::MoveWorker {
                worker_id: WorkerId(id),
                destination: GridPos { x, y: 3 },
            },
        });
        assert!(matches!(out, CommandOutcome::Accepted { .. }));
    }
    w.step_tick();
    let spot = |w: &World, id| {
        w.view()
            .workers
            .iter()
            .find(|v| v.id == WorkerId(id))
            .unwrap()
            .pos
    };
    assert_eq!(spot(&w, 5), GridPos { x: 5, y: 3 });
    assert_eq!(spot(&w, 6), GridPos { x: 6, y: 2 });
    let mut w = restore(&w);
    for _ in 0..16 {
        assert!(w.airlocks()[0].occupants.len() <= 1);
        w.step_tick();
    }
    assert_eq!(spot(&w, 5), GridPos { x: 7, y: 3 });
    assert_eq!(spot(&w, 6), GridPos { x: 3, y: 3 });
}

#[test]
fn cancelled_repair_keeps_the_chamber_and_spends_one_spare_per_generation() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.station.equipment.service.as_mut().unwrap().spare = Some(ReagentId(1));
    sc.reagent=Some(serde_json::from_value(serde_json::json!({"name":"reserve", "stock_pos":{"x":3,"y":4},"interaction_pos":{"x":3,"y":3},"initial_stock":1})).unwrap());
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for _ in 0..4 {
        run_inputs(&mut w, &inputs);
        w.step_tick();
    }
    let id = w.process(StationId(1)).unwrap().id;
    let repair = Command::SubmitAction {
        action: PhysicalAction::Maintain {
            station_id: StationId(1),
            operator: WorkerId(7),
            generation: 0,
        },
    };
    let CommandOutcome::Accepted { job_id, .. } = w.apply_command(repair.clone()) else {
        panic!("service not admitted")
    };
    w.step_tick();
    w.apply_command(Command::CancelJob { job_id });
    let mut w = restore(&w);
    assert!(w.view().station.service.fault);
    assert!(w.view().station.service.spare_committed);
    assert_eq!(w.process(StationId(1)).unwrap().id, id);
    assert!(matches!(
        w.apply_command(repair),
        CommandOutcome::Accepted { .. }
    ));
    w.step_tick();
    w.step_tick();
    assert_eq!(w.view().station.service.generation, 1);
}

#[test]
fn independent_container_and_local_observation_survive_an_outage() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.samples[1].container_protection = Some(sc.samples[1].storage_condition);
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for _ in 0..6 {
        run_inputs(&mut w, &inputs);
        w.step_tick();
    }
    let w = restore(&w);
    let v = w.view();
    assert_eq!(v.samples[1].ambient_exposure_ticks, 0);
    assert!(!v.samples[1].thermally_compromised);
    assert!(matches!(
        v.samples[1].protection,
        Some((ProtectionSource::Container, _))
    ));
    let west = w.observe_worker(WorkerId(1)).unwrap();
    assert!(west.equipment.contains(&StationId(1)));
    assert!(!west.equipment.contains(&StationId(3)));
    assert!(w.observe_worker(WorkerId(99)).is_none());
    assert_eq!(
        w.observe_credential(WorkerId(1), StationId(3), ActionPhase::Start),
        Err(ActionBlock::WrongPosition)
    );
}
#[test]
fn typed_station_refuses_unversioned_solo_manual_check() {
    use std::num::{NonZeroU32, NonZeroU64};
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.station.equipment.operation = Some(OperationDef::Check {
        version: NonZeroU32::MIN,
        witness_skill: SkillMask::default(),
        duration: NonZeroU64::MIN,
    });
    let mut w = World::new(sc).unwrap();
    let before = w.physical_projection();
    let out = w.apply_command(Command::StartManualCheck {
        station_id: StationId(1),
        worker_id: WorkerId(1),
        duration_ticks: Some(1),
    });
    assert!(matches!(
        out,
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked {
                reason: ActionBlock::ModeUnavailable
            }
        }
    ));
    let diagnosis = w.diagnose_action(PhysicalAction::DefinedCheck {
        station_id: StationId(1),
        version: 2,
        operator: WorkerId(7),
        witness: WorkerId(1),
    });
    assert_eq!(diagnosis.phase, ActionPhase::Start);
    assert_eq!(diagnosis.refusal, Some(ActionBlock::ModeUnavailable));
    assert_eq!(w.physical_projection(), before);
}

#[test]
fn airlock_holds_passenger_through_loss_of_power_and_job_cancellation() {
    let mut w = game(false);
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    run_inputs(&mut w, &inputs);
    w.step_tick();
    let id = w
        .view()
        .workers
        .iter()
        .find(|v| v.id == WorkerId(5))
        .unwrap()
        .active_job_id
        .unwrap();
    let station = StationId(3);
    let power = |available| Command::ApplyIntervention {
        intervention: WorldIntervention::SetStationSupply {
            station_id: station,
            available,
        },
    };
    w.apply_command(power(false));
    let before = w.airlocks()[0].occupants.clone();
    w.apply_command(Command::CancelJob { job_id: id });
    let mut w = restore(&w);
    for _ in 0..3 {
        w.step_tick();
        let a = &w.airlocks()[0];
        assert_eq!(a.gates.unwrap().phase, GatePhase::NoSupply);
        assert_eq!(a.occupants, before);
    }
    w.apply_command(power(true));
    w.apply_command(Command::SubmitAction {
        action: PhysicalAction::MoveWorker {
            worker_id: WorkerId(6),
            destination: GridPos { x: 6, y: 4 },
        },
    });
    for _ in 0..7 {
        w.step_tick();
    }
    assert!(w.airlocks()[0].occupants.is_empty());
    let v = w.view();
    let w5 = v.workers.iter().find(|v| v.id == WorkerId(5)).unwrap();
    assert_eq!(w5.pos, GridPos { x: 4, y: 3 });
    assert!(w5.active_job_id.is_none());
}

#[test]
fn repeated_facility_shifts_have_bounded_population_and_deterministic_event_count() {
    let start = std::time::Instant::now();
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    let mut peak = 0;
    for i in 0..32 {
        let mut w = game(i % 2 == 0);
        for t in 0..64 {
            run_inputs(&mut w, &inputs);
            w.step_tick();
            if t == 5 {
                w = restore(&w);
            }
        }
        let v = w.view();
        assert_eq!(
            (v.workers.len(), v.stations.len(), v.samples.len()),
            (7, 4, 2)
        );
        if i > 0 {
            assert_eq!(peak, w.physical_events().len());
        }
        peak = w.physical_events().len();
    }
    eprintln!(
        "32 x 64 ticks, 7 workers + 4 stations + 2 samples per world, peak events={peak}, elapsed={:?}",
        start.elapsed()
    );
}

fn transfer_across_gate(clear_at: u64) -> (u64, u32) {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.storage_slots[1].interaction_pos = GridPos { x: 4, y: 3 };
    let mut destination = sc.storage_slots[1].clone();
    destination.id = StorageSlotId(3);
    destination.pos = GridPos { x: 7, y: 4 };
    destination.interaction_pos = GridPos { x: 7, y: 3 };
    destination.room_supplied = false;
    destination.storage_condition = StorageCondition::Cold4C;
    sc.storage_slots.push(destination);
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let worker_id = WorkerId(5);
    let sample_id = SampleId(2);
    let issue = |w: &mut World, action| {
        assert!(!matches!(
            w.apply_command(Command::SubmitAction { action }),
            CommandOutcome::Rejected { .. }
        ))
    };
    issue(
        &mut w,
        PhysicalAction::PickupSample {
            worker_id,
            sample_id,
            slot_id: StorageSlotId(2),
        },
    );
    for t in 0..20 {
        if t == clear_at {
            issue(
                &mut w,
                PhysicalAction::MoveWorker {
                    worker_id: WorkerId(6),
                    destination: GridPos { x: 6, y: 4 },
                },
            );
        }
        if t == 1 {
            issue(
                &mut w,
                PhysicalAction::MoveWorker {
                    worker_id,
                    destination: GridPos { x: 7, y: 3 },
                },
            );
        }
        let before = w.view();
        let worker = before.workers.iter().find(|v| v.id == worker_id).unwrap();
        if t >= 2 && !worker.busy && worker.pos == (GridPos { x: 7, y: 3 }) {
            issue(
                &mut w,
                PhysicalAction::PlaceSample {
                    worker_id,
                    sample_id,
                    slot_id: StorageSlotId(3),
                },
            );
        }
        w.step_tick();
        if t == 4 {
            w = restore(&w);
        }
        let v = w.view();
        let sample = &v.samples[1];
        if sample.location
            == (SampleLocation::StorageSlot {
                slot_id: StorageSlotId(3),
            })
        {
            let exposure = sample.ambient_exposure_ticks;
            w.step_tick();
            assert_eq!(w.view().samples[1].ambient_exposure_ticks, exposure);
            return (t + 1, exposure);
        }
    }
    panic!("delivery did not finish")
}
#[test]
fn obstructed_gate_delays_real_material_handoff_and_increases_exposure() {
    let clear = transfer_across_gate(0);
    let blocked = transfer_across_gate(8);
    eprintln!("clear {clear:?}, obstructed {blocked:?}");
    assert_eq!((clear, blocked), ((7, 5), (12, 10)));
    assert_eq!(blocked.0 - clear.0, u64::from(blocked.1 - clear.1));
}

#[test]
fn queued_third_walker_does_not_capture_the_head_waiters_threshold() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    let mut third = sc
        .extra_workers
        .iter()
        .find(|w| w.id == WorkerId(6))
        .unwrap()
        .clone();
    third.id = WorkerId(8);
    third.pos = GridPos { x: 7, y: 4 };
    sc.extra_workers.push(third);
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let walk = |w: &mut World, id, x, y| {
        assert!(matches!(
            w.apply_command(Command::SubmitAction {
                action: PhysicalAction::MoveWorker {
                    worker_id: WorkerId(id),
                    destination: GridPos { x, y }
                }
            }),
            CommandOutcome::Accepted { .. }
        ));
    };
    walk(&mut w, 5, 7, 3);
    walk(&mut w, 6, 3, 3);
    w.step_tick();
    walk(&mut w, 8, 3, 3);
    for _ in 0..20 {
        let a = w.airlocks()[0].gates.unwrap();
        assert_eq!(w.view().doors[0].is_open, a.open_side.is_some());
        w.step_tick();
    }
    for (id, x) in [(5, 7), (6, 3), (8, 3)] {
        let v = w.view();
        let p = v.workers.iter().find(|p| p.id == WorkerId(id)).unwrap();
        assert_eq!(p.pos, GridPos { x, y: 3 });
        assert!(!p.busy);
    }
}
#[test]
fn unpowered_room_and_independent_slot_have_distinct_conditions_after_restore() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    for sample in &mut sc.samples {
        sample.max_ambient_exposure_ticks = Some(2);
    }
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let cmd = Command::ApplyIntervention {
        intervention: WorldIntervention::SetStationSupply {
            station_id: StationId(4),
            available: false,
        },
    };
    w.apply_command(cmd);
    w.advance_to(SimTick(2)).unwrap();
    let mut w = restore(&w);
    w.advance_to(SimTick(5)).unwrap();
    let v = w.view();
    assert_eq!(v.samples[0].ambient_exposure_ticks, 0);
    assert_eq!(v.samples[1].ambient_exposure_ticks, 3);
    assert_eq!(v.samples[0].protection.unwrap().0, ProtectionSource::Slot);
    assert_eq!(
        v.samples[1].protection.unwrap().0,
        ProtectionSource::Ambient
    );
}
#[test]
fn repair_cannot_consume_stock_at_a_distant_counter() {
    let mut sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    sc.station.equipment.service.as_mut().unwrap().spare = Some(ReagentId(1));
    sc.reagent=Some(serde_json::from_value(serde_json::json!({"name":"stock","stock_pos":{"x":0,"y":2},"interaction_pos":{"x":0,"y":3},"initial_stock":1})).unwrap());
    let mut w = World::new_physical_only(sc.split().0).unwrap();
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for _ in 0..4 {
        run_inputs(&mut w, &inputs);
        w.step_tick();
    }
    let a = PhysicalAction::Maintain {
        operator: WorkerId(7),
        station_id: StationId(1),
        generation: 0,
    };
    let before = w.physical_projection();
    assert_eq!(w.check_action(&a), Err(ActionBlock::WrongPosition));
    assert!(matches!(
        w.apply_command(Command::SubmitAction { action: a }),
        CommandOutcome::Rejected { .. }
    ));
    assert_eq!(before, w.physical_projection());
}

#[test]
fn same_facility_shift_with_an_actual_dispatched_sample_order_matches_direct_execution() {
    let mut direct = game(false);
    let mut empty = game(true);
    let mut orders = game(true);
    let graph:TaskGraphDef=serde_json::from_value(serde_json::json!({"nodes":[{"node_kind":"atomic","id":1,"name":"Return after cycle","auto_claim":true,"assigned_worker":1,"spec":{"facility":{"target":{"kind":"station","station_id":1}},"personnel":{"worker_count":1,"required_skills":0},"material":{"sample_flow":{"kind":"single","sample_id":1}},"time":{"work_ticks":1,"auto_ticks":4,"unload_ticks":1},"cost":{}}}],"edges":[]})).unwrap();
    assert!(matches!(
        orders.apply_command(Command::EnqueueTaskGraph { graph }),
        CommandOutcome::TaskGraphEnqueued { .. }
    ));
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for t in 0..=11 {
        for input in inputs.iter().filter(|x| x.at_tick == t) {
            let generated = matches!(
                input.cmd,
                Command::LoadSelection { .. }
                    | Command::SubmitAction {
                        action: PhysicalAction::PickupSample { .. }
                    }
            );
            for (w, is_order) in [
                (&mut direct, false),
                (&mut empty, false),
                (&mut orders, true),
            ] {
                if !is_order || !generated {
                    let out = w.apply_command(input.cmd.clone());
                    assert!(
                        !matches!(out, CommandOutcome::Rejected { .. }),
                        "t{t}: {out:?}"
                    );
                }
            }
        }
        for w in [&mut direct, &mut empty] {
            let worker_id = WorkerId(1);
            let station_id = StationId(1);
            let sample_id = SampleId(1);
            let action = match t {
                8 => Some(PhysicalAction::TakeFromRun {
                    worker_id,
                    station_id,
                    sample_id,
                    process_id: w.sample_process(sample_id).unwrap(),
                }),
                9 => Some(PhysicalAction::PlaceSample {
                    worker_id,
                    sample_id,
                    slot_id: StorageSlotId(1),
                }),
                _ => None,
            };
            if let Some(action) = action {
                assert!(matches!(
                    w.apply_command(Command::SubmitAction { action }),
                    CommandOutcome::Accepted { .. }
                ));
            }
        }
        assert_eq!(
            direct.physical_projection(),
            empty.physical_projection(),
            "empty t{t}"
        );
        assert_eq!(
            direct.physical_projection(),
            orders.physical_projection(),
            "order t{t}"
        );
        if t == 4 {
            orders = restore(&orders);
        }
        for w in [&mut direct, &mut empty, &mut orders] {
            w.step_tick();
        }
    }
    assert!(
        orders
            .view()
            .completions
            .iter()
            .any(|c| c.task_id == Some(TaskId(1)))
    );
    assert!(
        orders
            .view()
            .tasks
            .iter()
            .any(|t| t.id == TaskId(1) && matches!(t.status, TaskStatus::Completed { .. }))
    );
}
