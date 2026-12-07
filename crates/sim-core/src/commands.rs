use crate::agent::{AuthorityLevel, CommandDomain};
use crate::dispatch::WorkSelectionMode;
use crate::hash::StateHash;
use crate::ids::{MaterialId, OrderId, RecipeId, StationId, ToolId, WorkerId};
use crate::jobs::OrderPriority;
use crate::policy::StandingPolicySet;
use crate::scenario::{StationKind, TimeAssignment, WorkCategory, WorkerDef};
use crate::spatial::{GridPos, Orientation, TileKind};
use crate::tasks::TaskId;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};

pub const COMMAND_LOG_SCHEMA_VERSION: &str = "pd-world-command-log-v1";
pub const ENGINE_SEMANTICS_VERSION: &str = "0.3.0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileEdit {
    pub pos: GridPos,
    pub tile: TileKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    AddOrder {
        #[serde(default)]
        order_code: Option<String>,
        recipe_id: RecipeId,
        priority: OrderPriority,
    },
    RestockMaterial {
        material_id: MaterialId,
        quantity: u64,
    },
    SetOrderPriority {
        order_id: OrderId,
        priority: OrderPriority,
    },
    SetWorkerPreference {
        worker_id: WorkerId,
        category: WorkCategory,
        rank: u8,
    },
    SetWorkerActive {
        worker_id: WorkerId,
        active: bool,
    },
    SetWorkSelectionMode {
        mode: WorkSelectionMode,
    },
    SetWorkerWorkMode {
        worker_id: WorkerId,
        /// None clears the override and follows the world's mode.
        mode: Option<WorkSelectionMode>,
    },
    AssignTask {
        worker_id: WorkerId,
        task_id: TaskId,
        #[serde(default)]
        target_station_id: Option<StationId>,
    },
    EnqueueTask {
        worker_id: WorkerId,
        task_id: TaskId,
        #[serde(default)]
        target_station_id: Option<StationId>,
    },
    InterruptWorkerJob {
        worker_id: WorkerId,
    },
    ClearWorkerDirective {
        worker_id: WorkerId,
    },
    RequestWorkerReturn {
        worker_id: WorkerId,
    },
    SetStationActive {
        station_id: StationId,
        active: bool,
    },
    EnableStandbyStation {
        station_id: StationId,
    },
    SetToolAccepting {
        tool_id: ToolId,
        accepting: bool,
    },
    InjectFault {
        station_id: StationId,
        #[serde(default)]
        auto_repair_after_ms: Option<u64>,
        #[serde(default)]
        reason: Option<String>,
    },
    RepairStation {
        station_id: StationId,
    },
    CancelOrder {
        order_id: OrderId,
    },
    PaintTiles {
        edits: Vec<TileEdit>,
        #[serde(default)]
        room_label_zh: Option<String>,
    },
    PlaceStation {
        #[serde(default)]
        station_id: Option<String>,
        #[serde(default)]
        name_zh: Option<String>,
        station_kind: StationKind,
        top_left: GridPos,
        #[serde(default)]
        orientation: Orientation,
    },
    DemolishStation {
        station_id: StationId,
    },
    SetWorkerSchedule {
        worker_id: WorkerId,
        hours: Vec<u8>,
        assignment: TimeAssignment,
    },
    NudgeWorker {
        // Legacy replay command. New clients use RequestWorkerReturn.
        worker_id: WorkerId,
    },
    SetStandingPolicies {
        policies: StandingPolicySet,
    },
    SetGodMode {
        enabled: bool,
    },
    SpawnWorker {
        worker: WorkerDef,
    },
    RemoveWorker {
        worker_id: WorkerId,
    },
    DirectorGrantMaterial {
        material_id: MaterialId,
        quantity: u64,
    },
}

impl Command {
    pub fn domain(&self) -> CommandDomain {
        match self {
            Self::AddOrder { .. }
            | Self::RestockMaterial { .. }
            | Self::SetOrderPriority { .. }
            | Self::SetWorkerPreference { .. }
            | Self::SetWorkerActive { .. }
            | Self::SetWorkSelectionMode { .. }
            | Self::SetWorkerWorkMode { .. }
            | Self::AssignTask { .. }
            | Self::EnqueueTask { .. }
            | Self::InterruptWorkerJob { .. }
            | Self::ClearWorkerDirective { .. }
            | Self::RequestWorkerReturn { .. }
            | Self::SetStationActive { .. }
            | Self::EnableStandbyStation { .. }
            | Self::SetToolAccepting { .. }
            | Self::CancelOrder { .. }
            | Self::SetWorkerSchedule { .. }
            | Self::NudgeWorker { .. }
            | Self::SetStandingPolicies { .. } => CommandDomain::Policy,

            Self::InjectFault { .. }
            | Self::RepairStation { .. }
            | Self::PaintTiles { .. }
            | Self::PlaceStation { .. }
            | Self::DemolishStation { .. }
            | Self::SpawnWorker { .. }
            | Self::RemoveWorker { .. }
            | Self::DirectorGrantMaterial { .. } => CommandDomain::Director,

            Self::SetGodMode { .. } => CommandDomain::Meta,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub command_sequence: u64,
    pub sim_time_ms: SimTime,
    pub boundary: String,
    pub accepted: bool,
    pub reason_code: String,
    pub message_zh: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandLogOrigin {
    Scenario {
        scenario_hash: StateHash,
    },
    Snapshot {
        origin_snapshot_hash: StateHash,
        origin_time_ms: SimTime,
        start_command_sequence: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandLogRecord {
    pub command_sequence: u64,
    pub sim_time_ms: SimTime,
    pub boundary: String,
    pub command: Command,
    pub accepted: bool,
    pub reason_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<AuthorityLevel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandLogFile {
    pub schema_version: String,
    pub engine_semantics_version: String,
    pub origin: CommandLogOrigin,
    pub records: Vec<CommandLogRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvanceReport {
    pub from_ms: SimTime,
    pub to_ms: SimTime,
    pub events_processed: usize,
    pub state_hash: StateHash,
}
