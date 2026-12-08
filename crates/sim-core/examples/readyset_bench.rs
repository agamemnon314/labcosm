use sim_core::{
    AtomicTaskSpec, CostSpec, FacilitySpec, FacilityTarget, GridPos, PersonnelSpec, PrecedenceEdge,
    PrecedenceKind, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, SimTick, StationDef, StationId,
    TaskGraphDef, TaskId, TaskNodeDef, TimeSpec, WindowPolicy, WorkerDef, WorkerId, World,
};
use std::time::Instant;

fn make_station(id: u32) -> StationDef {
    let col = ((id - 1) % 4) as i32;
    let row = ((id - 1) / 4) as i32;
    let fx = 16 + col * 2;
    let fy = 2 + row * 4;
    StationDef {
        id: StationId(id),
        name: format!("ST-{id}"),
        footprint_pos: GridPos { x: fx, y: fy },
        interaction_pos: GridPos { x: fx - 1, y: fy },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        ..StationDef::default()
    }
}

fn make_dag_scenario(task_count: usize) -> ScenarioDef {
    let stations: Vec<StationDef> = (1..=8).map(make_station).collect();
    let workers: Vec<WorkerDef> = (1..=4)
        .map(|i| WorkerDef {
            id: WorkerId(i),
            name: format!("W{i}"),
            pos: GridPos {
                x: 2,
                y: 2 + (i as i32) * 2,
            },
            ..WorkerDef::default()
        })
        .collect();

    let mut nodes = Vec::with_capacity(task_count);
    let mut edges = Vec::with_capacity(task_count);
    for idx in 0..task_count {
        let tid = TaskId(idx as u64 + 1);
        let station_id = StationId((idx as u32 % 8) + 1);
        let layer = idx / 8;
        let release_tick = SimTick(((layer as u64) * 3).min(450));
        let is_unbound = idx % 5 == 0;
        let target = if is_unbound {
            FacilityTarget::Unbound {
                work_pos: Some(GridPos {
                    x: 4 + (idx as i32 % 6),
                    y: 2 + ((idx / 6) as i32 % 8),
                }),
            }
        } else {
            FacilityTarget::Station { station_id }
        };
        nodes.push(TaskNodeDef::Atomic {
            id: tid,
            name: format!("Task-{idx}"),
            parent_id: None,
            optional: false,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target,
                    ..FacilitySpec::default()
                },
                personnel: PersonnelSpec::default(),
                material: Default::default(),
                time: TimeSpec {
                    work_ticks: 2,
                    release_tick,
                    ..TimeSpec::default()
                },
                cost: CostSpec {
                    priority: (idx % 4) as i32,
                    ..CostSpec::default()
                },
            }),
            assigned_worker: None,
            auto_claim: true,
        });

        if idx >= 8 {
            edges.push(PrecedenceEdge {
                from: TaskId((idx - 8) as u64 + 1),
                to: tid,
                kind: if idx % 3 == 0 {
                    PrecedenceKind::StartToStart
                } else {
                    PrecedenceKind::EndToStart
                },
                min_lag: 0,
                max_lag: None,
                window_policy: WindowPolicy::HardExpire,
            });
        }
    }

    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S11.to_owned(),
        id: format!("readyset_bench_{task_count}"),
        title: format!("ReadySet Bench ({task_count} tasks)"),
        room: RoomRect {
            width: 26,
            height: 12,
        },
        worker: workers[0].clone(),
        extra_workers: workers[1..].to_vec(),
        station: stations[0].clone(),
        extra_stations: stations[1..].to_vec(),
        obstacles: Vec::new(),
        storage_slots: Vec::new(),
        samples: Vec::new(),
        reagent: None,
        reagents: Vec::new(),
        initial_tasks: Vec::new(),
        task_graph: Some(TaskGraphDef { nodes, edges }),
        ..ScenarioDef::default()
    }
}

fn bench_scale(task_count: usize, ticks: u64) {
    let scenario = make_dag_scenario(task_count);
    let t0 = Instant::now();
    let mut world = World::new(scenario).expect("valid bench scenario");
    world.advance_to(SimTick(ticks)).expect("advance_to ok");
    let elapsed = t0.elapsed();
    let view = world.view();
    let completed = view
        .task_graph
        .nodes
        .iter()
        .filter(|n| {
            matches!(
                n,
                sim_core::TaskNodeView::Atomic {
                    status: sim_core::TaskStatus::Completed { .. },
                    ..
                }
            )
        })
        .count();
    let us_per_tick = (elapsed.as_secs_f64() * 1_000_000.0) / (ticks as f64);
    println!(
        "N={task_count:>4} | ticks={ticks} | elapsed={:>8.2} ms | us/tick={us_per_tick:>8.2} | completed={completed:>4} | digest={}",
        elapsed.as_secs_f64() * 1000.0,
        world.state_digest()
    );
}

fn main() {
    println!("PD World ReadySet & Dispatch Scale Benchmark (600 ticks, 4 workers, 8 stations):");
    for &n in &[100usize, 500usize, 1000usize] {
        bench_scale(n, 600);
    }
}
