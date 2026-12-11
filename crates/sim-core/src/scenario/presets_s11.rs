use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, StationDef, WorkerDef};
use crate::ids::{ReagentId, SampleId, SkillMask, StationId, StorageSlotId, TaskId, WorkerId};
use crate::material::{SampleDef, StorageSlotDef, TypedReagentSupplyDef};
use crate::task::{
    AtomicTaskSpec, CostSpec, FacilitySpec, FacilityTarget, InterruptPolicy, MaterialSpec,
    PersonnelSpec, PrecedenceEdge, PrecedenceKind, ReagentAmount, SampleFlowSpec,
    StationHoldPolicy, TaskGraphDef, TaskNodeDef, TimeSpec, WindowPolicy,
};
use crate::time::SimTick;

fn build_s11_1_stations() -> (StationDef, Vec<StationDef>) {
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
        name: "AKTA 层析系统".to_owned(),
        footprint_pos: GridPos { x: 5, y: 1 },
        interaction_pos: GridPos { x: 5, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        ..StationDef::default()
    };
    let s3 = StationDef {
        id: StationId(3),
        name: "伴随温控冷水机".to_owned(),
        footprint_pos: GridPos { x: 7, y: 1 },
        interaction_pos: GridPos { x: 7, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 2,
        ..StationDef::default()
    };
    (s1, vec![s2, s3])
}

fn build_s11_1_nodes() -> Vec<TaskNodeDef> {
    let root = TaskNodeDef::Composite {
        id: TaskId(100),
        name: "mAb 纯化开发包".to_owned(),
        parent_id: None,
        children: vec![TaskId(101), TaskId(5)],
        optional: false,
    };
    let sub = TaskNodeDef::Composite {
        id: TaskId(101),
        name: "层析实操子阶段".to_owned(),
        parent_id: Some(TaskId(100)),
        children: vec![TaskId(1), TaskId(2), TaskId(3), TaskId(4)],
        optional: false,
    };
    let mut nodes = vec![root, sub];
    nodes.extend(build_s11_1_prep_setup_nodes());
    nodes.extend(build_s11_1_run_chiller_nodes());
    nodes.push(build_s11_1_report_node());
    nodes
}

fn build_s11_1_prep_setup_nodes() -> [TaskNodeDef; 2] {
    let t1 = TaskNodeDef::Atomic {
        id: TaskId(1),
        name: "配制 PBS 缓冲液".to_owned(),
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
                fixed_cost_milli: 1000,
                facility_rate_milli_per_tick: 100,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    };
    let t2 = TaskNodeDef::Atomic {
        id: TaskId(2),
        name: "Setup AKTA 装柱平衡".to_owned(),
        parent_id: Some(TaskId(101)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(2),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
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
                fixed_cost_milli: 1500,
                facility_rate_milli_per_tick: 200,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    };
    [t1, t2]
}

fn build_s11_1_run_chiller_nodes() -> [TaskNodeDef; 2] {
    let t3 = TaskNodeDef::Atomic {
        id: TaskId(3),
        name: "AKTA 上样洗脱 SMP1".to_owned(),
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
                ..FacilitySpec::default()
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
                    sample_id: SampleId(1),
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
                fixed_cost_milli: 2000,
                facility_rate_milli_per_tick: 300,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    };
    let t4 = TaskNodeDef::Atomic {
        id: TaskId(4),
        name: "冷水机伴随温控".to_owned(),
        parent_id: Some(TaskId(101)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(3),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                ..FacilitySpec::default()
            },
            personnel: PersonnelSpec {
                worker_count: 0,
                required_skills: SkillMask::NONE,
                attention_permille: 0,
            },
            material: MaterialSpec::default(),
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 0,
                auto_ticks: 2,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 200,
                facility_rate_milli_per_tick: 50,
                labor_rate_milli_per_tick: 0,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    };
    [t3, t4]
}

fn build_s11_1_report_node() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(5),
        name: "撰写纯化实验报告".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Unbound {
                    work_pos: Some(GridPos { x: 8, y: 5 }),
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
                work_ticks: 3,
                auto_ticks: 0,
                unload_ticks: 0,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::PreemptResume,
            },
            cost: CostSpec {
                fixed_cost_milli: 500,
                facility_rate_milli_per_tick: 0,
                labor_rate_milli_per_tick: 80,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    }
}

fn build_s11_1_edges() -> Vec<PrecedenceEdge> {
    vec![
        PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(2),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(2),
            to: TaskId(3),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: Some(25),
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(3),
            kind: PrecedenceKind::StartToEnd,
            min_lag: 0,
            max_lag: Some(80),
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(3),
            to: TaskId(4),
            kind: PrecedenceKind::StartToStart,
            min_lag: 0,
            max_lag: Some(4),
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(3),
            to: TaskId(4),
            kind: PrecedenceKind::EndToEnd,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(101),
            to: TaskId(5),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
    ]
}

impl ScenarioDef {
    /// Canonical S11.1 PD bioprocess TaskGraph scenario showcasing nested spans, ES/SS/EE/SE,
    /// multi-reagent produce->consume, unattended station holding, skill masks, and unbound reporting.
    #[must_use]
    pub fn s11_1_task_graph_gpr_default() -> Self {
        let (station, extra_stations) = build_s11_1_stations();
        Self {
            schema_version: SCENARIO_SCHEMA_S11.to_owned(),
            id: "s11_1_task_graph_gpr".to_owned(),
            title: "S11.1：层次 TaskGraph、ES/SS/EE/SE 时序与 5D 资源成本".to_owned(),
            room: RoomRect {
                width: 10,
                height: 7,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "上游配液陈澄".to_owned(),
                pos: GridPos { x: 1, y: 4 },
                skills: SkillMask::UPSTREAM.with(SkillMask::PURIFICATION),
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "纯化报告林岚".to_owned(),
                pos: GridPos { x: 5, y: 4 },
                skills: SkillMask::PURIFICATION.with(SkillMask::DOCUMENTATION),
                ..WorkerDef::default()
            }],
            station,
            extra_stations,
            obstacles: Vec::new(),
            storage_slots: vec![StorageSlotDef {
                id: StorageSlotId(1),
                name: "1号样本架".to_owned(),
                pos: GridPos { x: 4, y: 5 },
                interaction_pos: GridPos { x: 4, y: 4 },
                ..StorageSlotDef::default()
            }],
            samples: vec![SampleDef {
                id: SampleId(1),
                name: "收获液样本-01".to_owned(),
                home_slot: StorageSlotId(1),
                ..SampleDef::default()
            }],
            reagent: None,
            reagents: vec![
                TypedReagentSupplyDef {
                    id: ReagentId(1),
                    name: "缓冲盐原料".to_owned(),
                    stock_pos: GridPos { x: 1, y: 2 },
                    interaction_pos: GridPos { x: 1, y: 3 },
                    initial_stock: 4,
                    unit_cost_milli: 500,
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
            ],
            initial_tasks: Vec::new(),
            task_graph: Some(TaskGraphDef {
                nodes: build_s11_1_nodes(),
                edges: build_s11_1_edges(),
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
