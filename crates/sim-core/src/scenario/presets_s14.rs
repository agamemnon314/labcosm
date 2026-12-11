use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S14, ScenarioDef, StationDef, WorkerDef};
use crate::StationHoldPolicy;
use crate::catalog::{
    ContainerKind, DoorKind, EquipmentArchetype, FootprintSize, RoomZoneKind, StorageCondition,
    WorkerRole,
};
use crate::environment::{DoorDef, RoomZoneDef};
use crate::ids::{
    DoorId, FamilyId, ReagentId, RoomId, SampleId, SkillMask, StationId, StorageSlotId, TaskId,
    WorkerId,
};
use crate::job::DispatchPolicy;
use crate::material::{SampleDef, StorageSlotDef, TypedReagentSupplyDef};
use crate::task::{
    AtomicTaskSpec, BatchDemand, CostSpec, FacilityRole, FacilitySpec, FacilityTarget,
    InterruptPolicy, MaterialSpec, PersonnelSpec, PrecedenceEdge, PrecedenceKind, StationBatchSpec,
    TaskGraphDef, TaskNodeDef, TimeSpec, WindowPolicy,
};
use crate::time::SimTick;

fn s14_walls_doors_and_rooms() -> (Vec<GridPos>, Vec<DoorDef>, Vec<RoomZoneDef>) {
    let mut obstacles = Vec::new();
    for y in 0..9 {
        if y != 3 && y != 6 {
            obstacles.push(GridPos { x: 6, y });
        }
    }
    for x in 0..15 {
        if x != 2 && x != 11 {
            obstacles.push(GridPos { x, y: 6 });
        }
    }
    let doors = vec![
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(1),
            name: "B/C 互锁气闸".to_owned(),
            pos: GridPos { x: 6, y: 3 },
            kind: DoorKind::Airlock,
            traversal_ticks: Some(3),
        },
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(2),
            name: "冷库风幕气闸".to_owned(),
            pos: GridPos { x: 2, y: 6 },
            kind: DoorKind::Airlock,
            traversal_ticks: Some(3),
        },
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(3),
            name: "质控传递门".to_owned(),
            pos: GridPos { x: 11, y: 6 },
            kind: DoorKind::StandardDoor,
            traversal_ticks: Some(1),
        },
    ];
    let room_zones = vec![
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(1),
            name: "B级无菌发酵间".to_owned(),
            seed_pos: GridPos { x: 1, y: 1 },
            kind: RoomZoneKind::CleanroomGradeB,
            initial_cleanliness_permille: 830,
            min_cleanliness_permille: Some(800),
            shed_per_tick_permille: Some(20),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(2),
            name: "C级层析纯化间".to_owned(),
            seed_pos: GridPos { x: 8, y: 1 },
            kind: RoomZoneKind::CleanroomGradeC,
            initial_cleanliness_permille: 760,
            min_cleanliness_permille: Some(600),
            shed_per_tick_permille: Some(10),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(3),
            name: "4°C 冷库物料间".to_owned(),
            seed_pos: GridPos { x: 1, y: 7 },
            kind: RoomZoneKind::ColdStorage4C,
            initial_cleanliness_permille: 950,
            min_cleanliness_permille: Some(0),
            shed_per_tick_permille: Some(5),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(4),
            name: "质控与办公区".to_owned(),
            seed_pos: GridPos { x: 9, y: 7 },
            kind: RoomZoneKind::OfficeRest,
            initial_cleanliness_permille: 900,
            min_cleanliness_permille: Some(0),
            shed_per_tick_permille: Some(0),
        },
    ];
    (obstacles, doors, room_zones)
}

fn s14_stations() -> (StationDef, Vec<StationDef>) {
    let bioreactor = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(1),
        name: "200L 生物反应器".to_owned(),
        archetype: EquipmentArchetype::Bioreactor,
        footprint_pos: GridPos { x: 2, y: 1 },
        footprint_size: FootprintSize::new(2, 2),
        interaction_pos: GridPos { x: 2, y: 3 },
        extra_interaction_pos: vec![GridPos { x: 3, y: 3 }],
        default_check_duration_ticks: 3,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec::default(),
    };
    let akta = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(2),
        name: "AKTA 层析系统".to_owned(),
        archetype: EquipmentArchetype::ChromatographySkid,
        footprint_pos: GridPos { x: 8, y: 2 },
        footprint_size: FootprintSize::new(2, 1),
        interaction_pos: GridPos { x: 8, y: 3 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 3,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 3,
        batch_spec: StationBatchSpec::default(),
    };
    let centrifuge = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(3),
        name: "冷冻离心机".to_owned(),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: GridPos { x: 12, y: 2 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 12, y: 3 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    };
    let uplc = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(4),
        name: "UPLC-A 质控仪".to_owned(),
        archetype: EquipmentArchetype::QcAnalyzer,
        footprint_pos: GridPos { x: 9, y: 7 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 9, y: 8 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    };
    let desk = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(5),
        name: "GMP 批记录台".to_owned(),
        archetype: EquipmentArchetype::ReportDesk,
        footprint_pos: GridPos { x: 13, y: 7 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 13, y: 8 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 1,
        batch_spec: StationBatchSpec::default(),
    };
    (bioreactor, vec![akta, centrifuge, uplc, desk])
}

fn s14_workers() -> (WorkerDef, Vec<WorkerDef>) {
    let w1 = WorkerDef {
        training: Default::default(),
        id: WorkerId(1),
        name: "发酵工艺师陈澄".to_owned(),
        role: WorkerRole::ProcessEngineer,
        pos: GridPos { x: 1, y: 3 },
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    };
    let w2 = WorkerDef {
        training: Default::default(),
        id: WorkerId(2),
        name: "纯化专员林岚".to_owned(),
        role: WorkerRole::PurificationSpecialist,
        pos: GridPos { x: 5, y: 3 },
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    };
    let w3 = WorkerDef {
        training: Default::default(),
        id: WorkerId(3),
        name: "质控员周舟".to_owned(),
        role: WorkerRole::QcAnalyst,
        pos: GridPos { x: 10, y: 4 },
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    };
    (w1, vec![w2, w3])
}

fn s14_edge(from: u64, to: u64) -> PrecedenceEdge {
    PrecedenceEdge {
        from: TaskId(from),
        to: TaskId(to),
        kind: PrecedenceKind::EndToStart,
        min_lag: 0,
        max_lag: None,
        window_policy: WindowPolicy::HardExpire,
    }
}

fn s14_station_node(
    id: u64,
    name: &str,
    sid: u32,
    workers: u8,
    work_ticks: u64,
    auto_ticks: u64,
    priority: i32,
) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: name.to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(sid),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: Some(FamilyId(1)),
                role: FacilityRole::Process,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec {
                worker_count: workers,
                required_skills: SkillMask::ALL,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks,
                auto_ticks,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 40,
                facility_rate_milli_per_tick: 8,
                labor_rate_milli_per_tick: 5,
                tardiness_penalty_milli_per_tick: 0,
                priority,
            },
        }),
    }
}

fn s14_task_graph() -> TaskGraphDef {
    let root = TaskNodeDef::Composite {
        id: TaskId(100),
        name: "B/C 级多房间协同与洁净闭环批次".to_owned(),
        parent_id: None,
        children: vec![
            TaskId(1),
            TaskId(2),
            TaskId(3),
            TaskId(4),
            TaskId(5),
            TaskId(6),
            TaskId(7),
        ],
        optional: false,
    };
    let sanitize_rm1 = TaskNodeDef::Atomic {
        id: TaskId(3),
        name: "B级区洁净消杀".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound {
                    work_pos: Some(GridPos { x: 1, y: 4 }),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::RoomSanitize,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 2,
                auto_ticks: 0,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 30,
                facility_rate_milli_per_tick: 0,
                labor_rate_milli_per_tick: 4,
                tardiness_penalty_milli_per_tick: 0,
                priority: 22,
            },
        }),
    };
    let mut t7_centrifuge = s14_station_node(7, "C级离心澄清准备", 3, 1, 2, 0, 18);
    if let TaskNodeDef::Atomic {
        ref mut assigned_worker,
        ..
    } = t7_centrifuge
    {
        *assigned_worker = Some(WorkerId(2));
    }
    let edges = vec![
        s14_edge(1, 3),
        s14_edge(1, 2),
        s14_edge(3, 2),
        s14_edge(1, 7),
        s14_edge(2, 4),
        s14_edge(7, 4),
        s14_edge(4, 5),
        s14_edge(5, 6),
    ];
    TaskGraphDef {
        nodes: vec![
            root,
            s14_station_node(1, "B级反应器协同接种", 1, 2, 3, 0, 25),
            s14_station_node(2, "B级反应器收获排液", 1, 1, 2, 2, 20),
            sanitize_rm1,
            t7_centrifuge,
            s14_station_node(4, "C级层析纯化捕获", 2, 1, 2, 2, 16),
            s14_station_node(5, "UPLC-A 放行检测", 4, 1, 2, 0, 12),
            s14_station_node(6, "GMP 批记录复核", 5, 1, 2, 0, 10),
        ],
        edges,
    }
}

impl ScenarioDef {
    /// S14 flagship multi-room facility (`RM1..RM4`, `DR1..DR3` airlocks, active shedding + RoomSanitize loop).
    #[must_use]
    pub fn s14_cleanroom_airlock_lab_default() -> Self {
        let (obstacles, doors, room_zones) = s14_walls_doors_and_rooms();
        let (station, extra_stations) = s14_stations();
        let (worker, extra_workers) = s14_workers();
        let storage_slots = vec![StorageSlotDef {
            room_supplied: false,
            transfer_ticks: 1,
            id: StorageSlotId(1),
            name: "4°C 细胞种子库".to_owned(),
            pos: GridPos { x: 1, y: 8 },
            interaction_pos: GridPos { x: 1, y: 7 },
            storage_condition: StorageCondition::Cold4C,
        }];
        let samples = vec![SampleDef {
            quantity: None,
            id: SampleId(1),
            name: "96孔板 SEED-01".to_owned(),
            home_slot: StorageSlotId(1),
            container: ContainerKind::WellPlate96,
            storage_condition: StorageCondition::Cold4C,
            max_ambient_exposure_ticks: None,
            container_protection: None,
        }];
        let reagents = vec![TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "CDM 培养基".to_owned(),
            stock_pos: GridPos { x: 4, y: 8 },
            interaction_pos: GridPos { x: 4, y: 7 },
            initial_stock: 4,
            unit_cost_milli: 200,
            container: ContainerKind::MediaCarboy,
            storage_condition: StorageCondition::Cold4C,
        }];
        Self {
            schema_version: SCENARIO_SCHEMA_S14.to_owned(),
            id: "s14-cleanroom-airlock-lab".to_owned(),
            title: "S14 多房间洁净区、气闸通行与消杀闭环".to_owned(),
            room: RoomRect {
                width: 15,
                height: 9,
            },
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles,
            doors,
            room_zones,
            storage_slots,
            samples,
            reagent: None,
            reagents,
            initial_tasks: Vec::new(),
            task_graph: Some(s14_task_graph()),
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
        }
    }
}
