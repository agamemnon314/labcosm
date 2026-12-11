use super::{GridPos, RoomRect, SCENARIO_SCHEMA_S11, ScenarioDef, StationDef, WorkerDef};
use crate::ids::{FamilyId, SampleId, SkillMask, StationId, StorageSlotId, TaskId, WorkerId};
use crate::material::{SampleDef, StorageSlotDef};
use crate::task::{
    AtomicTaskSpec, AvailabilityMode, BatchDemand, BatchProcessMode, CostSpec, FacilityRole,
    FacilitySpec, FacilityTarget, InterruptPolicy, MaterialSpec, PersonnelSpec, PrecedenceEdge,
    PrecedenceKind, SampleFlowSpec, StationBatchSpec, StationHoldPolicy, TaskGraphDef, TaskNodeDef,
    TimeSpec, WindowPolicy,
};
use crate::time::SimTick;

fn s11_2_stations() -> (StationDef, Vec<StationDef>) {
    let s1 = StationDef {
        id: StationId(1),
        name: "冷冻离心机 (p-batch)".to_owned(),
        footprint_pos: GridPos { x: 3, y: 1 },
        interaction_pos: GridPos { x: 3, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 4,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::ParallelBatch,
            capacity_units: 2,
            max_cycles_before_cip: 2,
            family_setup_ticks: 0,
        },
        ..StationDef::default()
    };
    let s2 = StationDef {
        id: StationId(2),
        name: "HPLC-A 序列分析仪 (s-batch)".to_owned(),
        footprint_pos: GridPos { x: 6, y: 1 },
        interaction_pos: GridPos { x: 6, y: 2 },
        default_check_duration_ticks: 2,
        default_auto_setup_ticks: 1,
        default_auto_run_ticks: 3,
        batch_spec: StationBatchSpec {
            mode: BatchProcessMode::SerialBatch {
                availability: AvailabilityMode::ItemAvailability,
            },
            capacity_units: 4,
            max_cycles_before_cip: 2,
            family_setup_ticks: 3,
        },
        ..StationDef::default()
    };
    (s1, vec![s2])
}

fn s11_2_centrifuge_node(id: u64, sample_id: u32, auto_ticks: u64) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("p-batch 离心 SMP{sample_id}"),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(1),
                },
                hold_policy: StationHoldPolicy::HoldUntilOutputCleared,
                family_id: Some(FamilyId(1)),
                role: FacilityRole::Process,
                batch: BatchDemand {
                    units: 1,
                    min_batch_units: 2,
                    max_wait_ticks: Some(4),
                },
            },
            personnel: PersonnelSpec::default(),
            material: MaterialSpec {
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(sample_id),
                    source_station: None,
                    followup: None,
                },
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 1,
                auto_ticks,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 800,
                facility_rate_milli_per_tick: 120,
                labor_rate_milli_per_tick: 50,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    }
}

fn s11_2_hplc_node(id: u64, sample_id: u32) -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(id),
        name: format!("s-batch HPLC 检测 SMP{sample_id}"),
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
                consumes: Vec::new(),
                produces: Vec::new(),
                sample_flow: SampleFlowSpec::Single {
                    sample_id: SampleId(sample_id),
                    source_station: Some(StationId(1)),
                    followup: None,
                },
            },
            time: TimeSpec {
                watch_until_confirmation: false,
                work_ticks: 1,
                auto_ticks: 3,
                unload_ticks: 1,
                release_tick: SimTick(0),
                due_tick: None,
                interrupt_policy: InterruptPolicy::NonPreemptive,
            },
            cost: CostSpec {
                fixed_cost_milli: 1200,
                facility_rate_milli_per_tick: 150,
                labor_rate_milli_per_tick: 60,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    }
}

fn s11_2_cip_node() -> TaskNodeDef {
    TaskNodeDef::Atomic {
        id: TaskId(5),
        name: "HPLC 序列满循环碱洗 CIP".to_owned(),
        parent_id: Some(TaskId(100)),
        optional: false,
        assigned_worker: None,
        auto_claim: true,
        spec: Box::new(AtomicTaskSpec {
            facility: FacilitySpec {
                target: FacilityTarget::Station {
                    station_id: StationId(2),
                },
                hold_policy: StationHoldPolicy::ReleaseOnEnd,
                family_id: None,
                role: FacilityRole::CleanInPlace,
                batch: BatchDemand::default(),
            },
            personnel: PersonnelSpec::default(),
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
                fixed_cost_milli: 400,
                facility_rate_milli_per_tick: 80,
                labor_rate_milli_per_tick: 40,
                tardiness_penalty_milli_per_tick: 0,
                priority: 0,
            },
        }),
    }
}

fn s11_2_edges() -> Vec<PrecedenceEdge> {
    vec![
        PrecedenceEdge {
            from: TaskId(1),
            to: TaskId(3),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(2),
            to: TaskId(4),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(3),
            to: TaskId(5),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
        PrecedenceEdge {
            from: TaskId(4),
            to: TaskId(5),
            kind: PrecedenceKind::EndToStart,
            min_lag: 0,
            max_lag: None,
            window_policy: WindowPolicy::HardExpire,
        },
    ]
}

impl ScenarioDef {
    /// Canonical `S11.2` preset demonstrating `p-batch` centrifuge -> `s-batch` HPLC campaign -> mandatory `CIP`.
    #[must_use]
    pub fn s11_2_batch_and_cip_default() -> Self {
        let (station, extra_stations) = s11_2_stations();
        let root = TaskNodeDef::Composite {
            id: TaskId(100),
            name: "S11.2 批离心与 HPLC 序列 CIP 流程".to_owned(),
            parent_id: None,
            children: vec![TaskId(1), TaskId(2), TaskId(3), TaskId(4), TaskId(5)],
            optional: false,
        };
        let nodes = vec![
            root,
            s11_2_centrifuge_node(1, 1, 4),
            s11_2_centrifuge_node(2, 2, 6),
            s11_2_hplc_node(3, 1),
            s11_2_hplc_node(4, 2),
            s11_2_cip_node(),
        ];
        let edges = s11_2_edges();
        Self {
            schema_version: SCENARIO_SCHEMA_S11.to_owned(),
            id: "s11_2_batch_and_cip".to_owned(),
            title: "S11.2：p-batch 并行离心 + s-batch HPLC 共享 Setup 与满循环 CIP".to_owned(),
            room: RoomRect {
                width: 10,
                height: 7,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "下游研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 2 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "分析员林岚".to_owned(),
                pos: GridPos { x: 7, y: 4 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            }],
            station,
            extra_stations,
            obstacles: Vec::new(),
            storage_slots: vec![
                StorageSlotDef {
                    id: StorageSlotId(1),
                    name: "样本位-1".to_owned(),
                    pos: GridPos { x: 1, y: 4 },
                    interaction_pos: GridPos { x: 1, y: 5 },
                    ..StorageSlotDef::default()
                },
                StorageSlotDef {
                    id: StorageSlotId(2),
                    name: "样本位-2".to_owned(),
                    pos: GridPos { x: 2, y: 4 },
                    interaction_pos: GridPos { x: 2, y: 5 },
                    ..StorageSlotDef::default()
                },
            ],
            samples: vec![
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
            ],
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: Vec::new(),
            task_graph: Some(TaskGraphDef { nodes, edges }),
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
