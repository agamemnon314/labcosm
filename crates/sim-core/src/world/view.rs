use crate::ids::{JobId, SampleId, StationId, WorkerId};
use crate::material::{ReagentLedgerView, SampleView, StorageSlotView};
use crate::record::{CancellationRecord, CompletionRecord, SimLogEntry};
use crate::reservation::{StationReservation, WaitRequest};
use crate::scenario::{GridPos, RoomRect};
use crate::station::{AutonomousProcess, StationOccupancy};
use crate::task::{TaskBlockInfo, TaskRecord};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Read-only UI/headless projection of [`crate::World`] state (`view()` has zero side effects).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    pub busy: bool,
    pub moving: bool,
    pub cur_toil_kind: Option<String>,
    pub path_remaining: Vec<GridPos>,
    pub active_job_id: Option<JobId>,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_duration: u64,
    pub carried_sample: Option<SampleId>,
    pub carried_reagent: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    pub occupied_by: Option<StationOccupancy>,
    pub autonomous: Option<AutonomousProcess>,
    pub output_sample: Option<SampleId>,
    pub is_busy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    pub scenario_id: String,
    pub scenario_title: String,
    pub room: RoomRect,
    pub obstacles: Vec<GridPos>,
    pub now_tick: SimTick,
    pub paused: bool,
    pub worker: WorkerView,
    pub workers: Vec<WorkerView>,
    pub station: StationView,
    pub stations: Vec<StationView>,
    pub storage_slots: Vec<StorageSlotView>,
    pub samples: Vec<SampleView>,
    pub reagent: Option<ReagentLedgerView>,
    pub tasks: Vec<TaskRecord>,
    pub task_blocks: Vec<TaskBlockInfo>,
    pub wait_queue: Vec<WaitRequest>,
    pub reservations: Vec<StationReservation>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
}
