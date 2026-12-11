#![forbid(unsafe_code)]
#![warn(clippy::too_many_lines)]

mod aliquot_demo;
pub mod catalog;
pub mod environment;
pub mod ids;
pub mod job;
pub mod material;
pub use aliquot_demo::aliquot_demo_action;
pub use material::quantities::{
    BenchAction, BenchDef, BenchExecution, BenchKind, ContainerView, PortionId, QuantityView,
    VesselDef,
};
pub mod record;
pub mod reservation;
pub mod scenario;
pub mod snapshot;
pub mod spatial;
pub mod station;
pub use station::{ThermalCycle, ThermalDef, ThermalPhase};
pub mod task;
pub mod time;
pub mod worker;
pub mod world;

pub use catalog::{
    CleanroomGown, ContainerKind, DoorKind, EquipmentArchetype, EquipmentCapabilities,
    EquipmentProfile, FatigueStage, FootprintSize, InstitutionProfile, OperationDef,
    RoomProtectionDef, RoomZoneKind, SchedulePolicy, ServiceDef, StorageCondition,
    SupplyLossPolicy, WorkerRole, expand_footprint_cells,
};
pub use environment::{
    DoorDef, DoorState, DoorView, EnvTopologyError, EnvironmentImpact, EnvironmentState,
    FloorMarking, FloorMarkingKind, Furnishing, FurnitureKind, InterlockDef, RoomState, RoomView,
    RoomZoneDef, build_environment,
};
pub use ids::{
    BatchOrderId, CoopGroupId, DoorId, FamilyId, JobId, OperationScopeId, ProcessId, ReagentId,
    RequestId, RoomId, SampleId, SkillMask, SopId, StationId, StorageSlotId, TaskId,
    UniqueIdsManager, WorkerId,
};
pub use job::{
    DispatchPolicy, FinishEffect, Job, JobCondition, JobDriver, JobLease, PREEMPT_HYSTERESIS,
    PawnPather, TOIL_AUTONOMOUS_SETUP, TOIL_CONSUME_REAGENT, TOIL_GOTO_HOME_SLOT,
    TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE, TOIL_LOAD_SAMPLE,
    TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE, TOIL_PLACE_SAMPLE,
    TOIL_RETURN_REAGENT, TOIL_UNBOUND_WORK, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
    UNLOAD_ATTENTION_PERMILLE, UNLOAD_UTILITY,
};
pub use material::{
    DeclaredYield, FollowupStep, MaterialClaim, ProtectionSource, ReagentLedger, ReagentLedgerView,
    ReagentSupplyDef, SampleDef, SampleLocation, SampleState, StorageSlotDef, StorageSlotState,
    StorageSlotView, TypedReagentLedgerView, TypedReagentSupplyDef,
};
pub use record::{
    CancellationRecord, CompletionRecord, PhysicalEvent, PhysicalEventKind, SimLogEntry,
};
pub use reservation::{ReservationManager, StationReservation, WaitRequest};
pub use scenario::{
    GridPos, InitialTaskDef, PhysicalScenarioDef, RoomRect, SCENARIO_SCHEMA_S1, SCENARIO_SCHEMA_S2,
    SCENARIO_SCHEMA_S3, SCENARIO_SCHEMA_S4, SCENARIO_SCHEMA_S5, SCENARIO_SCHEMA_S6,
    SCENARIO_SCHEMA_S7, SCENARIO_SCHEMA_S8, SCENARIO_SCHEMA_S9, SCENARIO_SCHEMA_S10,
    SCENARIO_SCHEMA_S11, SCENARIO_SCHEMA_S13, SCENARIO_SCHEMA_S14, SCENARIO_SCHEMA_S15,
    SCENARIO_SCHEMA_S16, SCENARIO_SCHEMA_S17, ScenarioDef, ScenarioError, StationDef, WorkerDef,
    WorkflowScenarioOverlay,
};
pub use snapshot::{
    SNAPSHOT_SCHEMA_V3, SNAPSHOT_SCHEMA_V5, SNAPSHOT_SCHEMA_V6, SNAPSHOT_SCHEMA_V7,
    SNAPSHOT_SCHEMA_V8, SnapshotError,
};
pub use spatial::{IMPASSABLE_COST, NavigationGrid, SearchWorkspace, find_shortest_path};
pub use station::{
    BatchProcessRun, CompletionDisposition, EquipmentModeSpec, ProcessRun, ProcessStage,
    ServiceState, StartTrigger, StationOccupancy, StationState,
};
pub use task::{
    ActiveBatchRun, AtomicTaskSpec, AvailabilityMode, BatchDemand, BatchMemberRun, BatchOrderDef,
    BatchOrderRecord, BatchOrderView, BatchProcessMode, CancelStage, CompositeStatus,
    CompositeTaskView, CostSpec, Endpoint, FacilityRole, FacilitySpec, FacilityTarget,
    InterruptPolicy, MachineState, MaterialSpec, PersonnelSpec, PrecedenceEdge, PrecedenceEdgeView,
    PrecedenceKind, ReagentAmount, SampleFlowSpec, SopDef, SopEdgeDef, SopFacilityTarget,
    SopSampleMode, SopStepDef, SopView, StationBatchSpec, StationHoldPolicy, StnError,
    TaskBlockInfo, TaskBlockReason, TaskCostBreakdown, TaskGraphDef, TaskGraphView, TaskKind,
    TaskNode, TaskNodeDef, TaskNodeView, TaskRecord, TaskStatus, TimeSpec, WindowPolicy,
    lower_batch_order, validate_sop_catalog,
};
pub use time::{MAX_SAFE_SIM_TICK, SimTick, TickManager};
pub use worker::{
    Capability, CourseDef, CourseResult, Credential, CredentialPolicy, CredentialRule,
    CredentialScope, GownTransition, Practice, Proficiency, ShiftSchedule, ShiftWindow,
    TrainingProfile, WorkerErgonomics, WorkerState, WorkerTickActivity,
};
mod courier;
pub use courier::CourierPolicy;
pub use world::WorkerControl;
pub use world::{
    ActionBlock, ActionCategory, ActionCheck, ActionDiagnostic, ActionPhase, ActiveBatchView,
    AirlockPassage, AirlockView, AutonomousProcess, BatchMemberView, Command, CommandOutcome,
    CoopExecutionSession, CoopMember, CoopRole, ExecutionRef, GatePhase, HoldingForRecovery,
    InterlockView, ObservedBatchSummary, ObservedDoorView, ObservedReagentView, ObservedSampleView,
    ObservedSlotView, ObservedStationPanel, ObservedWorkerPresence, PhysicalAction,
    PhysicalProjection, ProcessRunView, RecordedCommand, RejectReason, ReplayError, RoomCapability,
    SampleView, SimError, StationReservationView, StationView, WorkerAction, WorkerObservation,
    WorkerPort, WorkerView, World, WorldIntervention, WorldSnapshot, WorldView,
};
