#![forbid(unsafe_code)]

pub mod commands;
pub mod event;
pub mod hash;
pub mod ids;
pub mod jobs;
pub mod lab;
pub mod resources;
pub mod rooms;
pub mod scenario;
pub mod snapshot;
pub mod spatial;
pub mod think_tree;
pub mod time;
pub mod view;
pub mod world;

pub use commands::{
    AdvanceReport, COMMAND_LOG_SCHEMA_VERSION, Command, CommandLogFile, CommandLogOrigin,
    CommandLogRecord, CommandOutcome, ENGINE_SEMANTICS_VERSION, TileEdit,
};
pub use hash::{CANONICAL_HASH_VERSION, StateHash};
pub use ids::{
    AssignmentId, MaterialId, OperationId, OrderId, RecipeId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
pub use jobs::OrderPriority;
pub use scenario::{
    DayCycleConfig, SCENARIO_SCHEMA_VERSION, Scenario, ScenarioError, StationAvailability,
    StationKind, TimeAssignment, WorkCategory,
};
pub use snapshot::{
    BranchComparisonReport, BranchRunSummary, ReplayReport, SNAPSHOT_SCHEMA_VERSION, Snapshot,
    SnapshotError,
};
pub use spatial::{GridPos, MapDef, Orientation, RoomDef, TileKind};
pub use time::{MAX_SAFE_SIM_TIME_MS, SimTime};
pub use view::{WaitingKind, WaitingReason, WorldView};
pub use world::{SimError, World};
