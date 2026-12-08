use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Historical completion record emitted exactly once per finished task/job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRecord {
    pub job_id: JobId,
    pub task_id: Option<TaskId>,
    pub worker_id: WorkerId,
    pub station_id: Option<StationId>,
    pub start_tick: SimTick,
    pub completed_tick: SimTick,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
    #[serde(default)]
    pub auto_ticks: u64,
}

/// Historical cancellation record emitted once per cleanly aborted task/job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancellationRecord {
    pub task_id: Option<TaskId>,
    pub job_id: Option<JobId>,
    pub worker_id: Option<WorkerId>,
    pub station_id: Option<StationId>,
    pub cancelled_tick: SimTick,
    pub was_moving: bool,
}

/// Traceable simulation log entry recording key lifecycle transitions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimLogEntry {
    pub tick: SimTick,
    pub kind: String,
    pub message: String,
}

/// Single authoritative writer for simulation trace logs (`R2`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct EventLog {
    entries: Vec<SimLogEntry>,
}

impl EventLog {
    #[must_use]
    pub(crate) fn with_init(tick: SimTick, kind: &str, message: &str) -> Self {
        Self {
            entries: vec![SimLogEntry {
                tick,
                kind: kind.to_owned(),
                message: message.to_owned(),
            }],
        }
    }

    pub(crate) fn record(&mut self, tick: SimTick, kind: &str, message: impl Into<String>) {
        self.entries.push(SimLogEntry {
            tick,
            kind: kind.to_owned(),
            message: message.into(),
        });
    }

    #[must_use]
    pub(crate) fn to_vec(&self) -> Vec<SimLogEntry> {
        self.entries.clone()
    }
}
