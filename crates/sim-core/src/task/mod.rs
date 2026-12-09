pub mod batch;
mod graph;
mod lowering;
pub mod precedence;
mod progress;
mod projection;
mod queries;
mod ready;
pub mod sop;
pub mod spec;

pub(crate) use crate::station::batch::BatchController;
pub use crate::station::batch::{
    ActiveBatchRun, AvailabilityMode, BatchMemberRun, BatchProcessMode, MachineState,
    StationBatchSpec,
};
pub(crate) use graph::TaskGraph;
pub(crate) use lowering::{
    build_from_task_graph_def, lower_initial_task, lower_legacy_runtime_task, nodes_from_graph_def,
};
pub use precedence::{Endpoint, PrecedenceEdge, PrecedenceKind, StnError, WindowPolicy};
pub use projection::{CompositeTaskView, PrecedenceEdgeView, TaskGraphView, TaskNodeView};
pub use sop::{
    BatchOrderDef, BatchOrderRecord, BatchOrderView, SopDef, SopEdgeDef, SopFacilityTarget,
    SopSampleMode, SopStepDef, SopView, lower_batch_order, validate_sop_catalog,
};
pub use spec::{
    AtomicTaskSpec, BatchDemand, CostSpec, FacilityRole, FacilitySpec, FacilityTarget,
    InterruptPolicy, MaterialSpec, PersonnelSpec, ReagentAmount, SampleFlowSpec, StationHoldPolicy,
    TaskCostBreakdown, TimeSpec,
};

use crate::ids::{JobId, ReagentId, RoomId, SampleId, SkillMask, StationId, TaskId, WorkerId};
use crate::material::FollowupStep;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Canonical cancellation stage enum replacing stringly-typed `stage: String` (`S11.1+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelStage {
    WaitingAutoFinishForRecovery,
    AwaitingUnloadForCancel,
    SafeUnloadAndReturn,
    SafeUnloadStrandedUpstream,
    UnloadingAndReturning,
    ReturningCarriedMaterials,
}

impl CancelStage {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::WaitingAutoFinishForRecovery => "等待设备完成并安全回收样品",
            Self::AwaitingUnloadForCancel => "等待卸载并归位样品",
            Self::SafeUnloadAndReturn => "安全卸载并归位样品",
            Self::SafeUnloadStrandedUpstream => "安全卸载上游滞留样品并归位",
            Self::UnloadingAndReturning => "正在卸载/送回样品归位",
            Self::ReturningCarriedMaterials => "安全退回手中样品/试剂",
        }
    }
}

/// Legacy & projected kind descriptor for an atomic task (`S1–S11.1`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskKind {
    ManualCheck {
        duration_ticks: u64,
    },
    AutonomousSelfCheck {
        setup_ticks: u64,
        auto_ticks: u64,
    },
    SampleProcess {
        sample_id: SampleId,
        load_ticks: u64,
        auto_ticks: u64,
        unload_ticks: u64,
        reagent_cost: u32,
        #[serde(default)]
        source_station: Option<StationId>,
        #[serde(default)]
        followup: Option<FollowupStep>,
    },
}

/// Lifecycle state of an atomic task node inside [`TaskGraph`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Suspended {
        last_worker_id: WorkerId,
        suspended_tick: SimTick,
        work_progress_ticks: u64,
    },
    InProgress {
        worker_id: WorkerId,
        job_id: JobId,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        co_workers: Vec<(WorkerId, JobId)>,
        started_tick: SimTick,
    },
    AutonomousRunning {
        started_by: WorkerId,
        setup_job_id: JobId,
        auto_started_tick: SimTick,
    },
    HoldingForEndGate {
        station_id: Option<StationId>,
        worker_id: Option<WorkerId>,
        job_id: Option<JobId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        co_workers: Vec<(WorkerId, JobId)>,
        since_tick: SimTick,
    },
    AwaitingUnload {
        station_id: StationId,
        sample_id: SampleId,
        ready_tick: SimTick,
    },
    Cancelling {
        stage: CancelStage,
    },
    Completed {
        worker_id: WorkerId,
        job_id: JobId,
        completed_tick: SimTick,
    },
    Cancelled {
        cancelled_tick: SimTick,
    },
    Expired {
        expired_tick: SimTick,
        predecessor: TaskId,
        kind: PrecedenceKind,
    },
    Skipped,
}

/// Lifecycle state of a nested hierarchical composite span node (`S11.1+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompositeStatus {
    Pending,
    Active {
        started_tick: SimTick,
    },
    HoldingForEndGate {
        started_tick: SimTick,
        ready_since_tick: SimTick,
    },
    Completed {
        started_tick: SimTick,
        completed_tick: SimTick,
    },
    Cancelled {
        cancelled_tick: SimTick,
    },
    Expired {
        expired_tick: SimTick,
        predecessor: TaskId,
        kind: PrecedenceKind,
    },
    Skipped,
}

/// Runtime node inside [`TaskGraph`]: either a nested `Composite` span or an indivisible `Atomic` event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node_kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum TaskNode {
    Composite {
        id: TaskId,
        name: String,
        #[serde(default)]
        parent_id: Option<TaskId>,
        children: Vec<TaskId>,
        #[serde(default)]
        optional: bool,
        status: CompositeStatus,
        #[serde(default)]
        cancel_requested: bool,
        #[serde(default)]
        accrued_cost: TaskCostBreakdown,
    },
    Atomic {
        id: TaskId,
        name: String,
        #[serde(default)]
        parent_id: Option<TaskId>,
        #[serde(default)]
        optional: bool,
        legacy_kind: Option<TaskKind>,
        spec: Box<AtomicTaskSpec>,
        #[serde(default)]
        bound_station: Option<StationId>,
        #[serde(default)]
        assigned_worker: Option<WorkerId>,
        #[serde(default = "default_true")]
        auto_claim: bool,
        status: TaskStatus,
        created_tick: SimTick,
        #[serde(default)]
        started_tick: Option<SimTick>,
        #[serde(default)]
        completed_tick: Option<SimTick>,
        #[serde(default)]
        estimated_end_tick: Option<SimTick>,
        #[serde(default)]
        work_progress_ticks: u64,
        #[serde(default)]
        resume_credit_permille: u16,
        #[serde(default)]
        cancel_requested: bool,
        #[serde(default)]
        legacy_parent_task_id: Option<TaskId>,
        #[serde(default)]
        accrued_cost: TaskCostBreakdown,
    },
}

/// Declarative definition of a [`TaskNode`] in a scenario or `EnqueueTaskGraph` command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node_kind", rename_all = "snake_case")]
pub enum TaskNodeDef {
    Composite {
        id: TaskId,
        name: String,
        #[serde(default)]
        parent_id: Option<TaskId>,
        children: Vec<TaskId>,
        #[serde(default)]
        optional: bool,
    },
    Atomic {
        id: TaskId,
        name: String,
        #[serde(default)]
        parent_id: Option<TaskId>,
        #[serde(default)]
        optional: bool,
        spec: Box<AtomicTaskSpec>,
        #[serde(default)]
        assigned_worker: Option<WorkerId>,
        #[serde(default = "default_true")]
        auto_claim: bool,
    },
}

/// Declarative task hierarchy + 4-class GPR precedence graph (`S11.1+`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskGraphDef {
    pub nodes: Vec<TaskNodeDef>,
    #[serde(default)]
    pub edges: Vec<PrecedenceEdge>,
}

/// Projected flat atomic task view kept for `S1–S10` compatibility in `WorldView.tasks`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: TaskId,
    pub station_id: StationId,
    pub kind: TaskKind,
    pub assigned_worker: Option<WorkerId>,
    pub auto_claim: bool,
    pub status: TaskStatus,
    pub created_tick: SimTick,
    #[serde(default)]
    pub cancel_requested: bool,
    #[serde(default)]
    pub parent_task_id: Option<TaskId>,
}

/// Explicit structured reason why a task is currently blocked (`S9–S11.1`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum TaskBlockReason {
    EquipmentFault {
        station_id: StationId,
    },
    EquipmentUnderRepair {
        station_id: StationId,
    },
    EquipmentWithoutSupply {
        station_id: StationId,
    },
    OperationVersionRequired {
        station_id: StationId,
    },
    CredentialRequired {
        station_id: StationId,
    },
    MissingReagent {
        required: u32,
        reservable: u32,
    },
    MissingTypedReagent {
        reagent_id: ReagentId,
        required: u32,
        reservable: u32,
    },
    DownstreamStationBusy {
        station_id: StationId,
    },
    StationOutputBlocked {
        station_id: StationId,
        blocking_sample: SampleId,
    },
    StationBusy {
        station_id: StationId,
    },
    SampleUnavailable {
        sample_id: SampleId,
    },
    BeforeReleaseTick {
        release_tick: SimTick,
    },
    WaitingPrecedence {
        predecessor: TaskId,
        kind: PrecedenceKind,
        earliest_tick: Option<SimTick>,
    },
    HoldingEndGate {
        predecessor: TaskId,
        kind: PrecedenceKind,
        earliest_tick: Option<SimTick>,
    },
    NoQualifiedWorker {
        required_skills: SkillMask,
    },
    WorkerAttentionExceeded {
        required_permille: u16,
        available_permille: u16,
    },
    WorkerOffShift {
        next_on_duty_tick: Option<SimTick>,
    },
    WorkerFatigued {
        worker_id: WorkerId,
        fatigue_permille: u16,
        resume_threshold_permille: u16,
    },
    WaitingBatchFormation {
        station_id: StationId,
        family_id: Option<crate::ids::FamilyId>,
        ready_units: u32,
        min_units: u32,
        earliest_dispatch_tick: Option<SimTick>,
    },
    MachineNeedsCip {
        station_id: StationId,
        last_family: crate::ids::FamilyId,
    },
    MachineNeedsChangeover {
        station_id: StationId,
        current_family: crate::ids::FamilyId,
        required_family: crate::ids::FamilyId,
    },
    RoomCleanlinessTooLow {
        room_id: RoomId,
        current_permille: u16,
        required_permille: u16,
    },
    SampleThermallyCompromised {
        sample_id: SampleId,
        exposure_ticks: u32,
        max_exposure_ticks: u32,
    },
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBlockInfo {
    pub task_id: TaskId,
    pub reason: TaskBlockReason,
}
