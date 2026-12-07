use crate::commands::{CommandLogFile, CommandLogRecord};
use crate::dispatch::{WorkDirective, WorkSelectionMode};
use crate::event::ScheduledEvent;
use crate::hash::StateHash;
use crate::ids::{
    AssignmentId, IdCounters, MaterialId, OperationId, OrderId, SampleId, StationId, ToolId,
    WorkRequestId, WorkerId,
};
use crate::jobs::{Assignment, ExperimentOrder, JobCondition, Operation, WorkRequest};
use crate::lab::{StationState, WorkerState};
use crate::policy::StandingPolicySet;
use crate::resources::{MaterialLedger, ReservationIndex, Sample, SharedTool};
use crate::scenario::Scenario;
use crate::time::SimTime;
use crate::view::{AuditEvent, StationMetricsView, WaitingKind, WorkerMetricsView};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

pub const SNAPSHOT_SCHEMA_VERSION: &str = "pd-world-snapshot-v2";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WaitingSinceEntry {
    pub subject_id: String,
    pub resource_id: String,
    pub kind: WaitingKind,
    pub since_ms: SimTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalWorldState {
    pub now_ms: SimTime,
    pub scenario_hash: StateHash,
    pub id_counters: IdCounters,
    pub next_event_sequence: u64,
    pub next_command_sequence: u64,
    pub pending_dispatch_at: Option<SimTime>,
    pub events_processed_total: u64,
    pub stations: BTreeMap<StationId, StationState>,
    pub workers: BTreeMap<WorkerId, WorkerState>,
    pub samples: BTreeMap<SampleId, Sample>,
    pub orders: BTreeMap<OrderId, ExperimentOrder>,
    pub materials: BTreeMap<MaterialId, MaterialLedger>,
    pub tools: BTreeMap<ToolId, SharedTool>,
    pub work_requests: BTreeMap<WorkRequestId, WorkRequest>,
    pub assignments: BTreeMap<AssignmentId, Assignment>,
    pub operations: BTreeMap<OperationId, Operation>,
    pub reservations: ReservationIndex,
    pub event_queue: Vec<ScheduledEvent>,
    pub waiting_since: Vec<WaitingSinceEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_override: Option<crate::spatial::MapDef>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub next_custom_station_num: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_room_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub god_mode: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub god_mode_tainted: bool,
    #[serde(default, skip_serializing_if = "StandingPolicySet::is_empty")]
    pub standing_policies: StandingPolicySet,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending_deliveries: BTreeMap<MaterialId, u8>,
    #[serde(default, skip_serializing_if = "WorkSelectionMode::is_greedy")]
    pub work_selection_mode: WorkSelectionMode,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub worker_work_modes: BTreeMap<WorkerId, WorkSelectionMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub work_queues: BTreeMap<WorkerId, Vec<WorkDirective>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy_cursor: Option<WorkerId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub return_to_work_until: BTreeMap<WorkerId, SimTime>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pending_job_interruptions: BTreeMap<WorkerId, JobCondition>,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: String,
    pub engine_semantics_version: String,
    pub canonical_hash_version: String,
    pub scenario: Scenario,
    pub state: CanonicalWorldState,
    pub expected_state_hash: StateHash,
    #[serde(default)]
    pub audit_log: Vec<AuditEvent>,
    #[serde(default)]
    pub command_records: Vec<CommandLogRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotError {
    pub message: String,
}

impl SnapshotError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SnapshotError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchRunSummary {
    pub branch_name: String,
    pub commands_applied: usize,
    pub final_now_ms: SimTime,
    pub final_state_hash: StateHash,
    pub total_orders: usize,
    pub completed_orders: usize,
    pub in_progress_orders: usize,
    pub blocked_orders: usize,
    pub all_orders_completed: bool,
    pub lab_settled_and_clean: bool,
    pub completed_order_durations_ms: Vec<u64>,
    pub avg_completed_order_duration_ms: Option<u64>,
    pub waiting_counts_by_kind: BTreeMap<WaitingKind, usize>,
    pub station_metrics: BTreeMap<StationId, StationMetricsView>,
    pub worker_metrics: BTreeMap<WorkerId, WorkerMetricsView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchComparisonReport {
    pub origin_snapshot_hash: StateHash,
    pub origin_time_ms: SimTime,
    pub until_ms: SimTime,
    pub branch_a: BranchRunSummary,
    pub branch_b: BranchRunSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayReport {
    pub scenario_hash: StateHash,
    pub until_ms: SimTime,
    pub commands_replayed: usize,
    pub final_state_hash: StateHash,
    pub completed_orders: usize,
    pub total_orders: usize,
    pub all_orders_completed: bool,
    pub lab_settled_and_clean: bool,
    pub command_log: CommandLogFile,
}
