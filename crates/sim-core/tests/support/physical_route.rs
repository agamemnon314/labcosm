use PhysicalAction::*;
use sim_core::*;
pub const T: TaskId = TaskId(1);
pub const W: WorkerId = WorkerId(1);
pub const S: SampleId = SampleId(1);
pub const E: StationId = StationId(1);
pub const C: StorageSlotId = StorageSlotId(1);

pub fn node(id: u64, spec: AtomicTaskSpec) -> TaskNodeDef {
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
pub fn graph() -> TaskGraphDef {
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

pub fn gated(kind: PrecedenceKind, min: i64, max: Option<i64>) -> World {
    World::new(gated_scene(kind, min, max)).unwrap()
}

pub fn gated_scene(kind: PrecedenceKind, min: i64, max: Option<i64>) -> ScenarioDef {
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
    scenario
}

pub fn status(w: &World) -> TaskStatus {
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

pub fn direct_action(t: u64) -> Option<PhysicalAction> {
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
