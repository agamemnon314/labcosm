mod assembly;
mod error;
pub use assembly::{PhysicalScenarioDef, WorkflowScenarioOverlay};
pub use error::ScenarioError;
mod presets_s11;
mod presets_s11_2;
mod presets_s11_3;
mod presets_s12;
mod presets_s13;
mod presets_s14;
mod presets_s15;
mod presets_s16;
mod presets_s17;
mod presets_s1_s5;
mod presets_s6_s10;
mod validate;
mod validate_env;
mod validate_graph;
mod validate_sop_thermal;

use crate::catalog::{EquipmentArchetype, FootprintSize, WorkerRole};
use crate::ids::{SampleId, SkillMask, StationId, WorkerId};
use crate::job::DispatchPolicy;
use crate::material::{
    FollowupStep, ReagentSupplyDef, SampleDef, StorageSlotDef, TypedReagentSupplyDef,
};
use crate::task::{BatchOrderDef, SopDef, StationBatchSpec, TaskGraphDef};
use crate::worker::{ShiftSchedule, WorkerErgonomics};
use serde::{Deserialize, Serialize};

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
/// Schema version tag for S13 scenarios (`catalog` archetypes + multi-cell/multi-spot stations).
pub const SCENARIO_SCHEMA_S13: &str = "pd-world-s13-scenario-v1";
/// Schema version tag for S14 scenarios (`environment`: multi-room partitions + airlock traversal + cleanliness).
pub const SCENARIO_SCHEMA_S14: &str = "pd-world-s14-scenario-v1";
/// Schema version tag for S15 scenarios (cold-chain exposure + `SopDef` catalog & `BatchOrderDef`).
pub const SCENARIO_SCHEMA_S15: &str = "pd-world-s15-scenario-v1";
/// Schema version tag for S16 scenarios (cleanroom gowning + piecewise fatigue / rest-zone recovery).
pub const SCENARIO_SCHEMA_S16: &str = "pd-world-s16-scenario-v1";
/// Physical commands and independent station processes.
pub const SCENARIO_SCHEMA_S17: &str = "pd-world-s17-scenario-v1";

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
    #[serde(default, skip_serializing_if = "crate::TrainingProfile::is_default")]
    pub training: crate::TrainingProfile,
    pub id: WorkerId,
    pub name: String,
    #[serde(default, skip_serializing_if = "WorkerRole::is_default")]
    pub role: WorkerRole,
    pub pos: GridPos,
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ergonomics: Option<WorkerErgonomics>,
}

impl Default for WorkerDef {
    fn default() -> Self {
        Self {
            training: Default::default(),
            id: WorkerId(1),
            name: String::new(),
            role: WorkerRole::Generalist,
            pos: GridPos::default(),
            skills: SkillMask::ALL,
            tray_capacity: 1,
            shift: None,
            ergonomics: None,
        }
    }
}

/// Initial station placement, batching regime, and configurable check durations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationDef {
    pub id: StationId,
    pub name: String,
    #[serde(default, skip_serializing_if = "EquipmentArchetype::is_default")]
    pub archetype: EquipmentArchetype,
    pub footprint_pos: GridPos,
    #[serde(default, skip_serializing_if = "FootprintSize::is_default")]
    pub footprint_size: FootprintSize,
    pub interaction_pos: GridPos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_interaction_pos: Vec<GridPos>,
    pub default_check_duration_ticks: u64,
    #[serde(default = "default_auto_setup_ticks")]
    pub default_auto_setup_ticks: u64,
    #[serde(default = "default_auto_run_ticks")]
    pub default_auto_run_ticks: u64,
    #[serde(default)]
    pub batch_spec: StationBatchSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_mode: Option<crate::station::EquipmentModeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_skills: Option<crate::ids::SkillMask>,
    #[serde(
        default,
        skip_serializing_if = "crate::EquipmentCapabilities::is_default"
    )]
    pub equipment: crate::EquipmentCapabilities,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obstacles: Vec<GridPos>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<crate::environment::DoorDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub room_zones: Vec<crate::environment::RoomZoneDef>,
    #[serde(default)]
    pub storage_slots: Vec<StorageSlotDef>,
    #[serde(default)]
    pub samples: Vec<SampleDef>,
    #[serde(default)]
    pub reagent: Option<ReagentSupplyDef>,
    #[serde(default)]
    pub reagents: Vec<TypedReagentSupplyDef>,
    #[serde(default, skip_serializing_if = "crate::InstitutionProfile::is_default")]
    pub institution: crate::InstitutionProfile,
    #[serde(default, skip_serializing_if = "crate::SchedulePolicy::is_default")]
    pub schedule_policy: crate::SchedulePolicy,
    #[serde(default)]
    pub initial_tasks: Vec<InitialTaskDef>,
    #[serde(default)]
    pub task_graph: Option<TaskGraphDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sops: Vec<SopDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub batch_orders: Vec<BatchOrderDef>,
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
            doors: Vec::new(),
            room_zones: Vec::new(),
            storage_slots: Vec::new(),
            samples: Vec::new(),
            reagent: None,
            reagents: Vec::new(),
            institution: crate::InstitutionProfile::default(),
            schedule_policy: crate::SchedulePolicy::default(),
            initial_tasks: Vec::new(),
            task_graph: None,
            sops: Vec::new(),
            batch_orders: Vec::new(),
            dispatch_policy: DispatchPolicy::default(),
        }
    }
}

impl ScenarioDef {
    #[must_use]
    pub fn s17_physical() -> Self {
        serde_json::from_str(include_str!("../../../../scenarios/s17_physical.json"))
            .expect("built-in physical scenario")
    }
}
