use PhysicalAction::*;
use sim_core::*;
const T: TaskId = TaskId(1);
const W: WorkerId = WorkerId(1);
const S: SampleId = SampleId(1);
const E: StationId = StationId(1);
const C: StorageSlotId = StorageSlotId(1);

fn node(id: u64, spec: AtomicTaskSpec) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("T{id}"),
        parent_id: None,
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(spec),
    }
}
fn graph() -> TaskGraphDef {
    TaskGraphDef {
        nodes: vec![node(
            1,
            AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station { station_id: E },
                    ..Default::default()
                },
                personnel: PersonnelSpec::default(),
                material: MaterialSpec {
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: S,
                        source_station: None,
                        followup: None,
                    },
                    ..Default::default()
                },
                time: TimeSpec {
                    work_ticks: 2,
                    auto_ticks: 3,
                    unload_ticks: 1,
                    ..Default::default()
                },
                cost: CostSpec::default(),
            },
        )],
        edges: vec![],
    }
}

fn gated(kind: PrecedenceKind, min: i64, max: Option<i64>) -> World {
    let mut g = graph();
    g.nodes.push(node(
        2,
        AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound { work_pos: None },
                ..Default::default()
            },
            personnel: PersonnelSpec {
                worker_count: 0,
                attention_permille: 0,
                required_skills: SkillMask::NONE,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                work_ticks: 0,
                auto_ticks: 1,
                ..Default::default()
            },
            cost: CostSpec::default(),
        },
    ));
    g.edges.push(PrecedenceEdge {
        from: TaskId(2),
        to: T,
        kind,
        min_lag: min,
        max_lag: max,
        window_policy: WindowPolicy::HardExpire,
    });
    let mut scenario = ScenarioDef::s17_physical();
    scenario.task_graph = Some(g);
    World::new(scenario).unwrap()
}

fn status(w: &World) -> TaskStatus {
    w.view()
        .task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic { id, status, .. } if *id == T => Some(status.clone()),
            _ => None,
        })
        .unwrap()
}

fn direct_action(t: u64) -> Option<PhysicalAction> {
    Some(match t {
        0 => PickupSample {
            worker_id: W,
            sample_id: S,
            slot_id: C,
        },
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
            process_id: ProcessId(1),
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

#[test]
fn a3_direct_and_graph_share_identities_boundaries_custody_and_events() {
    let scenario = ScenarioDef::s17_physical();
    let mut direct = World::new(scenario.clone()).unwrap();
    let mut workflow = World::new(scenario.clone()).unwrap();
    let result = workflow.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    assert!(
        !matches!(result, CommandOutcome::Rejected { .. }),
        "{result:?}"
    );
    for t in 0..=12 {
        if let Some(action) = direct_action(t) {
            direct.apply_command(Command::SubmitAction { action });
        }
        assert_eq!(
            direct.physical_projection(),
            workflow.physical_projection(),
            "t={t}"
        );
        if (5..=8).contains(&t) {
            assert_eq!(
                workflow.tasks_for_execution(ExecutionRef::Process(ProcessId(1))),
                vec![T]
            );
        }
        let snapshot = workflow.save_snapshot_json().unwrap();
        let mut restored = World::load_snapshot_json(&snapshot).unwrap();
        if t < 12 {
            direct.step_tick();
            workflow.step_tick();
            restored.step_tick();
            assert_eq!(workflow.save_snapshot(), restored.save_snapshot(), "t={t}");
        }
    }
    assert!(matches!(status(&workflow), TaskStatus::Completed { .. }));
    assert_eq!(workflow.command_log().len(), 1);
    let replay = World::replay(scenario, workflow.command_log(), SimTick(12)).unwrap();
    assert_eq!(workflow.save_snapshot(), replay.save_snapshot());
}

#[test]
fn ee_holds_the_completed_sample_without_double_processing() {
    let mut w = gated(PrecedenceKind::EndToEnd, 9, None);
    w.advance_to(SimTick(8)).unwrap();
    for t in 8..=9 {
        assert_eq!(w.now_tick(), SimTick(t));
        assert!(
            matches!(status(&w), TaskStatus::HoldingForEndGate { .. }),
            "{:?}",
            status(&w)
        );
        assert_eq!(
            w.process(E).unwrap().stage,
            ProcessStage::CompletedInChamber
        );
        assert_eq!(
            w.material_claim(S),
            Some(MaterialClaim::Process(ProcessId(1)))
        );
        w = World::load_snapshot(w.save_snapshot()).unwrap();
        w.step_tick();
    }
    w.advance_to(SimTick(14)).unwrap();
    assert!(
        matches!(status(&w), TaskStatus::Completed { .. }),
        "{:?}",
        status(&w)
    );
    assert_eq!(
        w.physical_events()
            .iter()
            .filter(|e| matches!(e.kind, PhysicalEventKind::ProcessPhysicallyCompleted { .. }))
            .count(),
        1
    );
}

#[test]
fn se_expiry_preserves_the_finished_sample_for_physical_retrieval() {
    let mut w = gated(PrecedenceKind::StartToEnd, 0, Some(7));
    w.advance_to(SimTick(8)).unwrap();
    assert!(
        matches!(status(&w), TaskStatus::Expired { .. }),
        "{:?}",
        status(&w)
    );
    assert_eq!(
        w.process(E).unwrap().stage,
        ProcessStage::CompletedInChamber
    );
    assert_eq!(
        w.material_claim(S),
        Some(MaterialClaim::Process(ProcessId(1)))
    );
    w.apply_command(Command::SubmitAction {
        action: direct_action(8).unwrap(),
    });
    w.step_tick();
    assert_eq!(w.view().worker.carried_sample, Some(S));
}

#[test]
fn cancelling_while_walking_is_a_safe_return_and_releases_the_route() {
    let mut w = World::new(ScenarioDef::s17_physical()).unwrap();
    w.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    w.advance_to(SimTick(2)).unwrap();
    w.apply_command(Command::CancelTask { task_id: T });
    w.advance_to(SimTick(9)).unwrap();
    assert!(matches!(status(&w), TaskStatus::Cancelled { .. }));
    assert!(w.workflow_bindings().is_empty());
    assert_eq!(w.material_claim(S), None);
}

#[test]
fn cancel_during_running_retrieves_instead_of_losing_the_process() {
    let mut w = World::new(ScenarioDef::s17_physical()).unwrap();
    w.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    w.advance_to(SimTick(6)).unwrap();
    w.apply_command(Command::CancelTask { task_id: T });
    assert_eq!(w.process(E).unwrap().ticks_remaining, 2);
    w.advance_to(SimTick(12)).unwrap();
    assert!(matches!(status(&w), TaskStatus::Cancelled { .. }));
    assert_eq!(
        w.view().samples[0].location,
        SampleLocation::StorageSlot { slot_id: C }
    );
    assert_eq!(w.material_claim(S), None);
}

#[test]
fn missing_action_binding_is_rejected_before_resume() {
    let mut w = World::new(ScenarioDef::s17_physical()).unwrap();
    w.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    let mut v = serde_json::to_value(w.save_snapshot()).unwrap();
    v["world"]["workflow"]["routes"] = serde_json::json!({});
    assert!(World::load_snapshot_json(&v.to_string()).is_err());
}

#[test]
fn a8_expiry_before_load_returns_the_sample_and_both_reagents() {
    let mut sc = ScenarioDef::s17_physical();
    sc.station.physical_mode = None;
    sc.samples[0].max_ambient_exposure_ticks = Some(3);
    let mut g = graph();
    let TaskNodeDef::Atomic { spec, .. } = &mut g.nodes[0] else {
        unreachable!()
    };
    for i in 1..=2 {
        let id = ReagentId(i);
        sc.reagents.push(TypedReagentSupplyDef {
            id,
            name: format!("R{i}"),
            stock_pos: GridPos { x: i as i32, y: 4 },
            interaction_pos: sc.worker.pos,
            initial_stock: 2,
            ..Default::default()
        });
        spec.material.consumes.push(ReagentAmount {
            reagent_id: id,
            amount: 1,
        });
    }
    sc.task_graph = Some(g);
    let mut w = World::new(sc).unwrap();
    w.advance_to(SimTick(2)).unwrap();
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, 2);
    assert!(
        w.physical_projection()
            .reagents
            .iter()
            .all(|r| r.carried_unconsumed == 1)
    );
    w.advance_to(SimTick(3)).unwrap();
    assert!(w.view().samples[0].thermally_compromised);
    assert!(w.view().station.process.is_none());
    w.advance_to(SimTick(12)).unwrap();
    let p = w.physical_projection();
    assert_eq!(
        p.samples[0].location,
        SampleLocation::StorageSlot { slot_id: C }
    );
    assert_eq!(p.reagents.len(), 2);
    assert!(
        p.reagents
            .iter()
            .all(|r| r.in_stock == 2 && r.total_consumed == 0 && r.reserved_in_stock == 0)
    );
    assert_eq!(
        p.events
            .iter()
            .filter(|e| matches!(
                e.kind,
                PhysicalEventKind::SampleCompromisedInTransit { sample: S, .. }
            ))
            .count(),
        1
    );
}

#[test]
fn a10_blocked_return_retains_custody_until_vacancy_or_redirect() {
    let mut sc = ScenarioDef::s17_physical();
    let other = WorkerId(2);
    let second = SampleId(2);
    let backup = StorageSlotId(2);
    sc.extra_workers = vec![WorkerDef {
        id: other,
        name: "V".into(),
        pos: sc.worker.pos,
        ..Default::default()
    }];
    sc.storage_slots.push(StorageSlotDef {
        id: backup,
        name: "Backup".into(),
        pos: GridPos { x: 0, y: 3 },
        ..sc.storage_slots[0].clone()
    });
    sc.samples.push(SampleDef {
        id: second,
        name: "Other".into(),
        home_slot: backup,
        ..sc.samples[0].clone()
    });
    let mut w = World::new(sc).unwrap();
    let put = |w: &mut World, action| {
        let out = w.apply_command(Command::SubmitAction { action });
        assert!(matches!(out, CommandOutcome::Accepted { .. }), "{out:?}");
    };
    put(
        &mut w,
        PickupSample {
            worker_id: other,
            sample_id: second,
            slot_id: backup,
        },
    );
    w.apply_command(Command::EnqueueTaskGraph { graph: graph() });
    w.step_tick();
    put(
        &mut w,
        PlaceSample {
            worker_id: other,
            sample_id: second,
            slot_id: C,
        },
    );
    w.advance_to(SimTick(3)).unwrap();
    assert_eq!(w.view().reservations.len(), 1);
    w.apply_command(Command::CancelTask { task_id: T });
    assert!(w.view().reservations.is_empty());
    let held = w.recovery_hold(W).unwrap();
    assert_eq!(held.sample, S);
    assert_eq!(w.material_claim(S), Some(MaterialClaim::Job(held.job)));
    let pos = w.view().worker.pos;
    w.advance_to(SimTick(5)).unwrap();
    assert_eq!(w.view().worker.pos, pos);
    assert_eq!(w.view().samples[0].ambient_exposure_ticks, 4);
    let mut copy = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
    let mut rerouted = copy.clone();
    put(
        &mut rerouted,
        PlaceSample {
            worker_id: W,
            sample_id: S,
            slot_id: backup,
        },
    );
    rerouted.advance_to(SimTick(9)).unwrap();
    assert_eq!(
        rerouted.view().samples[0].location,
        SampleLocation::StorageSlot { slot_id: backup }
    );
    for run in [&mut w, &mut copy] {
        put(
            run,
            PickupSample {
                worker_id: other,
                sample_id: second,
                slot_id: C,
            },
        );
        run.advance_to(SimTick(11)).unwrap();
        assert_eq!(
            run.view().samples[0].location,
            SampleLocation::StorageSlot { slot_id: C }
        );
        assert!(run.recovery_hold(W).is_none());
        assert!(run.material_claim(S).is_none());
    }
    assert_eq!(w.save_snapshot(), copy.save_snapshot());
}
