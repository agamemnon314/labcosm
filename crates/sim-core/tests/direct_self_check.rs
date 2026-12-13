use serde_json::{Value, json};
use sim_core::{
    Command, CommandOutcome, ExecutionRef, PhysicalAction, PhysicalEventKind, ScenarioDef, SimTick,
    StationId, WorkerId, World,
};

const STATION: StationId = StationId(1);
const OPERATOR: WorkerId = WorkerId(1);

fn init(scene: ScenarioDef, mounted: bool) -> World {
    if mounted {
        World::new(scene).unwrap()
    } else {
        World::new_physical_only(scene.split().0).unwrap()
    }
}

fn start(world: &mut World) {
    start_at(world, OPERATOR, STATION);
}

fn start_at(world: &mut World, operator: WorkerId, station_id: StationId) {
    let action = PhysicalAction::SetupSelfCheck {
        operator,
        station_id,
        setup_ticks: 2,
        auto_ticks: 3,
    };
    let before = world.save_snapshot();
    assert_eq!(world.check_action(&action), Ok(()));
    assert_eq!(before, world.save_snapshot());
    assert!(matches!(
        world.apply_command(Command::SubmitAction { action }),
        CommandOutcome::Accepted { .. }
    ));
}

#[test]
fn direct_self_check_replays_and_resumes_with_and_without_workflow() {
    for scene in [ScenarioDef::s1_default(), ScenarioDef::s2_default()] {
        let mut mounted = init(scene.clone(), true);
        let mut physical = init(scene.clone(), false);
        start(&mut mounted);
        start(&mut physical);
        let mut restored = [mounted.clone(), physical.clone()];
        for _ in 0..10 {
            for (world, resumed) in [&mut mounted, &mut physical].into_iter().zip(&mut restored) {
                *resumed =
                    World::load_snapshot_json(&resumed.save_snapshot_json().unwrap()).unwrap();
                world.step_tick();
                resumed.step_tick();
                assert_eq!(world.save_snapshot(), resumed.save_snapshot());
            }
            assert_eq!(
                mounted.physical_projection(),
                physical.physical_projection()
            );
        }
        let events = mounted.physical_events();
        let [start, end] = events else {
            panic!("unexpected events {events:?}")
        };
        let PhysicalEventKind::ProcessStarted { station, process } = start.kind else {
            panic!("missing process start")
        };
        assert_eq!(station, STATION);
        assert_eq!(end.tick.0, start.tick.0 + 3);
        assert_eq!(
            end.kind,
            PhysicalEventKind::ProcessPhysicallyCompleted { station, process }
        );
        assert!(
            mounted
                .tasks_for_execution(ExecutionRef::Process(process))
                .is_empty()
        );
        let replay = World::replay(scene.clone(), mounted.command_log(), SimTick(10)).unwrap();
        assert_eq!(mounted.save_snapshot(), replay.save_snapshot());
        let replay =
            World::replay_physical(scene.split().0, physical.command_log(), SimTick(10)).unwrap();
        assert_eq!(physical.save_snapshot(), replay.save_snapshot());
    }
}

fn reject(world: &World, tamper: impl FnOnce(&mut Value)) {
    let mut data = serde_json::to_value(world.save_snapshot()).unwrap();
    tamper(&mut data["world"]);
    let snapshot = serde_json::from_value(data).unwrap();
    assert!(World::load_snapshot(snapshot).is_err());
}

#[test]
fn direct_setup_and_process_require_matching_commands_and_physical_receipts() {
    for mounted in [true, false] {
        let mut world = init(ScenarioDef::s1_default(), mounted);
        start(&mut world);
        reject(&world, |w| w["command_log"] = json!([]));
        reject(&world, |w| {
            w["workers"][0]["cur_driver"]["ticks_left_this_toil"] = json!(1)
        });
        reject(&world, |w| {
            w["workers"][0]["cur_job"]["equipment_mode"]["auto_ticks"] = json!(5)
        });
        reject(&world, |w| {
            w["workers"][0]["cur_job"]["lease"]["attention_permille"] = json!(0)
        });
        reject(&world, |w| {
            w["workers"][0]["cur_driver"]["cur_toil_index"] = json!(0)
        });
        reject(&world, |w| {
            w["workers"][0]["cur_driver"]["toils"][1]["target_pos"] = Value::Null
        });
        world.advance_to(SimTick(2)).unwrap();
        assert!(world.process(STATION).is_some());
        reject(&world, |w| w["physical_events"] = json!([]));
        reject(&world, |w| w["physical_events"][0]["tick"] = json!(1));
        reject(&world, |w| {
            let start = w["physical_events"][0].clone();
            w["physical_events"].as_array_mut().unwrap().push(start);
        });
        reject(&world, |w| {
            w["command_log"][0]["command"]["action"]["operator"] = json!(2)
        });
        reject(&world, |w| {
            w["stations"][0]["autonomous_process"]["mode"]["auto_ticks"] = json!(4)
        });
        reject(&world, |w| {
            w["stations"][0]["autonomous_process"]["ticks_remaining"] = json!(1)
        });
        reject(&world, |w| {
            w["stations"][0]["autonomous_process"]["ticks_remaining"] = json!(u64::MAX)
        });
        reject(&world, |w| {
            w["stations"][0]["autonomous_process"]["auto_start_tick"] = json!(u64::MAX)
        });
        reject(&world, |w| {
            w["stations"][0]["autonomous_process"]["walk_ticks"] = json!(u64::MAX)
        });
    }
}

#[test]
fn concurrent_self_checks_require_distinct_setup_jobs() {
    let scene: ScenarioDef =
        serde_json::from_str(include_str!("../../../scenarios/shifts/pair.json")).unwrap();
    for mounted in [true, false] {
        let mut world = init(scene.clone(), mounted);
        start(&mut world);
        start_at(&mut world, WorkerId(2), StationId(2));
        world.advance_to(SimTick(2)).unwrap();
        let first = world.process(STATION).unwrap().setup_job_id;
        let second = world.process(StationId(2)).unwrap().setup_job_id;
        assert_ne!(first, second);
        World::load_snapshot(world.save_snapshot()).unwrap();
        reject(&world, |w| {
            w["stations"][1]["autonomous_process"]["setup_job_id"] = json!(first)
        });
    }
}

#[test]
fn a_completed_self_check_cannot_authorize_the_next_identical_run() {
    for mounted in [true, false] {
        let mut world = init(ScenarioDef::s1_default(), mounted);
        start(&mut world);
        world.advance_to(SimTick(5)).unwrap();
        assert!(world.process(STATION).is_none());
        start(&mut world);
        world.advance_to(SimTick(7)).unwrap();
        assert!(world.process(STATION).is_some());
        World::load_snapshot(world.save_snapshot()).unwrap();
        reject(&world, |w| {
            let commands = w["command_log"].as_array_mut().unwrap();
            assert_eq!(commands.len(), 2);
            commands.pop();
        });
    }
}

#[test]
fn physical_manual_check_uses_the_same_schedule_policy_at_preview_and_commit() {
    use sim_core::{ActionBlock, RejectReason, ShiftSchedule, ShiftWindow};
    let mut scene = ScenarioDef::s1_default();
    scene.worker.shift = Some(ShiftSchedule {
        cycle_ticks: 8,
        on_duty: vec![ShiftWindow {
            start_tick: 4,
            end_tick: 8,
        }],
    });
    let action = PhysicalAction::ManualCheck {
        operator: OPERATOR,
        station_id: STATION,
        duration_ticks: 2,
    };
    for mounted in [false, true] {
        for enforce in [false, true] {
            scene.schedule_policy.enforce_shift_on_physical_actions = enforce;
            let mut world = init(scene.clone(), mounted);
            assert!(!world.view().worker.on_duty);
            let before = world.save_snapshot();
            assert!(matches!(
                world.apply_command(Command::StartManualCheck {
                    worker_id: OPERATOR,
                    station_id: STATION,
                    duration_ticks: Some(2)
                }),
                CommandOutcome::Rejected {
                    reason: RejectReason::WorkerOffShift { .. }
                }
            ));
            assert_eq!(before, world.save_snapshot());
            let preview = world.check_action(&action);
            let outcome = world.apply_command(Command::SubmitAction { action });
            if enforce {
                assert_eq!(preview, Err(ActionBlock::OffShiftPolicy));
                assert!(matches!(
                    outcome,
                    CommandOutcome::Rejected {
                        reason: RejectReason::ActionBlocked {
                            reason: ActionBlock::OffShiftPolicy
                        }
                    }
                ));
                assert_eq!(before, world.save_snapshot());
            } else {
                assert_eq!(preview, Ok(()));
                assert!(matches!(outcome, CommandOutcome::Accepted { .. }));
                world.advance_to(SimTick(2)).unwrap();
                assert_eq!(world.view().completions.len(), 1);
            }
        }
    }
}

#[test]
fn a_workflow_process_cannot_lose_its_binding() {
    let mut world = World::new(ScenarioDef::s1_default()).unwrap();
    world.apply_command(Command::EnqueueAutonomousSelfCheck {
        station_id: STATION,
        setup_ticks: Some(2),
        auto_ticks: Some(3),
        assigned_worker: Some(OPERATOR),
    });
    world.advance_to(SimTick(2)).unwrap();
    let process = world.process(STATION).unwrap();
    assert_eq!(
        world
            .tasks_for_execution(ExecutionRef::Process(process.id))
            .len(),
        1
    );
    World::load_snapshot(world.save_snapshot()).unwrap();
    reject(&world, |w| {
        let bindings = w["workflow_runtime"]["process_bindings"]
            .as_object_mut()
            .unwrap();
        assert_eq!(bindings.len(), 1);
        bindings.clear();
    });
}
