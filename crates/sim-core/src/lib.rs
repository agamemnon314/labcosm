#![forbid(unsafe_code)]

pub mod ids;
pub mod job;
pub mod reservation;
pub mod scenario;
pub mod spatial;
pub mod time;
pub mod world;

pub use ids::{JobDefId, JobId, RequestId, StationId, TaskId, UniqueIdsManager, WorkerId};
pub use job::{
    JOB_DEF_AUTONOMOUS_SETUP, JOB_DEF_MANUAL_CHECK, Job, JobCondition, JobDriver, PawnPather,
    TOIL_AUTONOMOUS_SETUP, TOIL_GOTO_INTERACTION, TOIL_MANUAL_CHECK, Toil, ToilCompleteMode,
};
pub use reservation::{ReservationManager, StationReservation};
pub use scenario::{
    GridPos, InitialTaskDef, RoomRect, SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2, SCENARIO_SCHEMA_S3,
    SCENARIO_SCHEMA_S4, SCENARIO_SCHEMA_S5, SCENARIO_SCHEMA_S6, ScenarioDef, ScenarioError,
    StationDef, WorkerDef,
};
pub use spatial::find_shortest_path;
pub use time::{MAX_SAFE_SIM_TICK, SimTick, TickManager};
pub use world::{
    AutonomousProcess, CancellationRecord, Command, CommandOutcome, CompletionRecord, RejectReason,
    SimError, SimLogEntry, StationOccupancy, StationState, StationView, TaskKind, TaskRecord,
    TaskStatus, WaitRequest, WorkerState, WorkerView, World, WorldView,
};
