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

/// Ordered physical effects. Business identifiers never participate in event ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalEvent {
    pub tick: SimTick,
    pub kind: PhysicalEventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicalEventKind {
    SupervisionChanged {
        process: crate::ProcessId,
        previous: Option<WorkerId>,
        current: Option<WorkerId>,
        attention_permille: u16,
    },
    AuthorizationExpired {
        worker: WorkerId,
        station: StationId,
    },
    EquipmentFault {
        station: StationId,
        process: crate::ProcessId,
    },
    StartAuthorized {
        station: StationId,
        process: crate::ProcessId,
        operator: WorkerId,
        remote: bool,
    },
    EquipmentServiced {
        station: StationId,
        job: JobId,
    },
    BatchLoaded {
        station: StationId,
        process: crate::ProcessId,
    },
    BatchStarted {
        station: StationId,
        process: crate::ProcessId,
    },
    BatchMemberCompleted {
        station: StationId,
        process: crate::ProcessId,
        member: usize,
        sample: Option<crate::SampleId>,
    },
    BatchCompleted {
        station: StationId,
        process: crate::ProcessId,
    },
    SupplyChanged {
        station: StationId,
        available: bool,
    },
    SampleCompromisedAtRest {
        sample: crate::SampleId,
        location: crate::SampleLocation,
    },
    SampleCompromisedInTransit {
        worker: WorkerId,
        sample: crate::SampleId,
    },
    SamplePickedUp {
        job: JobId,
        worker: WorkerId,
        sample: crate::SampleId,
    },
    SampleLoaded {
        station: StationId,
        sample: crate::SampleId,
        process: crate::ProcessId,
    },
    ProcessStarted {
        station: StationId,
        process: crate::ProcessId,
    },
    ProcessPhysicallyCompleted {
        station: StationId,
        process: crate::ProcessId,
    },
    OutputAvailable {
        station: StationId,
        sample: crate::SampleId,
    },
    SampleUnloaded {
        job: JobId,
        worker: WorkerId,
        sample: crate::SampleId,
    },
    SamplePlaced {
        sample: crate::SampleId,
        slot: crate::StorageSlotId,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct PhysicalEventLog(Vec<PhysicalEvent>);

impl PhysicalEventLog {
    pub(crate) fn push(&mut self, tick: SimTick, kind: PhysicalEventKind) {
        self.0.push(PhysicalEvent { tick, kind });
    }
    pub(crate) fn entries(&self) -> &[PhysicalEvent] {
        &self.0
    }
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}
