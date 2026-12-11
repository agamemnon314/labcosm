use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S13, ScenarioDef, StationDef, WorkerDef};
use crate::catalog::{
    ContainerKind, EquipmentArchetype, FootprintSize, StorageCondition, WorkerRole,
};
use crate::ids::{
    FamilyId, ReagentId, SampleId, SkillMask, StationId, StorageSlotId, TaskId, WorkerId,
};
use crate::job::DispatchPolicy;
use crate::material::{SampleDef, StorageSlotDef, TypedReagentSupplyDef};
use crate::task::{
    AtomicTaskSpec, BatchDemand, CostSpec, FacilityRole, FacilitySpec, FacilityTarget,
    InterruptPolicy, MaterialSpec, PersonnelSpec, PrecedenceEdge, PrecedenceKind, ReagentAmount,
    SampleFlowSpec, StationBatchSpec, StationHoldPolicy, TaskGraphDef, TaskNodeDef, TimeSpec,
    WindowPolicy,
};
use crate::time::SimTick;

fn s13_stations() -> (StationDef, Vec<StationDef>) {
    let bioreactor = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(1),
        name: "200L 生物反应器".to_owned(),
        archetype: EquipmentArchetype::Bioreactor,
        footprint_pos: GridPos { x: 3, y: 2 },
        footprint_size: FootprintSize::new(2, 2),
        interaction_pos: GridPos { x: 3, y: 4 },
        extra_interaction_pos: vec![GridPos { x: 4, y: 4 }],
        default_check_duration_ticks: 4,
        default_auto_setup_ticks: 2,
        default_auto_run_ticks: 5,
        batch_spec: StationBatchSpec::default(),
    };
    let akta = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(2),
        name: "AKTA 层析纯化系统".to_owned(),
        archetype: EquipmentArchetype::ChromatographySkid,
        footprint_pos: GridPos { x: 7, y: 2 },
        footprint_size: FootprintSize::new(2, 1),
        interaction_pos: GridPos { x: 7, y: 3 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            max_cycles_before_cip: 2,
            family_setup_ticks: 1,
            ..StationBatchSpec::default()
        },
    };
    let centrifuge = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(3),
        name: "冷冻离心机".to_owned(),
        archetype: EquipmentArchetype::Centrifuge,
        footprint_pos: GridPos { x: 10, y: 2 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 10, y: 3 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 3,
        batch_spec: StationBatchSpec::default(),
    };
    let uplc = StationDef {
        physical_mode: None,
        required_skills: None,
        equipment: Default::default(),
        id: StationId(4),
        name: "UPLC-A 质控仪".to_owned(),
        archetype: EquipmentArchetype::QcAnalyzer,
        footprint_pos: GridPos { x: 12, y: 2 },
        footprint_size: FootprintSize::ONE,
        interaction_pos: GridPos { x: 12, y: 3 },
        extra_interaction_pos: Vec::new(),
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec::default(),
    };
    (bioreactor, vec![akta, centrifuge, uplc])
}

fn s13_workers() -> (WorkerDef, Vec<WorkerDef>) {
    let w1 = WorkerDef {
        training: Default::default(),
        id: WorkerId(1),
        name: "工艺师陈澄".to_owned(),
        role: WorkerRole::ProcessEngineer,
        pos: GridPos { x: 2, y: 5 },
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
        pos: GridPos { x: 6, y: 5 },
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
        pos: GridPos { x: 11, y: 5 },
        skills: SkillMask::ALL,
        tray_capacity: 2,
        shift: None,
        ergonomics: None,
    };
    (w1, vec![w2, w3])
}

fn s13_materials() -> (
    Vec<StorageSlotDef>,
    Vec<SampleDef>,
    Vec<TypedReagentSupplyDef>,
) {
    let slots = vec![
        StorageSlotDef {
            room_supplied: false,
            transfer_ticks: 1,
            id: StorageSlotId(1),
            name: "4°C 冷藏架".to_owned(),
            pos: GridPos { x: 1, y: 6 },
            interaction_pos: GridPos { x: 1, y: 5 },
            storage_condition: StorageCondition::Cold4C,
        },
        StorageSlotDef {
            room_supplied: false,
            transfer_ticks: 1,
            id: StorageSlotId(2),
            name: "收获液暂存架".to_owned(),
            pos: GridPos { x: 2, y: 6 },
            interaction_pos: GridPos { x: 2, y: 5 },
            storage_condition: StorageCondition::Ambient,
        },
    ];
    let samples = vec![
        SampleDef {
            quantity: None,
            id: SampleId(1),
            name: "96孔板 SEED-01".to_owned(),
            home_slot: StorageSlotId(1),
            container: ContainerKind::WellPlate96,
            storage_condition: StorageCondition::Cold4C,
            max_ambient_exposure_ticks: None,
            container_protection: None,
        },
        SampleDef {
            quantity: None,
            id: SampleId(2),
            name: "洗脱液 ELU-02".to_owned(),
            home_slot: StorageSlotId(2),
            container: ContainerKind::EluateBag,
            storage_condition: StorageCondition::Ambient,
            max_ambient_exposure_ticks: None,
            container_protection: None,
        },
    ];
    let reagents = vec![
        TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "CDM 培养基".to_owned(),
            stock_pos: GridPos { x: 1, y: 2 },
            interaction_pos: GridPos { x: 1, y: 3 },
            initial_stock: 6,
            unit_cost_milli: 25,
            container: ContainerKind::MediaCarboy,
            storage_condition: StorageCondition::Cold4C,
        },
        TypedReagentSupplyDef {
            id: ReagentId(2),
            name: "PBS 缓冲液".to_owned(),
            stock_pos: GridPos { x: 11, y: 6 },
            interaction_pos: GridPos { x: 11, y: 5 },
            initial_stock: 4,
            unit_cost_milli: 15,
            container: ContainerKind::MediaCarboy,
            storage_condition: StorageCondition::Ambient,
        },
    ];
    (slots, samples, reagents)
}

fn s13_t1_bioreactor() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(1),
        name: "反应器双人协同接种".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::Process,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec {
                worker_count: 2,
                required_skills: SkillMask::ALL,
                attention_permille: 1000,
            },
            material: MaterialSpec {
                consumes: vec![ReagentAmount {
                    reagent_id: ReagentId(1),
                    amount: 2,
                }],
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::None,
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 4,
                auto_ticks: 5,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 100,
                facility_rate_milli_per_tick: 12,
                labor_rate_milli_per_tick: 6,
                tardiness_penalty_milli_per_tick: 0,
                priority: 20,
            },
        }),
    }
}

fn s13_t2_akta() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(2),
        name: "AKTA 层析纯化".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(2),
                },
                hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                family_id: Some(FamilyId(1)),
                role: FacilityRole::Process,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec {
                consumes: vec![ReagentAmount {
                    reagent_id: ReagentId(2),
                    amount: 1,
                }],
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(2),
                    source_station: None,
                    followup: None,
                },
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 2,
                auto_ticks: 4,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 80,
                facility_rate_milli_per_tick: 10,
                labor_rate_milli_per_tick: 5,
                tardiness_penalty_milli_per_tick: 0,
                priority: 15,
            },
        }),
    }
}

fn s13_t3_centrifuge() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(3),
        name: "SEED-01 冷冻离心".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(3),
                },
                hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                family_id: None,
                role: FacilityRole::Process,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec {
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(1),
                    source_station: None,
                    followup: None,
                },
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 2,
                auto_ticks: 3,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 50,
                facility_rate_milli_per_tick: 8,
                labor_rate_milli_per_tick: 5,
                tardiness_penalty_milli_per_tick: 0,
                priority: 12,
            },
        }),
    }
}

fn s13_t4_uplc() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(4),
        name: "UPLC-A 放行质控".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(4),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::Process,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 3,
                auto_ticks: 0,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 40,
                facility_rate_milli_per_tick: 6,
                labor_rate_milli_per_tick: 5,
                tardiness_penalty_milli_per_tick: 0,
                priority: 10,
            },
        }),
    }
}

fn s13_t5_report() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(5),
        name: "工艺批记录复核".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound {
                    work_pos: Some(GridPos { x: 9, y: 6 }),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::Process,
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
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 20,
                facility_rate_milli_per_tick: 0,
                labor_rate_milli_per_tick: 4,
                tardiness_penalty_milli_per_tick: 0,
                priority: 8,
            },
        }),
    }
}

fn s13_edge(from: u64, to: u64, kind: PrecedenceKind) -> PrecedenceEdge {
    PrecedenceEdge {
        from: TaskId(from),
        to: TaskId(to),
        kind,
        min_lag: 0,
        max_lag: None,
        window_policy: WindowPolicy::HardExpire,
    }
}

fn s13_task_graph() -> TaskGraphDef {
    let root = TaskNodeDef::Composite {
        id: TaskId(100),
        name: "200L 生物工艺多机协同批次".to_owned(),
        parent_id: None,
        children: vec![TaskId(1), TaskId(2), TaskId(3), TaskId(4), TaskId(5)],
        optional: false,
    };
    let mut e13 = s13_edge(1, 3, PrecedenceKind::StartToStart);
    e13.min_lag = 2;
    let edges = vec![
        s13_edge(1, 2, PrecedenceKind::EndToStart),
        e13,
        s13_edge(2, 4, PrecedenceKind::EndToStart),
        s13_edge(3, 4, PrecedenceKind::EndToStart),
        s13_edge(4, 5, PrecedenceKind::EndToStart),
    ];
    TaskGraphDef {
        nodes: vec![
            root,
            s13_t1_bioreactor(),
            s13_t2_akta(),
            s13_t3_centrifuge(),
            s13_t4_uplc(),
            s13_t5_report(),
        ],
        edges,
    }
}

impl ScenarioDef {
    /// S13 flagship workshop: 5M1E catalog archetypes + `2×2` dual-port Bioreactor + `2×1` AKTA.
    #[must_use]
    pub fn s13_multicell_bioreactor_lab_default() -> Self {
        let (worker, extra_workers) = s13_workers();
        let (station, extra_stations) = s13_stations();
        let (storage_slots, samples, reagents) = s13_materials();
        Self {
            schema_version: SCENARIO_SCHEMA_S13.to_owned(),
            id: "s13-multicell-bioreactor-lab".to_owned(),
            title: "S13 多格设备原型与双操作位协同工艺车间".to_owned(),
            room: RoomRect {
                width: 14,
                height: 9,
            },
            worker,
            extra_workers,
            station,
            extra_stations,
            obstacles: vec![
                GridPos { x: 6, y: 1 },
                GridPos { x: 6, y: 2 },
                GridPos { x: 6, y: 3 },
            ],
            storage_slots,
            samples,
            reagent: None,
            reagents,
            initial_tasks: Vec::new(),
            task_graph: Some(s13_task_graph()),
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }
}
