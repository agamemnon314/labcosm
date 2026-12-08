mod presets_s11;
mod presets_s11_2;
mod presets_s11_3;
mod presets_s12;
mod presets_s1_s5;
mod presets_s6_s10;
mod validate;
mod validate_graph;

use crate::ids::{ReagentId, SampleId, SkillMask, StationId, StorageSlotId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{
    FollowupStep, ReagentSupplyDef, SampleDef, StorageSlotDef, TypedReagentSupplyDef,
};
use crate::task::{StationBatchSpec, TaskGraphDef};
use crate::worker::ShiftSchedule;
use serde::{Deserialize, Serialize};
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
/// Schema version tag for S11 scenarios (`TaskGraph` + 4-class GPR + 5D specs).
pub const SCENARIO_SCHEMA_S11: &str = "pd-world-s11-scenario-v1";

fn default_auto_setup_ticks() -> u64 {
    2
}

fn default_auto_run_ticks() -> u64 {
    6
}

fn default_tray_capacity() -> u32 {
    1
}

/// Integer grid cell inside the room.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
}

impl Default for WorkerDef {
    fn default() -> Self {
        Self {
            id: WorkerId(1),
            name: String::new(),
            pos: GridPos::default(),
            skills: SkillMask::ALL,
            tray_capacity: 1,
            shift: None,
        }
    }
}

/// Initial station placement, batching regime, and configurable check durations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default)]
    pub batch_spec: StationBatchSpec,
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

/// Declarative S1–S11 scenario configuration.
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
    pub reagents: Vec<TypedReagentSupplyDef>,
    #[serde(default)]
    pub initial_tasks: Vec<InitialTaskDef>,
    #[serde(default)]
    pub task_graph: Option<TaskGraphDef>,
    #[serde(default, skip_serializing_if = "DispatchPolicy::is_default")]
    pub dispatch_policy: DispatchPolicy,
}

impl Default for ScenarioDef {
    fn default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S11.to_owned(),
            id: String::new(),
            title: String::new(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef::default(),
            extra_workers: Vec::new(),
            station: StationDef::default(),
            extra_stations: Vec::new(),
            obstacles: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            reagents: Vec::new(),
            initial_tasks: Vec::new(),
            task_graph: None,
            dispatch_policy: DispatchPolicy::default(),
        }
    }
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
    InvalidTrayCapacity {
        worker_id: WorkerId,
        tray_capacity: u32,
    },
    InvalidShiftSchedule {
        worker_id: WorkerId,
        reason: String,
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
    DuplicateReagentId {
        reagent_id: ReagentId,
    },
    UnknownTaskReagent {
        reagent_id: ReagentId,
    },
    InvalidTaskGraph {
        reason: String,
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
            Self::InvalidTrayCapacity {
                worker_id,
                tray_capacity,
            } => write!(
                f,
                "worker {worker_id} tray_capacity must be >= 1, got {tray_capacity}"
            ),
            Self::InvalidShiftSchedule { worker_id, reason } => {
                write!(f, "worker {worker_id} invalid shift schedule: {reason}")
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
            _ => self.fmt_entity_and_graph_error(f),
        }
    }
}

impl ScenarioError {
    fn fmt_entity_and_graph_error(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
            Self::DuplicateReagentId { reagent_id } => {
                write!(f, "duplicate reagent ID {reagent_id}")
            }
            Self::UnknownTaskReagent { reagent_id } => {
                write!(f, "task graph references unknown reagent {reagent_id}")
            }
            Self::InvalidTaskGraph { reason } => {
                write!(f, "invalid task_graph: {reason}")
            }
            _ => unreachable!("handled in Display::fmt"),
        }
    }
}

impl std::error::Error for ScenarioError {}
