use crate::hash::StateHash;
use crate::ids::{MaterialId, OrderId, RecipeId, StationId, ToolId, WorkerId};
use crate::jobs::OrderPriority;
use crate::scenario::WorkCategory;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};

pub const COMMAND_LOG_SCHEMA_VERSION: &str = "pd-world-command-log-v1";
pub const ENGINE_SEMANTICS_VERSION: &str = "0.2.0";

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
