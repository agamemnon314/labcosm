use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S16, ScenarioDef, StationDef, WorkerDef};
use crate::StationHoldPolicy;
use crate::catalog::{
    ContainerKind, DoorKind, EquipmentArchetype, FootprintSize, RoomZoneKind, StorageCondition,
    WorkerRole,
};
use crate::environment::{DoorDef, RoomZoneDef};
use crate::ids::{
    BatchOrderId, DoorId, ReagentId, RoomId, SampleId, SkillMask, SopId, StationId, StorageSlotId,
    WorkerId,
};
use crate::job::DispatchPolicy;
use crate::material::{SampleDef, StorageSlotDef, TypedReagentSupplyDef};
use crate::task::{
    BatchOrderDef, CostSpec, FacilityRole, InterruptPolicy, PersonnelSpec, PrecedenceKind,
    ReagentAmount, SopDef, SopEdgeDef, SopFacilityTarget, SopSampleMode, SopStepDef,
    StationBatchSpec, WindowPolicy,
};
use crate::time::SimTick;
use crate::worker::WorkerErgonomics;

fn s16_walls_doors_and_rooms() -> (Vec<GridPos>, Vec<DoorDef>, Vec<RoomZoneDef>) {
    let mut obstacles = Vec::new();
    for y in 0..9 {
        if y != 3 && y != 7 {
            obstacles.push(GridPos { x: 6, y });
        }
    }
    for x in 0..15 {
        if x != 2 && x != 10 {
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
            traversal_ticks: Some(2),
        },
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(2),
            name: "冷库缓冲气闸".to_owned(),
            pos: GridPos { x: 2, y: 6 },
            kind: DoorKind::Airlock,
            traversal_ticks: Some(2),
        },
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(3),
            name: "更衣休整门".to_owned(),
            pos: GridPos { x: 10, y: 6 },
            kind: DoorKind::StandardDoor,
            traversal_ticks: Some(1),
        },
        DoorDef {
            interlock: None,
            max_occupants: 1,
            id: DoorId(4),
            name: "冷库连通门".to_owned(),
            pos: GridPos { x: 6, y: 7 },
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
            initial_cleanliness_permille: 940,
            min_cleanliness_permille: Some(800),
            shed_per_tick_permille: Some(6),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(2),
            name: "C级层析质控间".to_owned(),
            seed_pos: GridPos { x: 8, y: 1 },
            kind: RoomZoneKind::CleanroomGradeC,
            initial_cleanliness_permille: 900,
            min_cleanliness_permille: Some(600),
            shed_per_tick_permille: Some(4),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(3),
            name: "4°C 冷链样本库".to_owned(),
            seed_pos: GridPos { x: 1, y: 7 },
            kind: RoomZoneKind::ColdStorage4C,
            initial_cleanliness_permille: 960,
            min_cleanliness_permille: Some(0),
            shed_per_tick_permille: Some(0),
        },
        RoomZoneDef {
            furnishings: Vec::new(),
            floor_markings: Vec::new(),
            id: RoomId(4),
            name: "办公更衣休整区".to_owned(),
            seed_pos: GridPos { x: 8, y: 7 },
            kind: RoomZoneKind::OfficeRest,
            initial_cleanliness_permille: 920,
            min_cleanliness_permille: Some(0),
            shed_per_tick_permille: Some(0),
        },
    ];
    (obstacles, doors, room_zones)
}

fn s16_stations() -> (StationDef, Vec<StationDef>) {
    let bioreactor = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(1),
        name: "B级 200L 生物反应器".to_owned(),
        archetype: EquipmentArchetype::Bioreactor,
        footprint_pos: GridPos { x: 2, y: 1 },
        footprint_size: FootprintSize::new(2, 2),
        interaction_pos: GridPos { x: 2, y: 3 },
        extra_interaction_pos: vec![GridPos { x: 3, y: 3 }],
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    };
    let cent = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(2),
        name: "冷冻离心机-C".to_owned(),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: GridPos { x: 8, y: 1 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 8, y: 2 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 3,
        batch_spec: StationBatchSpec::default(),
    };
    let akta = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(3),
        name: "AKTA 层析系统".to_owned(),
        archetype: EquipmentArchetype::ChromatographySkid,
        footprint_pos: GridPos { x: 11, y: 1 },
        footprint_size: FootprintSize::new(2, 1),
        interaction_pos: GridPos { x: 11, y: 2 },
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
        name: "UPLC-C 质控仪".to_owned(),
        archetype: EquipmentArchetype::QcAnalyzer,
        footprint_pos: GridPos { x: 12, y: 4 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 12, y: 5 },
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
        name: "GMP 批记录签发台".to_owned(),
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
    (bioreactor, vec![cent, akta, uplc, desk])
}

fn s16_workers() -> (WorkerDef, Vec<WorkerDef>) {
    let w1 = WorkerDef {
        training: Default::default(),
        id: WorkerId(1),
        name: "无菌工艺师陈澄".to_owned(),
        role: WorkerRole::ProcessEngineer,
        pos: GridPos { x: 4, y: 7 },
        skills: SkillMask::UPSTREAM,
        tray_capacity: 2,
        shift: None,
        ergonomics: Some(WorkerErgonomics {
            initial_fatigue_permille: 500,
            work_fatigue_per_tick_permille: 28,
            move_fatigue_per_tick_permille: 12,
            sterile_suit_fatigue_bonus_permille: 12,
            idle_recovery_per_tick_permille: 10,
            rest_room_recovery_per_tick_permille: 55,
            rest_threshold_permille: 750,
            resume_threshold_permille: 200,
            enforce_cleanroom_gown: true,
        }),
    };
    let w2 = WorkerDef {
        training: Default::default(),
        id: WorkerId(2),
        name: "纯化专员林岚".to_owned(),
        role: WorkerRole::PurificationSpecialist,
        pos: GridPos { x: 9, y: 3 },
        skills: SkillMask::PURIFICATION,
        tray_capacity: 2,
        shift: None,
        ergonomics: Some(WorkerErgonomics {
            initial_fatigue_permille: 180,
            work_fatigue_per_tick_permille: 12,
            move_fatigue_per_tick_permille: 6,
            sterile_suit_fatigue_bonus_permille: 8,
            idle_recovery_per_tick_permille: 12,
            rest_room_recovery_per_tick_permille: 50,
            rest_threshold_permille: 820,
            resume_threshold_permille: 200,
            enforce_cleanroom_gown: true,
        }),
    };
    let w3 = WorkerDef {
        training: Default::default(),
        id: WorkerId(3),
        name: "质控员周舟".to_owned(),
        role: WorkerRole::QcAnalyst,
        pos: GridPos { x: 11, y: 7 },
        skills: SkillMask::ANALYTICAL,
        tray_capacity: 2,
        shift: None,
        ergonomics: Some(WorkerErgonomics {
            initial_fatigue_permille: 140,
            work_fatigue_per_tick_permille: 10,
            move_fatigue_per_tick_permille: 5,
            sterile_suit_fatigue_bonus_permille: 6,
            idle_recovery_per_tick_permille: 12,
            rest_room_recovery_per_tick_permille: 50,
            rest_threshold_permille: 820,
            resume_threshold_permille: 200,
            enforce_cleanroom_gown: true,
        }),
    };
    (w1, vec![w2, w3])
}

fn s16_step(
    key: u32,
    name: &str,
    target: SopFacilityTarget,
    skills: SkillMask,
    sample_mode: SopSampleMode,
    timings: (u64, u64, u64),
    priority: i32,
) -> SopStepDef {
    SopStepDef {
        key,
        name: name.to_owned(),
        role: FacilityRole::Process,
        target,
        family_id: None,
        personnel: PersonnelSpec {
            worker_count: 1,
            required_skills: skills,
            attention_permille: 1000,
        },
        sample_mode,
        consumes: Vec::new(),
        produces: Vec::new(),
        work_ticks: timings.0,
        auto_ticks: timings.1,
        unload_ticks: timings.2,
        hold_policy: StationHoldPolicy::ReleaseOnEnd,
        interrupt_policy: InterruptPolicy::NonPreemptive,
        cost: CostSpec {
            fixed_cost_milli: 20,
            facility_rate_milli_per_tick: 2,
            labor_rate_milli_per_tick: 4,
            tardiness_penalty_milli_per_tick: 0,
            priority,
        },
    }
}

fn s16_sop_catalog() -> Vec<SopDef> {
    let edges = [(1, 2), (2, 3), (3, 4), (4, 5)]
        .into_iter()
        .map(|(from_step, to_step)| SopEdgeDef {
            from_step,
            to_step,
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        })
        .collect();
    let mut step1 = s16_step(
        1,
        "B级无菌接种培养",
        SopFacilityTarget::Archetype {
            archetype: EquipmentArchetype::Bioreactor,
        },
        SkillMask::UPSTREAM,
        SopSampleMode::None,
        (3, 2, 0),
        25,
    );
    step1.consumes.push(ReagentAmount {
        reagent_id: ReagentId(1),
        amount: 1,
    });
    vec![SopDef {
        id: SopId(1),
        name: "无菌更衣与冷链纯化放行 SOP".to_owned(),
        sample_slots: 1,
        steps: vec![
            step1,
            s16_step(
                2,
                "C级冷冻离心澄清",
                SopFacilityTarget::Archetype {
                    archetype: EquipmentArchetype::Centrifuge,
                },
                SkillMask::PURIFICATION,
                SopSampleMode::FromStorage { sample_slot: 0 },
                (1, 2, 1),
                22,
            ),
            s16_step(
                3,
                "AKTA 层析精纯",
                SopFacilityTarget::Archetype {
                    archetype: EquipmentArchetype::ChromatographySkid,
                },
                SkillMask::PURIFICATION,
                SopSampleMode::None,
                (1, 2, 0),
                18,
            ),
            s16_step(
                4,
                "UPLC-C 质控检定",
                SopFacilityTarget::Archetype {
                    archetype: EquipmentArchetype::QcAnalyzer,
                },
                SkillMask::ANALYTICAL,
                SopSampleMode::None,
                (2, 0, 0),
                14,
            ),
            s16_step(
                5,
                "GMP 批记录签发",
                SopFacilityTarget::Archetype {
                    archetype: EquipmentArchetype::ReportDesk,
                },
                SkillMask::ANALYTICAL,
                SopSampleMode::None,
                (1, 0, 0),
                10,
            ),
        ],
        edges,
    }]
}

impl ScenarioDef {
    /// S16 flagship 5M1E complete facility with cleanroom gowning dwell and rest-zone fatigue hysteresis.
    #[must_use]
    pub fn s16_gowning_and_fatigue_lab_default() -> Self {
        let (obstacles, doors, room_zones) = s16_walls_doors_and_rooms();
        let (station, extra_stations) = s16_stations();
        let (worker, extra_workers) = s16_workers();
        let storage_slots = vec![
            StorageSlotDef {
                room_supplied: false,
                transfer_ticks: 1,
                id: StorageSlotId(1),
                name: "4°C 冷链样本位 A".to_owned(),
                pos: GridPos { x: 1, y: 8 },
                interaction_pos: GridPos { x: 1, y: 7 },
                storage_condition: StorageCondition::Cold4C,
            },
            StorageSlotDef {
                room_supplied: false,
                transfer_ticks: 1,
                id: StorageSlotId(2),
                name: "4°C 冷链样本位 B".to_owned(),
                pos: GridPos { x: 3, y: 8 },
                interaction_pos: GridPos { x: 3, y: 7 },
                storage_condition: StorageCondition::Cold4C,
            },
        ];
        let samples = vec![
            SampleDef {
                quantity: None,
                id: SampleId(1),
                name: "冷藏原液 S1".to_owned(),
                home_slot: StorageSlotId(1),
                container: ContainerKind::CryoVial,
                storage_condition: StorageCondition::Cold4C,
                max_ambient_exposure_ticks: Some(70),
                container_protection: None,
            },
            SampleDef {
                quantity: None,
                id: SampleId(2),
                name: "冷藏原液 S2".to_owned(),
                home_slot: StorageSlotId(2),
                container: ContainerKind::CryoVial,
                storage_condition: StorageCondition::Cold4C,
                max_ambient_exposure_ticks: Some(70),
                container_protection: None,
            },
        ];
        let reagents = vec![TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "CDM 培养基".to_owned(),
            stock_pos: GridPos { x: 5, y: 8 },
            interaction_pos: GridPos { x: 5, y: 7 },
            initial_stock: 6,
            unit_cost_milli: 200,
            container: ContainerKind::MediaCarboy,
            storage_condition: StorageCondition::Cold4C,
        }];
        Self {
            schema_version: SCENARIO_SCHEMA_S16.to_owned(),
            id: "s16-gowning-and-fatigue-lab".to_owned(),
            title: "S16 洁净更衣分段驻留与疲劳休整闭环".to_owned(),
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
            task_graph: None,
            sops: s16_sop_catalog(),
            batch_orders: vec![
                BatchOrderDef {
                    id: BatchOrderId(1),
                    name: "LOT-G16A".to_owned(),
                    sop_id: SopId(1),
                    samples: vec![SampleId(1)],
                    release_tick: SimTick(0),
                    due_tick: None,
                    priority_offset: 10,
                },
                BatchOrderDef {
                    id: BatchOrderId(2),
                    name: "LOT-G16B".to_owned(),
                    sop_id: SopId(1),
                    samples: vec![SampleId(2)],
                    release_tick: SimTick(3),
                    due_tick: None,
                    priority_offset: 0,
                },
            ],
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
        }
    }
}
