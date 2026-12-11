use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, StationDef, WorkerDef};
use crate::ids::{
    FamilyId, ReagentId, SampleId, SkillMask, StationId, StorageSlotId, TaskId, WorkerId,
};
use crate::material::{SampleDef, StorageSlotDef, TypedReagentSupplyDef};
use crate::task::{
    AtomicTaskSpec, AvailabilityMode, BatchDemand, BatchProcessMode, CostSpec, FacilityRole,
    FacilitySpec, FacilityTarget, InterruptPolicy, MaterialSpec, PersonnelSpec, PrecedenceEdge,
    PrecedenceKind, ReagentAmount, SampleFlowSpec, StationBatchSpec, StationHoldPolicy,
    TaskGraphDef, TaskNodeDef, TimeSpec, WindowPolicy,
};
use crate::time::SimTick;

fn flagship_stations() -> (StationDef, Vec<StationDef>) {
    let s1 = StationDef {
        id: StationId(1),
        name: "配液混合台-01".to_owned(),
        footprint_pos: GridPos { x: 2, y: 1 },
        interaction_pos: GridPos { x: 2, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        ..StationDef::default()
    };
    let s2 = StationDef {
        id: StationId(2),
        name: "冷冻离心机 (p-batch)".to_owned(),
        footprint_pos: GridPos { x: 5, y: 1 },
        interaction_pos: GridPos { x: 5, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::ParallelBatch,
            capacity_units: 3,
            max_cycles_before_cip: 0,
            family_setup_ticks: 0,
        },
        ..StationDef::default()
    };
    let s3 = StationDef {
        id: StationId(3),
        name: "AKTA 层析系统 (CIP)".to_owned(),
        footprint_pos: GridPos { x: 8, y: 1 },
        interaction_pos: GridPos { x: 8, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::Single,
            capacity_units: 1,
            max_cycles_before_cip: 2,
            family_setup_ticks: 1,
        },
        ..StationDef::default()
    };
    let s4 = StationDef {
        id: StationId(4),
        name: "UPLC-A 质控仪 (s-batch)".to_owned(),
        footprint_pos: GridPos { x: 10, y: 1 },
        interaction_pos: GridPos { x: 10, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::SerialBatch {
                availability: AvailabilityMode::ItemAvailability,
            },
            capacity_units: 3,
            max_cycles_before_cip: 0,
            family_setup_ticks: 2,
        },
        ..StationDef::default()
    };
    (s1, vec![s2, s3, s4])
}

fn flagship_composites() -> Vec<TaskNodeDef> {
    vec![
        TaskNodeDef::Composite {
            id: TaskId(100),
            name: "S11.3 单抗下游生物工艺全流程".to_owned(),
            parent_id: None,
            children: vec![TaskId(101), TaskId(102), TaskId(103), TaskId(11)],
            optional: false,
        },
        TaskNodeDef::Composite {
            id: TaskId(101),
            name: "配液与 3 管 p-batch 离心收获".to_owned(),
            parent_id: Some(TaskId(100)),
            children: vec![TaskId(1), TaskId(2), TaskId(3), TaskId(4)],
            optional: false,
        },
        TaskNodeDef::Composite {
            id: TaskId(102),
            name: "双轮 AKTA 纯化与强制碱洗 CIP".to_owned(),
            parent_id: Some(TaskId(100)),
            children: vec![TaskId(5), TaskId(6), TaskId(7)],
            optional: false,
        },
        TaskNodeDef::Composite {
            id: TaskId(103),
            name: "3 样本 s-batch UPLC 序列质控".to_owned(),
            parent_id: Some(TaskId(100)),
            children: vec![TaskId(8), TaskId(9), TaskId(10)],
            optional: false,
        },
    ]
}

fn flagship_prep_centrifuge_nodes() -> Vec<TaskNodeDef> {
    let mut nodes = vec![flagship_prep_node()];
    nodes.extend(flagship_centrifuge_nodes());
    nodes
}

fn flagship_prep_node() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(1),
        name: "配制平衡 PBS 缓冲液".to_owned(),
        parent_id: Some(TaskId(101)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::UPSTREAM,
                attention_permille: 1000,
            },
            material: MaterialSpec {
                consumes: vec![ReagentAmount {
                    reagent_id: ReagentId(1),
                    amount: 2,
                }],
                produces: vec![ReagentAmount {
                    reagent_id: ReagentId(2),
                    amount: 2,
                }],
                sample_flow: SampleFlowSpec::None,
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 2,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 600,
                facility_rate_milli_per_tick: 80,
                labor_rate_milli_per_tick: 40,
                ..CostSpec::default()
            },
        }),
    }
}

fn flagship_centrifuge_nodes() -> Vec<TaskNodeDef> {
    let mut nodes = Vec::new();
    for (idx, smp_id) in [(2u64, 1u32), (3, 2), (4, 3)] {
        nodes.push(TaskNodeDef::Atomic {
            id: TaskId(idx),
            name: format!("p-batch 离心收获 SMP{smp_id}"),
            parent_id: Some(TaskId(101)),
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
                    batch: BatchDemand {
                        units: 1,
                        min_batch_units: 3,
                        max_wait_ticks: Some(6),
                    },
                },
                personnel: PersonnelSpec {
                    worker_count: 1,
                    required_skills: SkillMask::PURIFICATION,
                    attention_permille: 1000,
                },
                material: MaterialSpec {
                    consumes: Vec::new(),
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(smp_id),
                        source_station: None,
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 1,
                    auto_ticks: 4,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec {
                    fixed_cost_milli: 500,
                    facility_rate_milli_per_tick: 90,
                    labor_rate_milli_per_tick: 40,
                    priority: 1,
                    ..CostSpec::default()
                },
            }),
        });
    }
    nodes
}

fn flagship_akta_cip_nodes() -> Vec<TaskNodeDef> {
    let mut nodes = Vec::new();
    for (tid, smp_id) in [(5u64, 1u32), (6, 2)] {
        nodes.push(TaskNodeDef::Atomic {
            id: TaskId(tid),
            name: format!("AKTA 纯化洗脱 SMP{smp_id}"),
            parent_id: Some(TaskId(102)),
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(3),
                    },
                    hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                    family_id: Some(FamilyId(2)),
                    role: FacilityRole::Process,
                    batch: BatchDemand::default(),
                },
                personnel: PersonnelSpec {
                    worker_count: 1,
                    required_skills: SkillMask::PURIFICATION,
                    attention_permille: 1000,
                },
                material: MaterialSpec {
                    consumes: vec![ReagentAmount {
                        reagent_id: ReagentId(2),
                        amount: 1,
                    }],
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(smp_id),
                        source_station: Some(StationId(2)),
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 1,
                    auto_ticks: 2,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec {
                    fixed_cost_milli: 900,
                    facility_rate_milli_per_tick: 120,
                    labor_rate_milli_per_tick: 50,
                    priority: 2,
                    ..CostSpec::default()
                },
            }),
        });
    }
    nodes.push(TaskNodeDef::Atomic {
        id: TaskId(7),
        name: "AKTA 满两轮碱洗 CIP".to_owned(),
        parent_id: Some(TaskId(102)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(3),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::CleanInPlace,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::PURIFICATION,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 2,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 350,
                facility_rate_milli_per_tick: 60,
                labor_rate_milli_per_tick: 30,
                priority: 1,
                ..CostSpec::default()
            },
        }),
    });
    nodes
}

fn flagship_uplc_and_report_nodes() -> Vec<TaskNodeDef> {
    let mut nodes = Vec::new();
    for (tid, smp_id, src_st) in [(8u64, 1u32, 3u32), (9, 2, 3), (10, 3, 2)] {
        nodes.push(TaskNodeDef::Atomic {
            id: TaskId(tid),
            name: format!("s-batch UPLC 质控 SMP{smp_id}"),
            parent_id: Some(TaskId(103)),
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    target: FacilityTarget::Station {
                        station_id: StationId(4),
                    },
                    hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                    family_id: Some(FamilyId(3)),
                    role: FacilityRole::Process,
                    batch: BatchDemand {
                        units: 1,
                        min_batch_units: 3,
                        max_wait_ticks: Some(8),
                    },
                },
                personnel: PersonnelSpec {
                    worker_count: 1,
                    required_skills: SkillMask::ANALYTICAL,
                    attention_permille: 1000,
                },
                material: MaterialSpec {
                    consumes: Vec::new(),
                    produces: Vec::new(),
                    sample_flow: SampleFlowSpec::Single {
                        sample_id: SampleId(smp_id),
                        source_station: Some(StationId(src_st)),
                        followup: None,
                    },
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: 1,
                    auto_ticks: 2,
                    unload_ticks: 1,
                    release_tick: SimTick(0),
                    due_tick: None,
                    interrupt_policy: InterruptPolicy::NonPreemptive,
                },
                cost: CostSpec {
                    fixed_cost_milli: 700,
                    facility_rate_milli_per_tick: 100,
                    labor_rate_milli_per_tick: 45,
                    priority: 2,
                    ..CostSpec::default()
                },
            }),
        });
    }
    nodes.push(TaskNodeDef::Atomic {
        id: TaskId(11),
        name: "撰写实验记录归档（可无损抢占）".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound {
                    work_pos: Some(GridPos { x: 9, y: 5 }),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 1,
                required_skills: SkillMask::DOCUMENTATION,
                attention_permille: 1000,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 18,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(12),
                due_tick: None,
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 300,
                facility_rate_milli_per_tick: 0,
                labor_rate_milli_per_tick: 35,
                priority: -1,
                ..CostSpec::default()
            },
        }),
    });
    nodes
}

fn flagship_edges() -> Vec<PrecedenceEdge> {
    let es = |from, to| PrecedenceEdge {
        from: TaskId(from),
        to: TaskId(to),
        kind: PrecedenceKind::EndToStart,
        min_lag: 0,
        max_lag: None,
        window_policy: WindowPolicy::HardExpire,
    };
    vec![
        es(1, 5),
        es(1, 6),
        es(2, 5),
        es(3, 6),
        es(5, 7),
        es(6, 7),
        es(5, 8),
        es(6, 9),
        es(4, 10),
    ]
}

impl ScenarioDef {
    /// Canonical `S11.3` bioprocess flagship scenario showcasing `CarryTray`, `PreemptResume`,
    /// `p-batch` + `s-batch` + `CIP`, multi-reagent produce->consume, and Utility `WorkerMind`.
    #[must_use]
    pub fn s11_3_bioprocess_flagship_default() -> Self {
        let (station, extra_stations) = flagship_stations();
        let (storage_slots, samples, reagents) = flagship_storage_samples_reagents();
        let mut nodes = flagship_composites();
        nodes.extend(flagship_prep_centrifuge_nodes());
        nodes.extend(flagship_akta_cip_nodes());
        nodes.extend(flagship_uplc_and_report_nodes());
        Self {
            schema_version: SCENARIO_SCHEMA_S11.to_owned(),
            id: "s11_3_bioprocess_flagship".to_owned(),
            title: "S11.3：生物工艺全流程（CarryTray 批搬运 + Utility/PreemptResume + CIP）"
                .to_owned(),
            room: RoomRect {
                width: 12,
                height: 8,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "工艺主管陈澄".to_owned(),
                pos: GridPos { x: 1, y: 4 },
                skills: SkillMask::UPSTREAM.with(SkillMask::PURIFICATION),
                tray_capacity: 3,
                shift: None,
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "分析质控林岚".to_owned(),
                pos: GridPos { x: 9, y: 5 },
                skills: SkillMask::PURIFICATION
                    .with(SkillMask::ANALYTICAL)
                    .with(SkillMask::DOCUMENTATION),
                tray_capacity: 3,
                shift: None,
                ..WorkerDef::default()
            }],
            station,
            extra_stations,
            obstacles: Vec::new(),
            storage_slots,
            samples,
            reagent: None,
            reagents,
            initial_tasks: Vec::new(),
            task_graph: Some(TaskGraphDef {
                nodes,
                edges: flagship_edges(),
            }),
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: crate::job::DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }
}

fn flagship_storage_samples_reagents() -> (
    Vec<StorageSlotDef>,
    Vec<SampleDef>,
    Vec<TypedReagentSupplyDef>,
) {
    let storage_slots = vec![
        StorageSlotDef {
            id: StorageSlotId(1),
            name: "样本位-1".to_owned(),
            pos: GridPos { x: 1, y: 6 },
            interaction_pos: GridPos { x: 1, y: 5 },
            ..StorageSlotDef::default()
        },
        StorageSlotDef {
            id: StorageSlotId(2),
            name: "样本位-2".to_owned(),
            pos: GridPos { x: 2, y: 6 },
            interaction_pos: GridPos { x: 2, y: 5 },
            ..StorageSlotDef::default()
        },
        StorageSlotDef {
            id: StorageSlotId(3),
            name: "样本位-3".to_owned(),
            pos: GridPos { x: 3, y: 6 },
            interaction_pos: GridPos { x: 3, y: 5 },
            ..StorageSlotDef::default()
        },
    ];
    let samples = vec![
        SampleDef {
            id: SampleId(1),
            name: "收获液管-1".to_owned(),
            home_slot: StorageSlotId(1),
            ..SampleDef::default()
        },
        SampleDef {
            id: SampleId(2),
            name: "收获液管-2".to_owned(),
            home_slot: StorageSlotId(2),
            ..SampleDef::default()
        },
        SampleDef {
            id: SampleId(3),
            name: "收获液管-3".to_owned(),
            home_slot: StorageSlotId(3),
            ..SampleDef::default()
        },
    ];
    let reagents = vec![
        TypedReagentSupplyDef {
            id: ReagentId(1),
            name: "缓冲盐原料".to_owned(),
            stock_pos: GridPos { x: 1, y: 2 },
            interaction_pos: GridPos { x: 1, y: 3 },
            initial_stock: 4,
            unit_cost_milli: 400,
            ..TypedReagentSupplyDef::default()
        },
        TypedReagentSupplyDef {
            id: ReagentId(2),
            name: "平衡 PBS 缓冲液".to_owned(),
            stock_pos: GridPos { x: 3, y: 2 },
            interaction_pos: GridPos { x: 3, y: 3 },
            initial_stock: 0,
            unit_cost_milli: 0,
            ..TypedReagentSupplyDef::default()
        },
    ];
    (storage_slots, samples, reagents)
}
