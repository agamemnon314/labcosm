use super::{
    GridPos, InitialTaskDef, RoomRect, SCENARIO_SCHEMA_S6, SCENARIO_SCHEMA_S7, SCENARIO_SCHEMA_S8,
    SCENARIO_SCHEMA_S9, SCENARIO_SCHEMA_S10, ScenarioDef, StationDef, WorkerDef,
};
use crate::ids::{SampleId, SkillMask, StationId, StorageSlotId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{FollowupStep, ReagentSupplyDef, SampleDef, StorageSlotDef};

impl ScenarioDef {
    /// Canonical S6 autonomous self-check scenario: worker setup `[0, 2)` + autonomous `[2, 8)` -> `t=8`.
    #[must_use]
    pub fn s6_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S6.to_owned(),
            id: "s6_autonomous_check".to_owned(),
            title: "S6：人机时间线分离（2t 启动释放人 + 6t 自动运行 -> t=8）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 4, y: 3 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: Vec::new(),
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 2 },
                interaction_pos: GridPos { x: 4, y: 3 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 6,
                ..StationDef::default()
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: vec![InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(2),
                assigned_worker: Some(WorkerId(1)),
                autonomous: true,
                auto_ticks: Some(6),
                ..Default::default()
            }],
            task_graph: None,
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }

    /// Canonical S7 mid-run save/restore scenario: W1 walks `(1,1)->(4,1)` to run 2+6t auto check while W2 waits with 4t manual check.
    #[must_use]
    pub fn s7_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S7.to_owned(),
            id: "s7_save_restore".to_owned(),
            title: "S7：中途保存快照与恢复续跑（行走/操作/自主/等候全态延续）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 1 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 6, y: 1 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            }],
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 6,
                ..StationDef::default()
            },
            extra_stations: Vec::new(),
            obstacles: vec![GridPos { x: 2, y: 3 }, GridPos { x: 5, y: 3 }],
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(2),
                    assigned_worker: Some(WorkerId(1)),
                    autonomous: true,
                    auto_ticks: Some(6),
                    ..Default::default()
                },
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(4),
                    assigned_worker: Some(WorkerId(2)),
                    ..Default::default()
                },
            ],
            task_graph: None,
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }

    /// Canonical S8 physical sample lifecycle scenario (`t=0..13` full round trip, unique location, output-hold).
    #[must_use]
    pub fn s8_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S8.to_owned(),
            id: "s8_sample_lifecycle".to_owned(),
            title: "S8：物理样品全周期流转（架子 -> 携带 -> 上机 -> 待取占位 -> 取回归位）"
                .to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 3 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: Vec::new(),
            station: StationDef {
                id: StationId(1),
                name: "样本分析仪-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 2 },
                interaction_pos: GridPos { x: 4, y: 3 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 4,
                ..StationDef::default()
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: vec![
                StorageSlotDef {
                    id: StorageSlotId(1),
                    name: "1号样本架".to_owned(),
                    pos: GridPos { x: 1, y: 2 },
                    interaction_pos: GridPos { x: 1, y: 3 },
                    ..StorageSlotDef::default()
                },
                StorageSlotDef {
                    id: StorageSlotId(2),
                    name: "2号样本架".to_owned(),
                    pos: GridPos { x: 2, y: 2 },
                    interaction_pos: GridPos { x: 2, y: 3 },
                    ..StorageSlotDef::default()
                },
            ],
            samples: vec![
                SampleDef {
                    id: SampleId(1),
                    name: "细胞样本-01".to_owned(),
                    home_slot: StorageSlotId(1),
                    ..SampleDef::default()
                },
                SampleDef {
                    id: SampleId(2),
                    name: "细胞样本-02".to_owned(),
                    home_slot: StorageSlotId(2),
                    ..SampleDef::default()
                },
            ],
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: vec![InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(2),
                assigned_worker: Some(WorkerId(1)),
                autonomous: true,
                auto_ticks: Some(4),
                sample_id: Some(SampleId(1)),
                unload_ticks: Some(1),
                reagent_cost: 0,
                followup: None,
            }],
            task_graph: None,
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

fn sample_slot_row(id: u32, name: &str, x: i32, y: i32) -> StorageSlotDef {
    StorageSlotDef {
        id: StorageSlotId(id),
        name: name.to_owned(),
        pos: GridPos { x, y },
        interaction_pos: GridPos { x, y: y + 1 },
        ..StorageSlotDef::default()
    }
}

fn sample_def(id: u32, name: &str, home_slot: u32) -> SampleDef {
    SampleDef {
        id: SampleId(id),
        name: name.to_owned(),
        home_slot: StorageSlotId(home_slot),
        ..SampleDef::default()
    }
}

fn sample_task(
    station_id: u32,
    auto_ticks: u64,
    sample_id: u32,
    reagent_cost: u32,
    followup: Option<FollowupStep>,
) -> InitialTaskDef {
    InitialTaskDef {
        station_id: StationId(station_id),
        duration_ticks: Some(1),
        autonomous: true,
        auto_ticks: Some(auto_ticks),
        sample_id: Some(SampleId(sample_id)),
        unload_ticks: Some(1),
        reagent_cost,
        followup,
        ..Default::default()
    }
}

impl ScenarioDef {
    /// Canonical S9 limited reagent consumables scenario (3 tasks needing 1 reagent each, initial stock = 2).
    #[must_use]
    pub fn s9_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S9.to_owned(),
            id: "s9_reagent_consumables".to_owned(),
            title: "S9：有限试剂投料与守恒账本（初始 2 份供 3 项样本，缺料阻塞，补料恢复）"
                .to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 4 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 2, y: 4 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            }],
            station: StationDef {
                id: StationId(1),
                name: "样本分析仪-01".to_owned(),
                footprint_pos: GridPos { x: 5, y: 2 },
                interaction_pos: GridPos { x: 5, y: 3 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 3,
                ..StationDef::default()
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: vec![
                sample_slot_row(1, "1号样本架", 1, 1),
                sample_slot_row(2, "2号样本架", 2, 1),
                sample_slot_row(3, "3号样本架", 3, 1),
            ],
            samples: vec![
                sample_def(1, "蛋白样本-A", 1),
                sample_def(2, "蛋白样本-B", 2),
                sample_def(3, "蛋白样本-C", 3),
            ],
            reagent: Some(ReagentSupplyDef {
                name: "缓冲试剂盒".to_owned(),
                stock_pos: GridPos { x: 1, y: 5 },
                interaction_pos: GridPos { x: 1, y: 4 },
                initial_stock: 2,
            }),
            reagents: Vec::new(),
            initial_tasks: vec![
                sample_task(1, 3, 1, 1, None),
                sample_task(1, 3, 2, 1, None),
                sample_task(1, 3, 3, 1, None),
            ],
            task_graph: None,
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }

    /// Canonical S10 two-station sequential pipeline (downstream free: S1 -> S2 cascade).
    #[must_use]
    pub fn s10_pipeline_default() -> Self {
        let s2_followup = || FollowupStep {
            station_id: StationId(2),
            load_ticks: 1,
            auto_ticks: 3,
            unload_ticks: 1,
            reagent_cost: 0,
        };
        Self {
            schema_version: SCENARIO_SCHEMA_S10.to_owned(),
            id: "s10_two_station_pipeline".to_owned(),
            title: "S10：双机双工序串联（A 离心 -> B 检测，下游畅通）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 3 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 6, y: 2 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            }],
            station: StationDef {
                id: StationId(1),
                name: "A·离心前处理台".to_owned(),
                footprint_pos: GridPos { x: 4, y: 1 },
                interaction_pos: GridPos { x: 4, y: 2 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 2,
                ..StationDef::default()
            },
            extra_stations: vec![StationDef {
                id: StationId(2),
                name: "B·质谱终检仪".to_owned(),
                footprint_pos: GridPos { x: 6, y: 1 },
                interaction_pos: GridPos { x: 6, y: 2 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 3,
                ..StationDef::default()
            }],
            obstacles: Vec::new(),
            storage_slots: vec![
                sample_slot_row(1, "1号样本架", 1, 2),
                sample_slot_row(2, "2号样本架", 2, 2),
            ],
            samples: vec![
                sample_def(1, "血清样本-01", 1),
                sample_def(2, "血清样本-02", 2),
            ],
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: vec![
                sample_task(1, 2, 1, 0, Some(s2_followup())),
                sample_task(1, 2, 2, 0, Some(s2_followup())),
            ],
            task_graph: None,
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            dispatch_policy: DispatchPolicy::default(),
            sops: Vec::new(),
            batch_orders: Vec::new(),
            doors: Vec::new(),
            room_zones: Vec::new(),
        }
    }

    /// Canonical S10 downstream backpressure scenario: S2 runs `[0,11)`, forcing SMP1 to block S1 output until `t=11`.
    #[must_use]
    pub fn s10_backpressure_default() -> Self {
        Self {
            id: "s10_downstream_backpressure".to_owned(),
            title:
                "S10：下游堵塞反向传递（B 占用 -> A 产成品滞留阻塞后续上机 -> B 释放后连锁疏通）"
                    .to_owned(),
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
                    assigned_worker: Some(WorkerId(1)),
                    autonomous: true,
                    auto_ticks: Some(2),
                    sample_id: Some(SampleId(1)),
                    unload_ticks: Some(1),
                    reagent_cost: 0,
                    followup: Some(FollowupStep {
                        station_id: StationId(2),
                        load_ticks: 1,
                        auto_ticks: 3,
                        unload_ticks: 1,
                        reagent_cost: 0,
                    }),
                },
                InitialTaskDef {
                    station_id: StationId(2),
                    duration_ticks: Some(1),
                    assigned_worker: Some(WorkerId(2)),
                    autonomous: true,
                    auto_ticks: Some(10),
                    ..Default::default()
                },
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
                    autonomous: true,
                    auto_ticks: Some(2),
                    sample_id: Some(SampleId(2)),
                    unload_ticks: Some(1),
                    reagent_cost: 0,
                    followup: Some(FollowupStep {
                        station_id: StationId(2),
                        load_ticks: 1,
                        auto_ticks: 3,
                        unload_ticks: 1,
                        reagent_cost: 0,
                    }),
                    ..Default::default()
                },
            ],
            ..Self::s10_pipeline_default()
        }
    }
}
