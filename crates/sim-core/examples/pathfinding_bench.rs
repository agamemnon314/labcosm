use sim_core::{
    GridPos, InitialTaskDef, NavigationGrid, ReagentSupplyDef, RoomRect, SCENARIO_SCHEMA_S10,
    SampleDef, ScenarioDef, SearchWorkspace, StationDef, StationId, StorageSlotDef, StorageSlotId,
    TaskStatus, WorkerDef, WorkerId, World, find_shortest_path,
};
use std::collections::HashSet;
use std::hint::black_box;
use std::time::Instant;

fn build_maze_obstacles(width: u32, height: u32) -> Vec<GridPos> {
    let mut obstacles = Vec::new();
    let mut col = 4i32;
    let mut gap_top = false;
    while col < (width as i32) - 4 {
        for y in 0..(height as i32) {
            let is_gap = if gap_top {
                y <= 1
            } else {
                y >= (height as i32) - 2
            };
            if !is_gap {
                obstacles.push(GridPos { x: col, y });
            }
        }
        gap_top = !gap_top;
        col += 4;
    }
    obstacles
}

fn build_maze_stations(
    width: u32,
    height: u32,
    num_stations: u32,
    obs_set: &HashSet<GridPos>,
) -> Vec<StationDef> {
    let mut stations = Vec::new();
    let mut used_footprints = HashSet::new();
    for i in 0..num_stations {
        let sx = ((width - 3) as i32).max(3);
        let col_offset = ((i * 2 + 1) / (height - 2)) as i32 * 2;
        let fx = (sx - col_offset).max(2);
        let fy = (((i * 2 + 1) % (height - 2).max(1)) as i32).max(1);
        let fp = GridPos { x: fx, y: fy };
        let ip = GridPos { x: fx - 1, y: fy };
        if !obs_set.contains(&fp) && !obs_set.contains(&ip) && !used_footprints.contains(&fp) {
            used_footprints.insert(fp);
            stations.push(StationDef {
                id: StationId(i + 1),
                name: format!("设备-{:02}", i + 1),
                footprint_pos: fp,
                interaction_pos: ip,
                default_check_duration_ticks: 3,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 2,
                ..StationDef::default()
            });
        }
    }
    assert!(!stations.is_empty());
    stations
}

fn build_maze_materials(
    height: u32,
    num_tasks: usize,
) -> (
    Vec<StorageSlotDef>,
    Vec<SampleDef>,
    Option<ReagentSupplyDef>,
) {
    let reagent = Some(ReagentSupplyDef {
        name: "Reagent".to_owned(),
        stock_pos: GridPos { x: 0, y: 0 },
        interaction_pos: GridPos { x: 0, y: 1 },
        initial_stock: (num_tasks as u32) + 10,
    });
    let mut storage_slots = Vec::new();
    let mut samples = Vec::new();
    for i in 0..num_tasks {
        let slot_id = StorageSlotId(i as u32 + 1);
        let sy = (2 + (i as i32) % (height as i32 - 3)).min(height as i32 - 1);
        let sx = if (i / (height as usize - 3).max(1)).is_multiple_of(2) {
            0
        } else {
            2
        };
        storage_slots.push(StorageSlotDef {
            id: slot_id,
            name: format!("Slot-{slot_id}"),
            pos: GridPos { x: sx, y: sy },
            interaction_pos: GridPos { x: sx + 1, y: sy },
            ..StorageSlotDef::default()
        });
        samples.push(SampleDef {
            id: sim_core::SampleId(i as u32 + 1),
            name: format!("SMP-{}", i + 1),
            home_slot: slot_id,
            ..SampleDef::default()
        });
    }
    (storage_slots, samples, reagent)
}

fn build_serpentine_maze(
    width: u32,
    height: u32,
    num_workers: u32,
    num_stations: u32,
    num_tasks: usize,
    use_sample_tasks: bool,
) -> ScenarioDef {
    let obstacles = build_maze_obstacles(width, height);
    let obs_set: HashSet<GridPos> = obstacles.iter().copied().collect();
    let stations = build_maze_stations(width, height, num_stations, &obs_set);

    let workers: Vec<WorkerDef> = (0..num_workers)
        .map(|i| {
            let wx = 1 + (i as i32 / (height as i32 - 2)) * 2;
            let wy = 1 + (i as i32 % (height as i32 - 2));
            WorkerDef {
                id: WorkerId(i + 1),
                name: format!("W{}", i + 1),
                pos: GridPos { x: wx, y: wy },
                skills: Default::default(),
                ..WorkerDef::default()
            }
        })
        .collect();

    let (storage_slots, samples, reagent) = if use_sample_tasks {
        build_maze_materials(height, num_tasks)
    } else {
        (Vec::new(), Vec::new(), None)
    };

    let initial_tasks: Vec<InitialTaskDef> = (0..num_tasks)
        .map(|i| {
            let st = &stations[i % stations.len()];
            if use_sample_tasks {
                InitialTaskDef {
                    station_id: st.id,
                    duration_ticks: Some(1),
                    assigned_worker: None,
                    autonomous: true,
                    auto_ticks: Some(2),
                    sample_id: Some(samples[i].id),
                    unload_ticks: Some(1),
                    reagent_cost: 1,
                    followup: None,
                }
            } else {
                InitialTaskDef {
                    station_id: st.id,
                    duration_ticks: Some(3),
                    assigned_worker: None,
                    autonomous: false,
                    ..Default::default()
                }
            }
        })
        .collect();

    ScenarioDef {
        schema_version: SCENARIO_SCHEMA_S10.to_owned(),
        id: format!("bench_{width}x{height}"),
        title: format!("Bench {width}x{height}"),
        room: RoomRect { width, height },
        worker: workers[0].clone(),
        extra_workers: workers[1..].to_vec(),
        station: stations[0].clone(),
        extra_stations: stations[1..].to_vec(),
        obstacles,
        storage_slots,
        samples,
        reagent,
        reagents: Vec::new(),
        initial_tasks,
        task_graph: None,
        ..ScenarioDef::default()
    }
}

fn bench_single_path(
    name: &str,
    scenario: &ScenarioDef,
    start: GridPos,
    goal: GridPos,
    iters: u32,
) {
    let blocked: Vec<GridPos> = scenario
        .obstacles
        .iter()
        .copied()
        .chain(
            std::iter::once(&scenario.station)
                .chain(scenario.extra_stations.iter())
                .map(|s| s.footprint_pos),
        )
        .collect();
    let nav = NavigationGrid::from_blocked(scenario.room, &blocked);
    let mut ws = SearchWorkspace::default();

    let t_nav = Instant::now();
    let mut last_len = None;
    for _ in 0..iters {
        let res = nav.find_path(&mut ws, black_box(start), black_box(goal));
        last_len = res.map(|v| v.len());
    }
    let nav_us = t_nav.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iters);

    let t_reach = Instant::now();
    let mut reachable = false;
    for _ in 0..10_000 {
        reachable = nav.can_reach(black_box(start), black_box(goal));
    }
    let reach_ns = t_reach.elapsed().as_secs_f64() * 1_000_000_000.0 / 10_000.0;

    let t_oneoff = Instant::now();
    for _ in 0..iters {
        black_box(find_shortest_path(
            scenario.room,
            black_box(&blocked),
            black_box(start),
            black_box(goal),
        ));
    }
    let oneoff_us = t_oneoff.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iters);

    println!(
        "[path] {name}: nav.find_path={nav_us:.2} us/call, can_reach={reach_ns:.1} ns ({reachable}), one-off={oneoff_us:.2} us/call, steps={last_len:?}"
    );
}

fn bench_world(name: &str, scenario: ScenarioDef, max_ticks: u64) {
    let mut world = World::new(scenario).expect("valid scenario");
    let t_view0 = Instant::now();
    for _ in 0..60 {
        black_box(world.view());
    }
    let view_60_ms = t_view0.elapsed().as_secs_f64() * 1000.0;

    let t_sim = Instant::now();
    let mut ticks = 0u64;
    let mut max_tick_us = 0.0f64;
    while ticks < max_ticks {
        let ts = Instant::now();
        world.step_tick();
        let tick_us = ts.elapsed().as_secs_f64() * 1_000_000.0;
        if tick_us > max_tick_us {
            max_tick_us = tick_us;
        }
        ticks += 1;
        let v = world.view();
        if v.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
            && v.workers.iter().all(|w| !w.busy)
        {
            break;
        }
    }
    let sim_ms = t_sim.elapsed().as_secs_f64() * 1000.0;
    let final_view = world.view();
    println!(
        "[world] {name}: view()x60={view_60_ms:.2} ms ({:.2} us/view), sim {ticks} ticks in {sim_ms:.2} ms ({:.2} us/tick, max_tick={max_tick_us:.1} us), completed={}",
        view_60_ms * 1000.0 / 60.0,
        sim_ms * 1000.0 / ticks.max(1) as f64,
        final_view.completed_count
    );
}

fn bench_world_sim_only(name: &str, scenario: ScenarioDef, max_ticks: u64) {
    let mut world = World::new(scenario).expect("valid scenario");
    let t_sim = Instant::now();
    let mut ticks = 0u64;
    let mut max_tick_us = 0.0f64;
    while ticks < max_ticks {
        let ts = Instant::now();
        world.step_tick();
        let tick_us = ts.elapsed().as_secs_f64() * 1_000_000.0;
        if tick_us > max_tick_us {
            max_tick_us = tick_us;
        }
        ticks += 1;
        if ticks.is_multiple_of(50) {
            let v = world.view();
            if v.tasks
                .iter()
                .all(|t| matches!(t.status, TaskStatus::Completed { .. }))
                && v.workers.iter().all(|w| !w.busy)
            {
                break;
            }
        }
    }
    let sim_ms = t_sim.elapsed().as_secs_f64() * 1000.0;
    let final_view = world.view();
    println!(
        "[sim-only] {name}: {ticks} ticks in {sim_ms:.2} ms ({:.2} us/tick, max_tick={max_tick_us:.1} us), completed={}",
        sim_ms * 1000.0 / ticks.max(1) as f64,
        final_view.completed_count
    );
}

fn bench_ui_wall_scan(name: &str, scenario: &ScenarioDef) {
    let w = scenario.room.width as i32;
    let h = scenario.room.height as i32;
    let obs_vec = &scenario.obstacles;
    let t_vec = Instant::now();
    let mut count_vec = 0usize;
    for _ in 0..60 {
        for gy in -1..=h {
            for gx in -1..=w {
                for _ in 0..7 {
                    let is_wall = gx == -1
                        || gx == w
                        || gy == -1
                        || gy == h
                        || obs_vec.contains(&GridPos { x: gx, y: gy });
                    if is_wall {
                        count_vec += 1;
                    }
                }
            }
        }
    }
    black_box(count_vec);
    let vec_ms = t_vec.elapsed().as_secs_f64() * 1000.0;

    let t_grid = Instant::now();
    let mut count_grid = 0usize;
    let stride = (w + 2) as usize;
    let rows = (h + 2) as usize;
    for _ in 0..60 {
        let mut grid = vec![false; stride * rows];
        for gy in -1..=h {
            for gx in -1..=w {
                if gx == -1 || gx == w || gy == -1 || gy == h {
                    grid[(gy + 1) as usize * stride + (gx + 1) as usize] = true;
                }
            }
        }
        for &p in obs_vec {
            grid[(p.y + 1) as usize * stride + (p.x + 1) as usize] = true;
        }
        for gy in -1..=h {
            for gx in -1..=w {
                for _ in 0..7 {
                    if grid[(gy + 1) as usize * stride + (gx + 1) as usize] {
                        count_grid += 1;
                    }
                }
            }
        }
    }
    black_box(count_grid);
    let grid_ms = t_grid.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[ui-wall-lookup 60f] {name} ({}x{}, {} obs): Vec::contains={vec_ms:.2} ms vs WallMask={grid_ms:.2} ms",
        w,
        h,
        obs_vec.len()
    );
}

fn main() {
    let complex_raw = include_str!("../../../scenarios/s10_complex_detour_lab.json");
    let complex: ScenarioDef = serde_json::from_str(complex_raw).expect("parse complex detour");
    bench_single_path(
        "s10_complex_detour_lab (36x22) W1->St3",
        &complex,
        complex.worker.pos,
        complex.extra_stations[1].interaction_pos,
        1000,
    );
    bench_world(
        "s10_complex_detour_lab (36x22, 4w, 4st, 12t)",
        complex.clone(),
        1000,
    );
    bench_ui_wall_scan("s10_complex_detour_lab", &complex);

    let maze_64_manual = build_serpentine_maze(64, 40, 16, 16, 64, false);
    bench_single_path(
        "maze_64x40 serpentine reachable",
        &maze_64_manual,
        GridPos { x: 1, y: 1 },
        GridPos { x: 60, y: 1 },
        200,
    );
    let mut maze_64_unreachable = maze_64_manual.clone();
    maze_64_unreachable.obstacles.extend([
        GridPos { x: 60, y: 0 },
        GridPos { x: 60, y: 2 },
        GridPos { x: 59, y: 1 },
        GridPos { x: 61, y: 1 },
    ]);
    bench_single_path(
        "maze_64x40 enclosed walkable unreachable",
        &maze_64_unreachable,
        GridPos { x: 1, y: 1 },
        GridPos { x: 60, y: 1 },
        200,
    );
    bench_world_sim_only(
        "maze_64x40 manual (16w, 16st, 64t)",
        maze_64_manual.clone(),
        4000,
    );
    bench_world(
        "maze_64x40 manual + per-tick view",
        maze_64_manual.clone(),
        4000,
    );
    bench_ui_wall_scan("maze_64x40", &maze_64_manual);

    let maze_64_sample = build_serpentine_maze(64, 40, 16, 16, 64, true);
    bench_world_sim_only(
        "maze_64x40 sample (16w, 16st, 64t)",
        maze_64_sample.clone(),
        4000,
    );
    bench_world("maze_64x40 sample + per-tick view", maze_64_sample, 4000);

    let maze_128_sample = build_serpentine_maze(128, 80, 32, 16, 128, true);
    bench_single_path(
        "maze_128x80 serpentine reachable",
        &maze_128_sample,
        GridPos { x: 1, y: 1 },
        GridPos { x: 124, y: 1 },
        100,
    );
    bench_world_sim_only(
        "maze_128x80 sample (32w, 16st, 128t)",
        maze_128_sample.clone(),
        6000,
    );
    bench_world(
        "maze_128x80 sample + per-tick view",
        maze_128_sample.clone(),
        6000,
    );
    bench_ui_wall_scan("maze_128x80", &maze_128_sample);
}
