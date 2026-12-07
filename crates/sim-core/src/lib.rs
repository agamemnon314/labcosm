#![forbid(unsafe_code)]

pub mod agent;
pub mod commands;
pub mod dispatch;
pub mod event;
pub mod hash;
pub mod ids;
pub mod jobs;
pub mod lab;
pub mod needs;
pub mod policy;
pub mod resources;
pub mod rooms;
pub mod scenario;
pub mod snapshot;
pub mod spatial;
pub mod tasks;
pub mod think_tree;
pub mod time;
pub mod view;
pub mod world;

pub use agent::{
    ActionAffordance, AgentScorecard, AuthorityLevel, CommandDomain, LegalActionSpace,
};
pub use commands::{
    AdvanceReport, COMMAND_LOG_SCHEMA_VERSION, Command, CommandLogFile, CommandLogOrigin,
    CommandLogRecord, CommandOutcome, ENGINE_SEMANTICS_VERSION, TileEdit,
};
pub use dispatch::{WorkDirective, WorkSelectionMode};
pub use hash::{CANONICAL_HASH_VERSION, StateHash};
pub use ids::{
    AssignmentId, MaterialId, OperationId, OrderId, RecipeId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
pub use jobs::OrderPriority;
pub use policy::{
    AutoRestockRule, BacklogStandbyRule, DirtyCleaningBoostRule, ScenarioDiagnostic,
    ScenarioValidationReport, ScheduledIncidentDef, StandingPolicySet,
};
pub use scenario::{
    DayCycleConfig, SCENARIO_SCHEMA_VERSION, Scenario, ScenarioError, StationAvailability,
    StationKind, TimeAssignment, WorkCategory, WorkerDef,
};
pub use snapshot::{
    BranchComparisonReport, BranchRunSummary, ReplayReport, SNAPSHOT_SCHEMA_VERSION, Snapshot,
    SnapshotError,
};
pub use spatial::{GridPos, MapDef, Orientation, RoomDef, TileKind};
pub use tasks::{TaskBlockingReason, TaskId, TaskStatus, TaskView};
pub use time::{MAX_SAFE_SIM_TIME_MS, SimTime};
pub use view::{WaitingKind, WaitingReason, WorldView};
pub use world::{SimError, World};
