use crate::ids::{RequestId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Pending request from a worker waiting for a station (management intent, NOT reservation ownership).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitRequest {
    pub id: RequestId,
    pub worker_id: WorkerId,
    pub task_id: TaskId,
    pub station_id: StationId,
    pub submitted_tick: SimTick,
}

/// Single-owner queue for worker station-wait intent (`R2`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct WaitQueue {
    requests: Vec<WaitRequest>,
}

impl WaitQueue {
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.requests.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &WaitRequest> {
        self.requests.iter()
    }

    #[must_use]
    pub(crate) fn get(&self, idx: usize) -> &WaitRequest {
        &self.requests[idx]
    }

    #[must_use]
    pub(crate) fn find_by_worker(&self, worker_id: WorkerId) -> Option<&WaitRequest> {
        self.requests.iter().find(|r| r.worker_id == worker_id)
    }

    #[must_use]
    pub(crate) fn index_of(&self, request_id: RequestId) -> Option<usize> {
        self.requests.iter().position(|r| r.id == request_id)
    }

    pub(crate) fn submit(&mut self, req: WaitRequest) {
        self.requests.push(req);
    }

    pub(crate) fn remove(&mut self, idx: usize) -> WaitRequest {
        self.requests.remove(idx)
    }

    pub(crate) fn remove_by_task(&mut self, task_id: TaskId) {
        self.requests.retain(|r| r.task_id != task_id);
    }

    pub(crate) fn remove_by_worker(&mut self, worker_id: WorkerId) {
        self.requests.retain(|r| r.worker_id != worker_id);
    }

    #[must_use]
    pub(crate) fn to_vec(&self) -> Vec<WaitRequest> {
        self.requests.clone()
    }
}
