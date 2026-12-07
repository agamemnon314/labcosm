#![forbid(unsafe_code)]

pub mod ids;
pub mod job;
pub mod scenario;
pub mod time;
pub mod world;

pub use ids::{JobDefId, JobId, StationId, UniqueIdsManager, WorkerId};
pub use job::{JOB_DEF_MANUAL_CHECK, Job, JobCondition, JobDriver, Toil, ToilCompleteMode};
pub use scenario::{
    GridPos, RoomRect, SCENARIO_SCHEMA_S1, ScenarioDef, ScenarioError, StationDef, WorkerDef,
};
pub use time::{MAX_SAFE_SIM_TICK, SimTick, TickManager};
pub use world::{
    Command, CommandOutcome, CompletionRecord, RejectReason, SimError, SimLogEntry,
    StationOccupancy, StationState, StationView, WorkerState, WorkerView, World, WorldView,
};
