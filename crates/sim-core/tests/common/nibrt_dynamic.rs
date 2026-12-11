use sim_core::*;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::num::NonZeroU32;
use std::num::NonZeroU64;

const FIVE_SUITE_JSON: &str = include_str!("../../../../scenarios/maps/five_suite_lab.json");

#[derive(Clone, Copy)]
pub struct NibrtDynamicConfig {
    pub num_workers: usize,
    pub num_samples: usize,
    pub with_workflow: bool,
}

impl Default for NibrtDynamicConfig {
    fn default() -> Self {
        Self {
            num_workers: 24,
            num_samples: 24,
            with_workflow: false,
        }
    }
}

pub fn build_nibrt_dynamic_scenario(cfg: NibrtDynamicConfig) -> ScenarioDef {
    let mut sc: ScenarioDef = serde_json::from_str(FIVE_SUITE_JSON).expect("parse five_suite_lab");
    sc.id = "nibrt_five_suite_dynamic".to_owned();
    sc.title = "NIBRT 五区动态车间".to_owned();
    configure_doors_and_rooms(&mut sc);
    configure_stations(&mut sc);

    let free_by_suite = collect_suite_walkable_cells(&sc);
    populate_reagents(&mut sc, &free_by_suite);
    populate_slots_and_samples(&mut sc, &free_by_suite, cfg.num_samples);
    populate_workers(&mut sc, &free_by_suite, cfg.num_workers);
    if cfg.with_workflow {
        attach_sample_workflow(&mut sc);
    }
    sc
}

fn configure_doors_and_rooms(sc: &mut ScenarioDef) {
    let airlock_specs = [
        (
            1,
            (18, 25),
            (18, 27),
            Some((17, 25)),
            Some((17, 27)),
            Some(StationId(30)),
        ),
        (
            2,
            (40, 25),
            (40, 27),
            Some((39, 25)),
            Some((39, 27)),
            Some(StationId(30)),
        ),
        (
            3,
            (23, 5),
            (25, 5),
            Some((23, 4)),
            Some((26, 5)),
            Some(StationId(30)),
        ),
        (
            4,
            (26, 6),
            (28, 6),
            Some((25, 6)),
            Some((29, 6)),
            Some(StationId(30)),
        ),
        (
            5,
            (68, 21),
            (68, 23),
            Some((69, 21)),
            Some((67, 23)),
            Some(StationId(30)),
        ),
        (6, (30, 25), (30, 27), Some((29, 25)), Some((29, 27)), None),
    ];
    for (did, a, b, ba, bb, sup) in airlock_specs {
        if let Some(d) = sc.doors.iter_mut().find(|d| d.id == DoorId(did)) {
            d.kind = DoorKind::Airlock;
            d.max_occupants = 1;
            d.traversal_ticks = Some(2);
            d.interlock = Some(InterlockDef {
                side_a: GridPos { x: a.0, y: a.1 },
                side_b: GridPos { x: b.0, y: b.1 },
                bay_a: ba.map(|p| GridPos { x: p.0, y: p.1 }),
                bay_b: bb.map(|p| GridPos { x: p.0, y: p.1 }),
                supply: sup,
            });
        }
    }
    for rz in &mut sc.room_zones {
        if matches!(rz.id.0, 1..=5) {
            rz.min_cleanliness_permille = Some(700);
            rz.shed_per_tick_permille = Some(2);
        }
    }
}

fn configure_stations(sc: &mut ScenarioDef) {
    let process_mode = EquipmentModeSpec {
        load_ticks: 1,
        auto_ticks: 4,
        unload_ticks: 1,
        start_trigger: StartTrigger::ExplicitStart,
        completion_disposition: CompletionDisposition::EjectToOutput,
        family_id: None,
        role: FacilityRole::Process,
    };
    let load_op = OperationDef::Load {
        version: NonZeroU32::new(1).unwrap(),
        container: ContainerKind::StandardTube,
    };
    let svc_normal = ServiceDef {
        spare: Some(ReagentId(3)),
        max_intervals: NonZeroU64::new(8).unwrap(),
        repair_ticks: NonZeroU64::new(2).unwrap(),
        required_skill: SkillMask::NONE,
    };
    let protected_ids = [1u32, 6, 15, 29];
    let active_ids = [1u32, 2, 6, 11, 15, 21, 29];

    for st in std::iter::once(&mut sc.station).chain(sc.extra_stations.iter_mut()) {
        if active_ids.contains(&st.id.0) {
            st.physical_mode = Some(process_mode);
            st.equipment.operation = Some(load_op);
            st.equipment.chamber_condition = Some(StorageCondition::Cold4C);
            st.equipment.service = Some(svc_normal);
        }
        if protected_ids.contains(&st.id.0) {
            st.equipment.room_protection = Some(RoomProtectionDef {
                condition: StorageCondition::Cold4C,
                reserve_ticks: 4,
            });
        }
        if st.id == StationId(30) {
            st.equipment.service = Some(ServiceDef {
                spare: Some(ReagentId(3)),
                max_intervals: NonZeroU64::new(40).unwrap(),
                repair_ticks: NonZeroU64::new(2).unwrap(),
                required_skill: SkillMask::NONE,
            });
        }
    }
}

fn collect_suite_walkable_cells(sc: &ScenarioDef) -> Vec<(RoomId, Vec<GridPos>)> {
    let obs: HashSet<GridPos> = sc.obstacles.iter().copied().collect();
    let door_cells: HashSet<GridPos> = sc.doors.iter().map(|d| d.pos).collect();
    let mut blocked = obs.clone();
    for st in std::iter::once(&sc.station).chain(sc.extra_stations.iter()) {
        blocked.extend(expand_footprint_cells(st.footprint_pos, st.footprint_size));
        blocked.insert(st.interaction_pos);
        blocked.extend(st.extra_interaction_pos.iter().copied());
    }
    for rz in &sc.room_zones {
        for f in &rz.furnishings {
            blocked.extend(expand_footprint_cells(f.pos, f.size));
        }
    }
    for d in &sc.doors {
        blocked.insert(d.pos);
        if let Some(lock) = d.interlock {
            blocked.insert(lock.side_a);
            blocked.insert(lock.side_b);
            if let Some(b) = lock.bay_a {
                blocked.insert(b);
            }
            if let Some(b) = lock.bay_b {
                blocked.insert(b);
            }
        }
    }
    let suites = [
        RoomId(1),
        RoomId(2),
        RoomId(3),
        RoomId(5),
        RoomId(6),
        RoomId(4),
        RoomId(7),
    ];
    suites
        .into_iter()
        .filter_map(|rid| {
            let rz = sc.room_zones.iter().find(|z| z.id == rid)?;
            let mut seen = BTreeSet::new();
            let mut q = VecDeque::from([rz.seed_pos]);
            seen.insert((rz.seed_pos.y, rz.seed_pos.x));
            while let Some(p) = q.pop_front() {
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let np = GridPos {
                        x: p.x + dx,
                        y: p.y + dy,
                    };
                    if sc.room.contains(np)
                        && !obs.contains(&np)
                        && !door_cells.contains(&np)
                        && seen.insert((np.y, np.x))
                    {
                        q.push_back(np);
                    }
                }
            }
            let free: Vec<GridPos> = seen
                .into_iter()
                .map(|(y, x)| GridPos { x, y })
                .filter(|p| !blocked.contains(p))
                .collect();
            Some((rid, free))
        })
        .collect()
}

fn pick_cell(
    free_by_suite: &[(RoomId, Vec<GridPos>)],
    suite_idx: usize,
    offset: usize,
    used: &mut HashSet<GridPos>,
) -> GridPos {
    let (_, cells) = &free_by_suite[suite_idx % free_by_suite.len()];
    for step in 0..cells.len() {
        let cand = cells[(offset + step) % cells.len()];
        if used.insert(cand) {
            return cand;
        }
    }
    for (_, list) in free_by_suite {
        for &cand in list {
            if used.insert(cand) {
                return cand;
            }
        }
    }
    panic!("insufficient free cells in NIBRT suites");
}

fn populate_reagents(sc: &mut ScenarioDef, free_by_suite: &[(RoomId, Vec<GridPos>)]) {
    let mut used = HashSet::new();
    let p1 = pick_cell(free_by_suite, 2, 0, &mut used);
    let p2 = pick_cell(free_by_suite, 3, 0, &mut used);
    let p3 = pick_cell(free_by_suite, 4, 0, &mut used);
    sc.reagents = vec![
        TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "培养基缓冲液".to_owned(),
            stock_pos: p1,
            interaction_pos: p1,
            initial_stock: 120,
            unit_cost_milli: 100,
            container: ContainerKind::MediaCarboy,
            storage_condition: StorageCondition::Ambient,
        },
        TypedReagentSupplyDef {
            id: ReagentId(2),
            name: "纯化洗脱液".to_owned(),
            stock_pos: p2,
            interaction_pos: p2,
            initial_stock: 120,
            unit_cost_milli: 150,
            container: ContainerKind::EluateBag,
            storage_condition: StorageCondition::Cold4C,
        },
        TypedReagentSupplyDef {
            id: ReagentId(3),
            name: "机械密封备件".to_owned(),
            stock_pos: p3,
            interaction_pos: p3,
            initial_stock: 200,
            unit_cost_milli: 250,
            container: ContainerKind::StandardTube,
            storage_condition: StorageCondition::Ambient,
        },
    ];
}

fn populate_slots_and_samples(
    sc: &mut ScenarioDef,
    free_by_suite: &[(RoomId, Vec<GridPos>)],
    num_samples: usize,
) {
    let mut used: HashSet<GridPos> = sc.reagents.iter().map(|r| r.stock_pos).collect();
    sc.storage_slots.clear();
    sc.samples.clear();
    for i in 0..num_samples {
        let suite_idx = i % 5;
        let pos = pick_cell(free_by_suite, suite_idx, 5 + i * 2, &mut used);
        let slot_id = StorageSlotId(i as u32 + 1);
        let room_supplied = suite_idx < 4 && (i % 3 == 0);
        let cond = if i % 4 == 0 {
            StorageCondition::Ambient
        } else {
            StorageCondition::Cold4C
        };
        sc.storage_slots.push(StorageSlotDef {
            id: slot_id,
            name: format!("NIBRT架-{slot_id}"),
            pos,
            interaction_pos: pos,
            storage_condition: cond,
            room_supplied,
            transfer_ticks: 1,
        });
        let protected = (cond == StorageCondition::Cold4C) && (i % 5 == 0);
        sc.samples.push(SampleDef {
            quantity: None,
            id: SampleId(i as u32 + 1),
            name: format!("生物样品-{:03}", i + 1),
            home_slot: slot_id,
            container: if protected {
                ContainerKind::CryoVial
            } else {
                ContainerKind::StandardTube
            },
            storage_condition: cond,
            max_ambient_exposure_ticks: if cond == StorageCondition::Ambient {
                None
            } else {
                Some(8 + (i as u32 % 10))
            },
            container_protection: protected.then_some(StorageCondition::Cold4C),
        });
    }
}

fn populate_workers(
    sc: &mut ScenarioDef,
    free_by_suite: &[(RoomId, Vec<GridPos>)],
    num_workers: usize,
) {
    let roles = [
        WorkerRole::ProcessEngineer,
        WorkerRole::PurificationSpecialist,
        WorkerRole::QcAnalyst,
        WorkerRole::LabTechnician,
    ];
    let mut used: HashSet<GridPos> = sc
        .storage_slots
        .iter()
        .map(|s| s.pos)
        .chain(sc.reagents.iter().map(|r| r.stock_pos))
        .collect();
    sc.worker.pos = pick_cell(free_by_suite, 4, 2, &mut used);
    sc.worker.skills = SkillMask::ALL;
    sc.worker.role = WorkerRole::Generalist;
    sc.extra_workers.clear();
    for idx in 1..num_workers {
        let suite_idx = idx % free_by_suite.len();
        let pos = pick_cell(free_by_suite, suite_idx, 3 + idx * 3, &mut used);
        let shift = if idx % 3 == 0 {
            None
        } else {
            let start = ((idx % 2) as u64) * 80;
            Some(ShiftSchedule {
                cycle_ticks: 200,
                on_duty: vec![ShiftWindow {
                    start_tick: start,
                    end_tick: start + 100,
                }],
            })
        };
        sc.extra_workers.push(WorkerDef {
            id: WorkerId(idx as u32 + 1),
            name: format!("员-{:02}", idx + 1),
            role: roles[idx % roles.len()],
            pos,
            skills: SkillMask::ALL,
            tray_capacity: if idx % 4 == 0 { 2 } else { 1 },
            shift,
            ergonomics: Some(WorkerErgonomics {
                initial_fatigue_permille: 0,
                work_fatigue_per_tick_permille: 8,
                move_fatigue_per_tick_permille: 4,
                sterile_suit_fatigue_bonus_permille: 2,
                idle_recovery_per_tick_permille: 12,
                rest_room_recovery_per_tick_permille: 30,
                rest_threshold_permille: 800,
                resume_threshold_permille: 300,
                enforce_cleanroom_gown: true,
            }),
            training: TrainingProfile::default(),
        });
    }
}

fn attach_sample_workflow(sc: &mut ScenarioDef) {
    sc.initial_tasks = vec![
        InitialTaskDef {
            station_id: StationId(1),
            duration_ticks: Some(2),
            ..Default::default()
        },
        InitialTaskDef {
            station_id: StationId(6),
            duration_ticks: Some(2),
            ..Default::default()
        },
        InitialTaskDef {
            station_id: StationId(29),
            duration_ticks: Some(2),
            ..Default::default()
        },
    ];
}
