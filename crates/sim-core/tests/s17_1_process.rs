use PhysicalAction::*;
use sim_core::*;

const W: WorkerId = WorkerId(1);
const C: StorageSlotId = StorageSlotId(1);
const S: SampleId = SampleId(1);
const E: StationId = StationId(1);
const P: ProcessId = ProcessId(1);

fn pickup(worker_id: WorkerId) -> PhysicalAction {
    PickupSample {
        worker_id,
        sample_id: S,
        slot_id: C,
    }
}

fn action(t: u64) -> Option<PhysicalAction> {
    Some(match t {
        0 => pickup(W),
        1 | 9 => MoveWorker {
            worker_id: W,
            destination: GridPos {
                x: if t == 1 { 3 } else { 1 },
                y: 3,
            },
        },
        3 => LoadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
        5 => StartProcess {
            station_id: E,
            process_id: P,
        },
        8 => UnloadChamber {
            worker_id: W,
            sample_id: S,
            station_id: E,
        },
        11 => PlaceSample {
            worker_id: W,
            sample_id: S,
            slot_id: C,
        },
        _ => return None,
    })
}

fn submit(world: &mut World, action: PhysicalAction) -> Option<JobId> {
    let snapshot = world.save_snapshot();
    assert_eq!(world.check_action(&action), Ok(()));
    assert_eq!(world.save_snapshot(), snapshot);
    let result = world.apply_command(Command::SubmitAction { action });
    world.validate_invariants().unwrap();
    match result {
        CommandOutcome::Accepted {
            job_id,
            expected_end_tick,
            ..
        } => {
            assert!(expected_end_tick > world.now_tick());
            Some(job_id)
        }
        CommandOutcome::ProcessStarted { process_id: P } => None,
        other => panic!("{action:?} rejected: {other:?}"),
    }
}

fn step(world: &mut World) {
    if let Some(a) = action(world.now_tick().0) {
        submit(world, a);
    }
    world.step_tick();
    world.validate_invariants().unwrap();
}

fn until(t: u64) -> World {
    let mut world = World::new(ScenarioDef::s17_physical()).unwrap();
    for _ in 0..t {
        step(&mut world);
    }
    world
}

fn assert_rejected(w: &mut World, action: PhysicalAction, expected: ActionBlock) {
    let before = w.save_snapshot();
    assert_eq!(w.check_action(&action), Err(expected));
    assert_eq!(
        w.apply_command(Command::SubmitAction { action }),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked { reason: expected }
        }
    );
    assert_eq!(before, w.save_snapshot());
}

#[test]
fn no_orders_twelve_ticks_and_exact_mid_run_restore() {
    let mut w = until(0);
    let mut restored: Option<World> = None;
    for (t, exposure) in [0, 1, 2, 3, 4, 4, 4, 4, 4, 5, 6, 7].into_iter().enumerate() {
        step(&mut w);
        if let Some(r) = restored.as_mut() {
            step(r);
            assert_eq!(r.save_snapshot(), w.save_snapshot());
        }
        let v = w.view();
        let tick = t + 1;
        assert_eq!(v.now_tick, SimTick(tick as u64));
        assert!(v.tasks.is_empty());
        assert_eq!(v.samples[0].ambient_exposure_ticks, exposure, "t={tick}");
        assert_eq!(
            v.samples[0].location,
            match tick {
                5..=8 => SampleLocation::InsideStation { station_id: E },
                12 => SampleLocation::StorageSlot { slot_id: C },
                _ => SampleLocation::CarriedBy { worker_id: W },
            }
        );
        match tick {
            1 => assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(JobId(1)))),
            5..=8 => {
                let run = w.process(E).unwrap();
                assert_eq!(run.id, P);
                assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
                assert!(!v.workers[0].busy);
                assert_eq!(
                    run.stage,
                    match tick {
                        5 => ProcessStage::Loaded,
                        8 => ProcessStage::CompletedInChamber,
                        _ => ProcessStage::Running,
                    }
                );
                assert_eq!(run.ticks_remaining, 8 - tick as u64);
                if tick == 6 {
                    restored =
                        Some(World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap());
                    assert_eq!(
                        w.save_snapshot(),
                        restored.as_ref().unwrap().save_snapshot()
                    );
                    assert_rejected(&mut w, action(5).unwrap(), ActionBlock::NotLoaded);
                    assert_rejected(&mut w, action(8).unwrap(), ActionBlock::StillRunning);
                }
            }
            9 => {
                assert_eq!(w.process(E), None);
                assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(JobId(4))));
            }
            12 => assert_eq!(w.material_claim(S), None),
            _ => {}
        }
    }
    assert_eq!(
        w.physical_events()
            .iter()
            .map(|e| e.tick.0)
            .collect::<Vec<_>>(),
        [1, 5, 5, 8, 8, 9, 12]
    );
    assert!(matches!(
        w.physical_events()[3].kind,
        PhysicalEventKind::ProcessPhysicallyCompleted {
            process: P,
            station: E
        }
    ));
    assert!(matches!(
        w.physical_events()[4].kind,
        PhysicalEventKind::OutputAvailable {
            sample: S,
            station: E
        }
    ));
    let replay = World::replay(ScenarioDef::s17_physical(), w.command_log(), SimTick(12)).unwrap();
    assert_eq!(replay.save_snapshot(), w.save_snapshot());
}

#[test]
fn loaded_withdrawal_has_no_completion_or_history() {
    let mut w = until(5);
    w.advance_to(SimTick(8)).unwrap();
    assert_eq!(w.process(E).unwrap().stage, ProcessStage::Loaded);
    assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
    assert_eq!(w.physical_events().len(), 2);
    submit(&mut w, action(8).unwrap());
    assert_rejected(&mut w, action(5).unwrap(), ActionBlock::StationBusy);
    w.step_tick();
    assert!(w.process(E).is_none());
    let sample = &w.view().samples[0];
    assert!(sample.completed_stations.is_empty());
    assert_eq!(sample.location, SampleLocation::CarriedBy { worker_id: W });
}

#[test]
fn first_claim_wins_before_any_tick_and_cancel_releases_it() {
    let mut scenario = ScenarioDef::s17_physical();
    scenario.extra_workers.push(WorkerDef {
        id: WorkerId(2),
        ..scenario.worker.clone()
    });
    let mut w = World::new(scenario).unwrap();
    let job_id = submit(&mut w, pickup(W)).unwrap();
    assert_rejected(&mut w, pickup(WorkerId(2)), ActionBlock::SampleClaimed);
    w.apply_command(Command::CancelJob { job_id });
    assert_eq!(w.material_claim(S), None);
    submit(&mut w, pickup(WorkerId(2)));
    w.step_tick();
    assert_eq!(w.view().workers[1].carried_sample, Some(S));
}

#[test]
fn cancelled_chamber_transfer_preserves_current_container() {
    for t in [3, 8] {
        let mut w = until(t);
        let job_id = submit(&mut w, action(t).unwrap()).unwrap();
        if t == 3 {
            w.step_tick();
        }
        w.apply_command(Command::CancelJob { job_id });
        w.validate_invariants().unwrap();
        if t == 3 {
            assert!(w.process(E).is_none());
            assert_eq!(w.view().workers[0].carried_sample, Some(S));
        } else {
            assert_eq!(w.material_claim(S), Some(MaterialClaim::Process(P)));
        }
        submit(&mut w, action(t).unwrap());
    }
}

#[test]
fn v5_refuses_corrupted_process_or_custody_and_rejects_v3_before_body_decode() {
    let w = until(6);
    let snapshot = serde_json::to_value(w.save_snapshot()).unwrap();
    assert_eq!(snapshot["schema_version"], SNAPSHOT_SCHEMA_V7);
    for (ptr, value) in [
        (
            "/world/stations/0/autonomous_process/id",
            serde_json::json!(99),
        ),
        (
            "/world/stations/0/autonomous_process/ticks_remaining",
            serde_json::json!(99),
        ),
        ("/world/samples/0/claim", serde_json::Value::Null),
    ] {
        let mut copy = snapshot.clone();
        *copy.pointer_mut(ptr).expect(ptr) = value;
        assert!(
            World::load_snapshot_json(&copy.to_string()).is_err(),
            "{ptr}"
        );
    }
    assert!(matches!(
        World::load_snapshot_json(
            &serde_json::json!({"schema_version":SNAPSHOT_SCHEMA_V3}).to_string()
        ),
        Err(SnapshotError::UnsupportedSchema { .. })
    ));
}

#[test]
fn a_move_job_cannot_impersonate_the_last_transfer_or_invent_a_claim() {
    let w = until(3);
    let mut snapshot = serde_json::to_value(w.save_snapshot()).unwrap();
    let claim = snapshot.pointer_mut("/world/samples/0/claim").unwrap();
    assert_eq!(
        *claim,
        serde_json::to_value(MaterialClaim::Job(JobId(1))).unwrap()
    );
    *claim = serde_json::to_value(MaterialClaim::Job(JobId(2))).unwrap();
    assert!(World::load_snapshot_json(&snapshot.to_string()).is_err());
}

#[test]
fn transfer_duration_belongs_to_the_slot_and_only_commits_at_its_boundary() {
    let mut scenario = ScenarioDef::s17_physical();
    scenario.storage_slots[0].transfer_ticks = 2;
    let mut w = World::new(scenario).unwrap();
    submit(&mut w, pickup(W));
    w.step_tick();
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StorageSlot { slot_id: C }
    );
    w.step_tick();
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, 0);
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::CarriedBy { worker_id: W }
    );
}

#[test]
fn a18_unmounted_world_runs_restores_and_replays_with_no_control_components() {
    let (blueprint, overlay) = ScenarioDef::s17_physical().split();
    assert_eq!(
        blueprint.clone().with_workflow(overlay),
        ScenarioDef::s17_physical()
    );
    let physical_json = serde_json::to_string(&blueprint).unwrap();
    let mut pure = World::new_physical_only(serde_json::from_str(&physical_json).unwrap()).unwrap();
    assert!(!pure.has_workflow());
    assert!(pure.mounted_policy().is_none());
    let before = pure.save_snapshot();
    assert!(matches!(
        pure.apply_command(Command::SetDispatchPolicy {
            policy: Default::default()
        }),
        CommandOutcome::Rejected {
            reason: RejectReason::ActionBlocked {
                reason: ActionBlock::WorkflowBlocked
            }
        }
    ));
    assert_eq!(before, pure.save_snapshot());
    let mut attached = until(0);
    for t in 1..=12 {
        step(&mut pure);
        step(&mut attached);
        assert_eq!(
            pure.physical_projection(),
            attached.physical_projection(),
            "tick {t}"
        );
        assert!(pure.view().task_graph.nodes.is_empty());
        if t == 6 {
            let json = pure.save_snapshot_json().unwrap();
            let mut snapshot: serde_json::Value = serde_json::from_str(&json).unwrap();
            for field in [
                "tasks",
                "dispatch_policy",
                "workflow",
                "workflow_runtime",
                "sops",
                "batch_orders",
                "wait_queue",
                "unattended_unbound",
            ] {
                assert!(snapshot["world"].get(field).is_none(), "{field}");
            }
            assert!(snapshot["world"]["samples"][0].get("task_ref").is_none());
            let restored = World::load_snapshot_json(&json).unwrap();
            assert_eq!(pure.save_snapshot(), restored.save_snapshot());
            pure = restored;
            snapshot["world"]["workflow"] = serde_json::json!({"routes":{}});
            assert!(World::load_snapshot_json(&snapshot.to_string()).is_err());
            snapshot["world"]
                .as_object_mut()
                .unwrap()
                .remove("workflow");
            snapshot["world"]["workflow_runtime"] = serde_json::json!({"routes":{}});
            assert!(World::load_snapshot_json(&snapshot.to_string()).is_err());
        }
    }
    let replay = World::replay_physical(blueprint, pure.command_log(), SimTick(12)).unwrap();
    assert_eq!(replay.save_snapshot(), pure.save_snapshot());
    assert_eq!(pure.view().storage_slots[0].occupant, Some(S));
}

#[test]
fn a17_unrelated_pending_order_and_log_do_not_change_the_physical_winner_or_ids() {
    let mut scenario = ScenarioDef::s17_physical();
    scenario.extra_workers.push(WorkerDef {
        id: WorkerId(2),
        ..scenario.worker.clone()
    });
    let mut pure = World::new_physical_only(scenario.clone().split().0).unwrap();
    let mut overlay = World::new(scenario).unwrap();
    assert!(matches!(
        overlay.apply_command(Command::EnqueueAssignedManualCheck {
            station_id: E,
            assigned_worker: None,
            duration_ticks: Some(2),
            auto_dispatch: false
        }),
        CommandOutcome::TaskEnqueued {
            started_job_id: None,
            ..
        }
    ));
    assert_ne!(pure.view().logs, overlay.view().logs);
    for world in [&mut pure, &mut overlay] {
        assert_eq!(submit(world, pickup(W)), Some(JobId(1)));
        assert!(matches!(
            world.apply_command(Command::SubmitAction {
                action: pickup(WorkerId(2))
            }),
            CommandOutcome::Rejected { .. }
        ));
        world.step_tick();
    }
    assert_eq!(pure.physical_projection(), overlay.physical_projection());
    for _ in 1..12 {
        step(&mut pure);
        step(&mut overlay);
        assert_eq!(pure.physical_projection(), overlay.physical_projection());
    }
}

#[test]
fn pd_researcher_runs_a_direct_sample_then_two_different_families_with_changeovers() {
    let mut world = World::new(ScenarioDef::s17_pd_development()).unwrap();
    for _ in 0..12 {
        step(&mut world);
    }
    assert_eq!(world.view().storage_slots[0].occupant, Some(S));
    let mut cycles = Vec::new();
    for _ in 0..30 {
        world.step_tick();
        if let MachineState::DirtyNeedsCip { last_family, .. } = world.view().station.machine_state
            && cycles.last() != Some(&last_family)
        {
            cycles.push(last_family);
        }
    }
    assert_eq!(cycles, vec![FamilyId(1), FamilyId(2)]);
    assert_eq!(world.view().station.machine_state, MachineState::CleanReady);
    assert_eq!(
        world
            .view()
            .completions
            .iter()
            .filter(|c| c.task_id.is_some())
            .count(),
        4
    );
}

#[test]
fn gmp_requires_a_qualified_witness_and_runs_the_sop_through_the_airlock() {
    let mut scene = ScenarioDef::s17_gmp_witness();
    let mut world = World::new(scene.clone()).unwrap();
    scene.extra_workers[0].training.credentials.clear();
    let mut blocked = World::new(scene).unwrap();
    blocked.advance_to(SimTick(60)).unwrap();
    assert!(blocked.cooperative_sessions().is_empty());
    assert!(blocked.view().completions.is_empty());
    let mut observed = (false, false, false);
    for _ in 0..250 {
        observed.0 |= world
            .cooperative_sessions()
            .iter()
            .any(|s| s.members.iter().any(|m| m.role == CoopRole::Witness));
        observed.1 |= world.airlocks().iter().any(|a| !a.occupants.is_empty());
        observed.2 |= world
            .view()
            .workers
            .iter()
            .any(|w| w.gowning_ticks_left > 0);
        world.step_tick();
    }
    assert_eq!(observed, (true, true, true));
    let v = world.view();
    assert_eq!(v.batch_orders.len(), 1);
    assert!(v.task_graph.nodes.iter().any(|n|matches!(n,TaskNodeView::Composite{id,completed_tick:Some(_),..} if *id==v.batch_orders[0].root_task_id)),"{:?}",v.task_blocks);
}

#[test]
fn pd_and_gmp_keep_identical_physics_across_absent_empty_and_audited_overlays() {
    for (index, scene) in [
        ScenarioDef::s17_pd_development(),
        ScenarioDef::s17_gmp_witness(),
    ]
    .into_iter()
    .enumerate()
    {
        let (floor, _) = scene.split();
        let station = floor.station.id;
        let operator = floor.worker.id;
        let witness = floor.extra_workers.first().map(|w| w.id);
        let mut a = World::new_physical_only(floor.clone()).unwrap();
        let mut b = World::new(floor.clone().with_workflow(Default::default())).unwrap();
        let mut c = World::new(floor.with_workflow(Default::default())).unwrap();
        assert!(matches!(
            c.apply_command(Command::EnqueueAssignedManualCheck {
                station_id: station,
                assigned_worker: None,
                duration_ticks: Some(1),
                auto_dispatch: false
            }),
            CommandOutcome::TaskEnqueued {
                started_job_id: None,
                ..
            }
        ));
        for t in 0..=35 {
            for w in [&mut a, &mut b, &mut c] {
                if index == 0 && t < 12 {
                    step(w);
                } else {
                    if index == 1 && t == 0 {
                        let req = PhysicalAction::JointCheck {
                            station_id: station,
                            operator,
                            witness: witness.unwrap(),
                            witness_skill: SkillMask::NONE,
                            duration_ticks: 2,
                        };
                        assert!(!matches!(
                            w.apply_command(Command::SubmitAction { action: req }),
                            CommandOutcome::Rejected { .. }
                        ));
                    }
                    w.step_tick();
                }
            }
            assert_eq!(
                a.physical_projection(),
                b.physical_projection(),
                "{index} {t}"
            );
            assert_eq!(
                a.physical_projection(),
                c.physical_projection(),
                "{index} {t}"
            );
            if t == 7 {
                c = World::load_snapshot_json(&c.save_snapshot_json().unwrap()).unwrap();
            }
        }
        assert_ne!(a.view().logs, c.view().logs);
    }
}
