//! Pure work-selection policies. Neither policy owns world state or resources.
use crate::ids::{StationId, WorkerId};
use crate::lab::DispatchKey;
use crate::tasks::TaskId;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkSelectionMode {
    #[default]
    Greedy,
    Autonomous,
    Managed,
}

impl WorkSelectionMode {
    pub fn is_greedy(&self) -> bool {
        *self == Self::Greedy
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Greedy => "集中派工",
            Self::Autonomous => "自主接活",
            Self::Managed => "等待指派",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkDirective {
    pub task_id: TaskId,
    pub target_station_id: Option<StationId>,
    pub issued_at_ms: SimTime,
}

/// The request ends on the next lab commitment or after one simulated minute.
pub const RETURN_TO_WORK_WINDOW_MS: u64 = 60_000;

/// Pending intent queue bound shared by core and clients.
pub const MAX_QUEUED_JOBS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkProposal {
    pub worker_id: WorkerId,
    pub task_id: TaskId,
    pub target_station_id: StationId,
    pub storage_id: Option<StationId>,
    pub tool_id: Option<crate::ids::ToolId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredWorkProposal {
    pub proposal: WorkProposal,
    pub key: DispatchKey,
}

/// Original global ordering, including every legacy tie breaker.
pub struct GreedyDispatchPolicy;

impl GreedyDispatchPolicy {
    pub fn select(proposals: &[ScoredWorkProposal]) -> Option<WorkProposal> {
        proposals
            .iter()
            .min_by_key(|p| &p.key)
            .map(|p| p.proposal.clone())
    }
}

/// Scheduling order only. WorkGivers choose jobs within each worker; a saved
/// cursor rotates which worker gets the first opportunity for scarce resources.
pub struct WorkerTurnOrder;

impl WorkerTurnOrder {
    pub fn worker_order(worker_ids: &[WorkerId], after: Option<&WorkerId>) -> Vec<WorkerId> {
        let mut ids = worker_ids.to_vec();
        ids.sort();
        ids.dedup();
        if let Some(after) = after {
            let split = ids.partition_point(|id| id <= after);
            ids.rotate_left(split);
        }
        ids
    }
}
