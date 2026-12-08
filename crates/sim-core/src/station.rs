use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Authoritative ownership record pairing a worker and job occupying a station.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationOccupancy {
    pub worker_id: WorkerId,
    pub job_id: JobId,
}

/// Independent unattended autonomous process running on a station (`Building_WorkTableAutonomous`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutonomousProcess {
    pub task_id: TaskId,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub task_start_tick: SimTick,
    pub auto_start_tick: SimTick,
    pub walk_ticks: u64,
    pub setup_ticks: u64,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_auto_ticks: u64,
    #[serde(default)]
    pub sample_id: Option<SampleId>,
}

/// Authoritative runtime state for one station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    pub autonomous_process: Option<AutonomousProcess>,
    #[serde(default)]
    pub output_sample: Option<SampleId>,
}
