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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkProposal {
    pub worker_id: WorkerId,
    pub task_id: TaskId,
    pub target_station_id: StationId,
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

/// Each eligible worker pulls their own preferred task. A persisted cursor
/// rotates the first opportunity between workers when scarce work appears.
pub struct AutonomousWorkerPolicy;

impl AutonomousWorkerPolicy {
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

    pub fn select_for_worker(
        worker_id: &WorkerId,
        proposals: &[ScoredWorkProposal],
    ) -> Option<WorkProposal> {
        proposals
            .iter()
            .filter(|p| &p.proposal.worker_id == worker_id)
            .min_by_key(|p| &p.key)
            .map(|p| p.proposal.clone())
    }
}
