#![forbid(unsafe_code)]

pub mod ids;
pub mod job;
pub mod material;
pub mod reservation;
pub mod scenario;
pub mod snapshot;
pub mod spatial;
pub mod time;
pub mod world;

pub use ids::{
    JobDefId, JobId, RequestId, SampleId, StationId, StorageSlotId, TaskId, UniqueIdsManager,
    WorkerId,
};
pub use job::{
    JOB_DEF_AUTONOMOUS_SETUP, JOB_DEF_MANUAL_CHECK, JOB_DEF_SAFE_RETURN, JOB_DEF_SAMPLE_LOAD,
    JOB_DEF_SAMPLE_UNLOAD_RETURN, Job, JobCondition, JobDriver, PawnPather, TOIL_AUTONOMOUS_SETUP,
    TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE,
    TOIL_LOAD_SAMPLE, TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE,
    TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
pub use material::{
    FollowupStep, ReagentLedger, ReagentLedgerView, ReagentSupplyDef, SampleDef, SampleLocation,
    SampleState, SampleView, StorageSlotDef, StorageSlotState, StorageSlotView,
};
pub use reservation::{ReservationManager, StationReservation};
pub use scenario::{
    GridPos, InitialTaskDef, RoomRect, SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2, SCENARIO_SCHEMA_S3,
    SCENARIO_SCHEMA_S4, SCENARIO_SCHEMA_S5, SCENARIO_SCHEMA_S6, SCENARIO_SCHEMA_S7,
    SCENARIO_SCHEMA_S8, SCENARIO_SCHEMA_S9, SCENARIO_SCHEMA_S10, ScenarioDef, ScenarioError,
    StationDef, WorkerDef,
};
pub use snapshot::{
    RecordedCommand, ReplayError, SNAPSHOT_SCHEMA_V1, SnapshotError, WorldSnapshot,
};
pub use spatial::{IMPASSABLE_COST, NavigationGrid, SearchWorkspace, find_shortest_path};
pub use time::{MAX_SAFE_SIM_TICK, SimTick, TickManager};
pub use world::{
    AutonomousProcess, CancellationRecord, Command, CommandOutcome, CompletionRecord, RejectReason,
    SimError, SimLogEntry, StationOccupancy, StationState, StationView, TaskBlockInfo,
    TaskBlockReason, TaskKind, TaskRecord, TaskStatus, WaitRequest, WorkerState, WorkerView, World,
    WorldView,
};
