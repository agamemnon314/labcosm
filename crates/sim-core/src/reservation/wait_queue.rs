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
