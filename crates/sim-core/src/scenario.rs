use crate::ids::{SampleId, StationId, StorageSlotId, WorkerId};
use crate::material::{FollowupStep, ReagentSupplyDef, SampleDef, StorageSlotDef};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

/// Schema version tag for S1 scenarios.
pub const SCENARIO_SCHEMA_S1: &str = "pd-world-s1-scenario-v1";
/// Schema version tag for S2 scenarios.
pub const SCENARIO_SCHEMA_S2: &str = "pd-world-s2-scenario-v1";
/// Schema version tag for S3 scenarios.
pub const SCENARIO_SCHEMA_S3: &str = "pd-world-s3-scenario-v1";
/// Schema version tag for S4 scenarios.
pub const SCENARIO_SCHEMA_S4: &str = "pd-world-s4-scenario-v1";
/// Schema version tag for S5 scenarios.
pub const SCENARIO_SCHEMA_S5: &str = "pd-world-s5-scenario-v1";
/// Schema version tag for S6 scenarios.
pub const SCENARIO_SCHEMA_S6: &str = "pd-world-s6-scenario-v1";
/// Schema version tag for S7 scenarios.
pub const SCENARIO_SCHEMA_S7: &str = "pd-world-s7-scenario-v1";
/// Schema version tag for S8 scenarios.
pub const SCENARIO_SCHEMA_S8: &str = "pd-world-s8-scenario-v1";
/// Schema version tag for S9 scenarios.
pub const SCENARIO_SCHEMA_S9: &str = "pd-world-s9-scenario-v1";
/// Schema version tag for S10 scenarios.
pub const SCENARIO_SCHEMA_S10: &str = "pd-world-s10-scenario-v1";

fn default_auto_setup_ticks() -> u64 {
    2
}

fn default_auto_run_ticks() -> u64 {
    6
}

/// Integer grid cell inside the room.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GridPos {
    pub x: i32,
    pub y: i32,
}

/// Fixed rectangular room bounds `[0..width, 0..height)`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomRect {
    pub width: u32,
    pub height: u32,
}

impl RoomRect {
    #[must_use]
    pub fn contains(&self, pos: GridPos) -> bool {
        pos.x >= 0 && pos.y >= 0 && (pos.x as u32) < self.width && (pos.y as u32) < self.height
    }
}

/// Initial worker placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerDef {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
}

/// Initial single-capacity station placement and configurable check durations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationDef {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    #[serde(default = "default_auto_setup_ticks")]
    pub default_auto_setup_ticks: u64,
    #[serde(default = "default_auto_run_ticks")]
    pub default_auto_run_ticks: u64,
}

/// Initial pending task pre-seeded into the world task board at t=0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialTaskDef {
    pub station_id: StationId,
    pub duration_ticks: Option<u64>,
    #[serde(default)]
    pub assigned_worker: Option<WorkerId>,
    #[serde(default)]
    pub autonomous: bool,
    #[serde(default)]
    pub auto_ticks: Option<u64>,
    #[serde(default)]
    pub sample_id: Option<SampleId>,
    #[serde(default)]
    pub unload_ticks: Option<u64>,
    #[serde(default)]
    pub reagent_cost: u32,
    #[serde(default)]
    pub followup: Option<FollowupStep>,
}

impl Default for StationId {
    fn default() -> Self {
        Self(1)
    }
}

/// Declarative S1–S10 scenario configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub schema_version: String,
    pub id: String,
    pub title: String,
    pub room: RoomRect,
    pub worker: WorkerDef,
    #[serde(default)]
    pub extra_workers: Vec<WorkerDef>,
    pub station: StationDef,
    #[serde(default)]
    pub extra_stations: Vec<StationDef>,
    #[serde(default)]
    pub obstacles: Vec<GridPos>,
    #[serde(default)]
    pub storage_slots: Vec<StorageSlotDef>,
    #[serde(default)]
    pub samples: Vec<SampleDef>,
    #[serde(default)]
    pub reagent: Option<ReagentSupplyDef>,
    #[serde(default)]
    pub initial_tasks: Vec<InitialTaskDef>,
}

/// Validation failure returned by [`ScenarioDef::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    UnsupportedSchema {
        found: String,
        expected: &'static str,
    },
    InvalidRoomDimensions {
        width: u32,
        height: u32,
    },
    OutOfBounds {
        label: &'static str,
        pos: GridPos,
        room: RoomRect,
    },
    StationAndInteractionOverlap {
        pos: GridPos,
    },
    WorkerOnStationFootprint {
        pos: GridPos,
    },
    EntityOnObstacle {
        label: &'static str,
        pos: GridPos,
    },
    S1ForbidsObstacles,
    SchemaForbidsExtraWorkers,
    DuplicateWorkerId {
        worker_id: WorkerId,
    },
    UnknownAssignedWorker {
        worker_id: WorkerId,
    },
    WorkerNotAtInteractionSpot {
        worker_pos: GridPos,
        interaction_pos: GridPos,
    },
    InvalidDuration {
        duration_ticks: u64,
    },
    UnknownTaskStation {
        station_id: StationId,
    },
    DuplicateStationId {
        station_id: StationId,
    },
    DuplicateStorageSlotId {
        slot_id: StorageSlotId,
    },
    DuplicateSampleId {
        sample_id: SampleId,
    },
    UnknownSampleHomeSlot {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
    UnknownTaskSample {
        sample_id: SampleId,
    },
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema { found, expected } => {
                write!(
                    f,
                    "unsupported scenario schema '{found}', expected '{expected}'"
                )
            }
            Self::InvalidRoomDimensions { width, height } => {
                write!(f, "room dimensions {width}x{height} must be at least 3x3")
            }
            Self::OutOfBounds { label, pos, room } => {
                write!(
                    f,
                    "{label} at ({}, {}) is outside room {}x{}",
                    pos.x, pos.y, room.width, room.height
                )
            }
            Self::StationAndInteractionOverlap { pos } => {
                write!(
                    f,
                    "station footprint and interaction cell cannot overlap at ({}, {})",
                    pos.x, pos.y
                )
            }
            Self::WorkerOnStationFootprint { pos } => {
                write!(
                    f,
                    "worker cannot spawn on impassable station footprint ({}, {})",
                    pos.x, pos.y
                )
            }
            Self::EntityOnObstacle { label, pos } => {
                write!(
                    f,
                    "{label} at ({}, {}) overlaps an obstacle cell",
                    pos.x, pos.y
                )
            }
            Self::S1ForbidsObstacles => {
                write!(f, "S1 schema scenarios must not define obstacles")
            }
            Self::SchemaForbidsExtraWorkers => {
                write!(f, "extra_workers requires S5+ scenario schema")
            }
            Self::DuplicateWorkerId { worker_id } => {
                write!(f, "duplicate worker ID {worker_id}")
            }
            Self::UnknownAssignedWorker { worker_id } => {
                write!(f, "initial task assigns unknown worker {worker_id}")
            }
            Self::WorkerNotAtInteractionSpot {
                worker_pos,
                interaction_pos,
            } => write!(
                f,
                "S1 requires worker at interaction cell ({}, {}), found ({}, {})",
                interaction_pos.x, interaction_pos.y, worker_pos.x, worker_pos.y
            ),
            Self::InvalidDuration { duration_ticks } => {
                write!(f, "check duration_ticks must be >= 1, got {duration_ticks}")
            }
            Self::UnknownTaskStation { station_id } => {
                write!(f, "initial task references unknown station {station_id}")
            }
            Self::DuplicateStationId { station_id } => {
                write!(f, "duplicate station ID {station_id}")
            }
            Self::DuplicateStorageSlotId { slot_id } => {
                write!(f, "duplicate storage slot ID {slot_id}")
            }
            Self::DuplicateSampleId { sample_id } => {
                write!(f, "duplicate sample ID {sample_id}")
            }
            Self::UnknownSampleHomeSlot { sample_id, slot_id } => {
                write!(
                    f,
                    "sample {sample_id} references unknown home slot {slot_id}"
                )
            }
            Self::UnknownTaskSample { sample_id } => {
                write!(f, "initial task references unknown sample {sample_id}")
            }
        }
    }
}

impl std::error::Error for ScenarioError {}

impl ScenarioDef {
    /// Canonical default S1 micro-world: 8x6 room, 1 worker already at the station's interaction spot,
    /// 1 capacity-1 station, default 5-tick manual check.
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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            initial_tasks: Vec::new(),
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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            initial_tasks: Vec::new(),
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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            initial_tasks: vec![InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(5),
                ..Default::default()
            }],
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
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 4, y: 3 },
            }],
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 2 },
                interaction_pos: GridPos { x: 4, y: 3 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 6,
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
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
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 6, y: 1 },
            }],
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 6,
            },
            extra_stations: Vec::new(),
            obstacles: vec![GridPos { x: 2, y: 3 }, GridPos { x: 5, y: 3 }],
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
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
        }
    }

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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            initial_tasks: vec![InitialTaskDef {
                station_id: StationId(1),
                duration_ticks: Some(2),
                assigned_worker: Some(WorkerId(1)),
                autonomous: true,
                auto_ticks: Some(6),
                ..Default::default()
            }],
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
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 6, y: 1 },
            }],
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 2,
                default_auto_run_ticks: 6,
            },
            extra_stations: Vec::new(),
            obstacles: vec![GridPos { x: 2, y: 3 }, GridPos { x: 5, y: 3 }],
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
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
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: vec![
                StorageSlotDef {
                    id: StorageSlotId(1),
                    name: "1号样本架".to_owned(),
                    pos: GridPos { x: 1, y: 2 },
                    interaction_pos: GridPos { x: 1, y: 3 },
                },
                StorageSlotDef {
                    id: StorageSlotId(2),
                    name: "2号样本架".to_owned(),
                    pos: GridPos { x: 2, y: 2 },
                    interaction_pos: GridPos { x: 2, y: 3 },
                },
            ],
            samples: vec![
                SampleDef {
                    id: SampleId(1),
                    name: "细胞样本-01".to_owned(),
                    home_slot: StorageSlotId(1),
                },
                SampleDef {
                    id: SampleId(2),
                    name: "细胞样本-02".to_owned(),
                    home_slot: StorageSlotId(2),
                },
            ],
            reagent: None,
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
        }
    }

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
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 2, y: 4 },
            }],
            station: StationDef {
                id: StationId(1),
                name: "样本分析仪-01".to_owned(),
                footprint_pos: GridPos { x: 5, y: 2 },
                interaction_pos: GridPos { x: 5, y: 3 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 3,
            },
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: vec![
                StorageSlotDef {
                    id: StorageSlotId(1),
                    name: "1号样本架".to_owned(),
                    pos: GridPos { x: 1, y: 1 },
                    interaction_pos: GridPos { x: 1, y: 2 },
                },
                StorageSlotDef {
                    id: StorageSlotId(2),
                    name: "2号样本架".to_owned(),
                    pos: GridPos { x: 2, y: 1 },
                    interaction_pos: GridPos { x: 2, y: 2 },
                },
                StorageSlotDef {
                    id: StorageSlotId(3),
                    name: "3号样本架".to_owned(),
                    pos: GridPos { x: 3, y: 1 },
                    interaction_pos: GridPos { x: 3, y: 2 },
                },
            ],
            samples: vec![
                SampleDef {
                    id: SampleId(1),
                    name: "蛋白样本-A".to_owned(),
                    home_slot: StorageSlotId(1),
                },
                SampleDef {
                    id: SampleId(2),
                    name: "蛋白样本-B".to_owned(),
                    home_slot: StorageSlotId(2),
                },
                SampleDef {
                    id: SampleId(3),
                    name: "蛋白样本-C".to_owned(),
                    home_slot: StorageSlotId(3),
                },
            ],
            reagent: Some(ReagentSupplyDef {
                name: "缓冲试剂盒".to_owned(),
                stock_pos: GridPos { x: 1, y: 5 },
                interaction_pos: GridPos { x: 1, y: 4 },
                initial_stock: 2,
            }),
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
                    autonomous: true,
                    auto_ticks: Some(3),
                    sample_id: Some(SampleId(1)),
                    unload_ticks: Some(1),
                    reagent_cost: 1,
                    ..Default::default()
                },
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
                    autonomous: true,
                    auto_ticks: Some(3),
                    sample_id: Some(SampleId(2)),
                    unload_ticks: Some(1),
                    reagent_cost: 1,
                    ..Default::default()
                },
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
                    autonomous: true,
                    auto_ticks: Some(3),
                    sample_id: Some(SampleId(3)),
                    unload_ticks: Some(1),
                    reagent_cost: 1,
                    ..Default::default()
                },
            ],
        }
    }

    /// Canonical S10 two-station sequential pipeline (downstream free: S1 -> S2 cascade).
    #[must_use]
    pub fn s10_pipeline_default() -> Self {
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
            },
            extra_workers: vec![WorkerDef {
                id: WorkerId(2),
                name: "研究员林岚".to_owned(),
                pos: GridPos { x: 6, y: 2 },
            }],
            station: StationDef {
                id: StationId(1),
                name: "A·离心前处理台".to_owned(),
                footprint_pos: GridPos { x: 4, y: 1 },
                interaction_pos: GridPos { x: 4, y: 2 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 2,
            },
            extra_stations: vec![StationDef {
                id: StationId(2),
                name: "B·质谱终检仪".to_owned(),
                footprint_pos: GridPos { x: 6, y: 1 },
                interaction_pos: GridPos { x: 6, y: 2 },
                default_check_duration_ticks: 4,
                default_auto_setup_ticks: 1,
                default_auto_run_ticks: 3,
            }],
            obstacles: Vec::new(),
            storage_slots: vec![
                StorageSlotDef {
                    id: StorageSlotId(1),
                    name: "1号样本架".to_owned(),
                    pos: GridPos { x: 1, y: 2 },
                    interaction_pos: GridPos { x: 1, y: 3 },
                },
                StorageSlotDef {
                    id: StorageSlotId(2),
                    name: "2号样本架".to_owned(),
                    pos: GridPos { x: 2, y: 2 },
                    interaction_pos: GridPos { x: 2, y: 3 },
                },
            ],
            samples: vec![
                SampleDef {
                    id: SampleId(1),
                    name: "血清样本-01".to_owned(),
                    home_slot: StorageSlotId(1),
                },
                SampleDef {
                    id: SampleId(2),
                    name: "血清样本-02".to_owned(),
                    home_slot: StorageSlotId(2),
                },
            ],
            reagent: None,
            initial_tasks: vec![
                InitialTaskDef {
                    station_id: StationId(1),
                    duration_ticks: Some(1),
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

    /// Validates all structural invariants of an S1–S10 scenario before initializing a world.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let is_s1 = self.schema_version == SCENARIO_SCHEMA_S1;
        let is_s2 = self.schema_version == SCENARIO_SCHEMA_S2;
        let is_s3 = self.schema_version == SCENARIO_SCHEMA_S3;
        let is_s4 = self.schema_version == SCENARIO_SCHEMA_S4;
        let is_s5 = self.schema_version == SCENARIO_SCHEMA_S5;
        let is_s6 = self.schema_version == SCENARIO_SCHEMA_S6;
        let is_s7 = self.schema_version == SCENARIO_SCHEMA_S7;
        let is_s8 = self.schema_version == SCENARIO_SCHEMA_S8;
        let is_s9 = self.schema_version == SCENARIO_SCHEMA_S9;
        let is_s10 = self.schema_version == SCENARIO_SCHEMA_S10;
        if !is_s1
            && !is_s2
            && !is_s3
            && !is_s4
            && !is_s5
            && !is_s6
            && !is_s7
            && !is_s8
            && !is_s9
            && !is_s10
        {
            return Err(ScenarioError::UnsupportedSchema {
                found: self.schema_version.clone(),
                expected: "pd-world-s1..s10-scenario-v1",
            });
        }
        if self.room.width < 3 || self.room.height < 3 {
            return Err(ScenarioError::InvalidRoomDimensions {
                width: self.room.width,
                height: self.room.height,
            });
        }
        for &obs in &self.obstacles {
            if !self.room.contains(obs) {
                return Err(ScenarioError::OutOfBounds {
                    label: "obstacle",
                    pos: obs,
                    room: self.room,
                });
            }
        }

        let mut station_ids = HashSet::new();
        let mut station_footprints = HashSet::new();
        for st in std::iter::once(&self.station).chain(self.extra_stations.iter()) {
            if !station_ids.insert(st.id) {
                return Err(ScenarioError::DuplicateStationId { station_id: st.id });
            }
            if !self.room.contains(st.footprint_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "station footprint",
                    pos: st.footprint_pos,
                    room: self.room,
                });
            }
            if !self.room.contains(st.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "station interaction spot",
                    pos: st.interaction_pos,
                    room: self.room,
                });
            }
            if st.footprint_pos == st.interaction_pos {
                return Err(ScenarioError::StationAndInteractionOverlap {
                    pos: st.footprint_pos,
                });
            }
            if self.obstacles.contains(&st.footprint_pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "station footprint",
                    pos: st.footprint_pos,
                });
            }
            if st.default_check_duration_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_check_duration_ticks,
                });
            }
            if st.default_auto_setup_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_auto_setup_ticks,
                });
            }
            if st.default_auto_run_ticks == 0 {
                return Err(ScenarioError::InvalidDuration {
                    duration_ticks: st.default_auto_run_ticks,
                });
            }
            station_footprints.insert(st.footprint_pos);
        }

        if !self.extra_workers.is_empty()
            && !is_s5
            && !is_s6
            && !is_s7
            && !is_s8
            && !is_s9
            && !is_s10
        {
            return Err(ScenarioError::SchemaForbidsExtraWorkers);
        }

        let mut slot_ids = HashSet::new();
        for slot in &self.storage_slots {
            if !slot_ids.insert(slot.id) {
                return Err(ScenarioError::DuplicateStorageSlotId { slot_id: slot.id });
            }
            if !self.room.contains(slot.pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "storage slot",
                    pos: slot.pos,
                    room: self.room,
                });
            }
            if !self.room.contains(slot.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "storage slot interaction",
                    pos: slot.interaction_pos,
                    room: self.room,
                });
            }
            if self.obstacles.contains(&slot.pos) || station_footprints.contains(&slot.pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "storage slot",
                    pos: slot.pos,
                });
            }
        }

        if let Some(reag) = &self.reagent {
            if !self.room.contains(reag.stock_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                    room: self.room,
                });
            }
            if !self.room.contains(reag.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent interaction",
                    pos: reag.interaction_pos,
                    room: self.room,
                });
            }
            if self.obstacles.contains(&reag.stock_pos)
                || station_footprints.contains(&reag.stock_pos)
            {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                });
            }
        }

        let mut sample_ids = HashSet::new();
        for smp in &self.samples {
            if !sample_ids.insert(smp.id) {
                return Err(ScenarioError::DuplicateSampleId { sample_id: smp.id });
            }
            if !slot_ids.contains(&smp.home_slot) {
                return Err(ScenarioError::UnknownSampleHomeSlot {
                    sample_id: smp.id,
                    slot_id: smp.home_slot,
                });
            }
        }

        let mut worker_ids = HashSet::new();
        for w in std::iter::once(&self.worker).chain(self.extra_workers.iter()) {
            if !worker_ids.insert(w.id) {
                return Err(ScenarioError::DuplicateWorkerId { worker_id: w.id });
            }
            if !self.room.contains(w.pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "worker",
                    pos: w.pos,
                    room: self.room,
                });
            }
            if station_footprints.contains(&w.pos) {
                return Err(ScenarioError::WorkerOnStationFootprint { pos: w.pos });
            }
            if self.obstacles.contains(&w.pos) {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "worker",
                    pos: w.pos,
                });
            }
        }

        if is_s1 {
            if !self.obstacles.is_empty() {
                return Err(ScenarioError::S1ForbidsObstacles);
            }
            if self.worker.pos != self.station.interaction_pos {
                return Err(ScenarioError::WorkerNotAtInteractionSpot {
                    worker_pos: self.worker.pos,
                    interaction_pos: self.station.interaction_pos,
                });
            }
        }
        for task in &self.initial_tasks {
            if !station_ids.contains(&task.station_id) {
                return Err(ScenarioError::UnknownTaskStation {
                    station_id: task.station_id,
                });
            }
            if let Some(wid) = task.assigned_worker
                && !worker_ids.contains(&wid)
            {
                return Err(ScenarioError::UnknownAssignedWorker { worker_id: wid });
            }
            if let Some(sid) = task.sample_id
                && !sample_ids.contains(&sid)
            {
                return Err(ScenarioError::UnknownTaskSample { sample_id: sid });
            }
            if let Some(follow) = &task.followup {
                if !station_ids.contains(&follow.station_id) {
                    return Err(ScenarioError::UnknownTaskStation {
                        station_id: follow.station_id,
                    });
                }
                if follow.load_ticks == 0 || follow.auto_ticks == 0 || follow.unload_ticks == 0 {
                    return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
                }
            }
            let d = task.duration_ticks.unwrap_or(if task.autonomous {
                self.station.default_auto_setup_ticks
            } else {
                self.station.default_check_duration_ticks
            });
            if d == 0 {
                return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
            }
            if task.autonomous {
                let auto_d = task
                    .auto_ticks
                    .unwrap_or(self.station.default_auto_run_ticks);
                if auto_d == 0 {
                    return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
                }
            }
        }
        Ok(())
    }
}
