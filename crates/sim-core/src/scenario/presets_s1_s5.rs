use super::{
    GridPos, InitialTaskDef, RoomRect, SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2, SCENARIO_SCHEMA_S3,
    SCENARIO_SCHEMA_S4, SCENARIO_SCHEMA_S5, ScenarioDef, StationDef, WorkerDef,
};
use crate::ids::{SkillMask, StationId, WorkerId};
use crate::job::DispatchPolicy;

impl ScenarioDef {
    #[must_use]
    pub fn s1_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S1.to_owned(),
            id: "s1_manual_check".to_owned(),
            title: "S1：单人人工设备检查（8×6 微世界）".to_owned(),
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
                default_check_duration_ticks: 5,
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
            initial_tasks: Vec::new(),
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

    /// Canonical default S2 micro-world: straight 3-step walk `(1,1) -> (4,1)` + 5-tick check (`t=8`).
    #[must_use]
    pub fn s2_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S2.to_owned(),
            id: "s2_walk_to_station".to_owned(),
            title: "S2：直线走到设备操作位（3 步 + 5 tick 检查 -> t=8）".to_owned(),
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
            extra_workers: Vec::new(),
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 5,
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
            initial_tasks: Vec::new(),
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

    /// Canonical S2 obstacle detour: 5-step walk around `(2,0)/(2,1)` + 5-tick check (`t=10`).
    #[must_use]
    pub fn s2_detour_default() -> Self {
        Self {
            id: "s2_detour_obstacle".to_owned(),
            title: "S2：绕障碍走到设备操作位（5 步 + 5 tick 检查 -> t=10）".to_owned(),
            obstacles: vec![GridPos { x: 2, y: 0 }, GridPos { x: 2, y: 1 }],
            ..Self::s2_default()
        }
    }

    /// Canonical S2 unreachable scenario: interaction spot `(4,1)` is enclosed by walls and station footprint.
    #[must_use]
    pub fn s2_unreachable_default() -> Self {
        Self {
            id: "s2_unreachable".to_owned(),
            title: "S2：操作位被围死不可达（拒绝且零泄漏占用）".to_owned(),
            obstacles: vec![
                GridPos { x: 3, y: 1 },
                GridPos { x: 5, y: 1 },
                GridPos { x: 4, y: 2 },
            ],
            ..Self::s2_default()
        }
    }

    /// Canonical S3 sequential queue micro-world: 2 pending tasks `[3 ticks, 5 ticks]` at `[0,3) + [3,8)`.
    #[must_use]
    pub fn s3_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S3.to_owned(),
            id: "s3_sequential_queue".to_owned(),
            title: "S3：单人 FIFO 连续完成两项任务（3t + 5t -> t=8）".to_owned(),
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
                default_check_duration_ticks: 5,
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
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(3),
                    ..Default::default()
                },
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(5),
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

    /// Canonical S4 cancel-and-replace scenario: worker at `(1,1)` walking to `(4,1)` for a 5-tick check.
    #[must_use]
    pub fn s4_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S4.to_owned(),
            id: "s4_cancel_and_replace".to_owned(),
            title: "S4：步行途中或检查中取消并接替新任务".to_owned(),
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
            extra_workers: Vec::new(),
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 5,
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
                duration_ticks: Some(5),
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

    /// Canonical S5 contention scenario: 2 workers both ready at `(4,3)`, 4-tick requests -> `[0,4)` & `[4,8)`.
    #[must_use]
    pub fn s5_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S5.to_owned(),
            id: "s5_two_workers_contention".to_owned(),
            title: "S5：双人同位争用同一台设备（4t + 4t 互斥 -> [0,4)+[4,8)）".to_owned(),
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
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 4, y: 3 },
                skills: SkillMask::ALL,
                ..WorkerDef::default()
            }],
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
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(4),
                    assigned_worker: Some(WorkerId(1)),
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

    /// Spatial S5 visual preset: W1 starts at `(1,1)` (3 walk + 4 check) and W2 waits at `(6,1)` (2 walk + 4 check).
    #[must_use]
    pub fn s5_walk_contention_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S5.to_owned(),
            id: "s5_two_workers_walk_contention".to_owned(),
            title: "S5：双人跨室出发前预约竞争（先约后走，无白跑）".to_owned(),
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
                    duration_ticks: Some(4),
                    assigned_worker: Some(WorkerId(1)),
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
}
