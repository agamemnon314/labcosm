mod board;

pub(crate) use board::{CancelStage, TaskBoard};

use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::material::FollowupStep;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Kind of task registered on the world task board.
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

/// Lifecycle state of a task on the world task board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress {
        worker_id: WorkerId,
        job_id: JobId,
        started_tick: SimTick,
    },
    AutonomousRunning {
        started_by: WorkerId,
        setup_job_id: JobId,
        auto_started_tick: SimTick,
    },
    AwaitingUnload {
        station_id: StationId,
        sample_id: SampleId,
        ready_tick: SimTick,
    },
    Cancelling {
        stage: String,
    },
    Completed {
        worker_id: WorkerId,
        job_id: JobId,
        completed_tick: SimTick,
    },
    Cancelled {
        cancelled_tick: SimTick,
    },
}

/// Authoritative persistent task record independent of any worker's active `Job`.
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

/// Explicit structured reason why a `Pending` task is currently blocked (`S9/S10` Factorio/RimWorld clarity).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum TaskBlockReason {
    MissingReagent {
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
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBlockInfo {
    pub task_id: TaskId,
    pub reason: TaskBlockReason,
}
