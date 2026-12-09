mod process;
mod service;
pub use process::{
    CompletionDisposition, EquipmentModeSpec, ProcessRun, ProcessStage, StartTrigger,
};
pub use service::ServiceState;

use crate::catalog::{EquipmentArchetype, FootprintSize, expand_footprint_cells};
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::scenario::GridPos;
pub mod batch;
use crate::time::SimTick;
pub use batch::{ActiveBatchRun, BatchProcessRun, MachineState, StationBatchSpec};
use serde::{Deserialize, Serialize};

/// Authoritative ownership record pairing a worker and job occupying a station.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationOccupancy {
    pub worker_id: WorkerId,
    pub job_id: JobId,
}

/// Compatibility projection for workflow clients (`Building_WorkTableAutonomous`).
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
    #[serde(default)]
    pub holding_end_gate: bool,
}

/// Authoritative runtime state for one station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    pub id: StationId,
    pub name: String,
    #[serde(default, skip_serializing_if = "EquipmentArchetype::is_default")]
    pub archetype: EquipmentArchetype,
    pub footprint_pos: GridPos,
    #[serde(default, skip_serializing_if = "FootprintSize::is_default")]
    pub footprint_size: FootprintSize,
    pub interaction_pos: GridPos,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_interaction_pos: Vec<GridPos>,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    #[serde(default)]
    pub batch_spec: StationBatchSpec,
    pub physical_mode: Option<EquipmentModeSpec>,
    pub equipment: crate::EquipmentCapabilities,
    pub supply_interrupted: bool,
    #[serde(default, skip_serializing_if = "ServiceState::is_default")]
    pub service_state: ServiceState,
    #[serde(default)]
    pub reserve_left: u16,
    #[serde(
        default = "crate::ids::SkillMask::none",
        skip_serializing_if = "crate::ids::SkillMask::is_none"
    )]
    pub required_skills: crate::ids::SkillMask,
    pub autonomous_process: Option<ProcessRun>,
    #[serde(default)]
    pub active_batch: Option<ActiveBatchRun>,
    #[serde(default)]
    pub machine_state: MachineState,
}

impl StationState {
    pub fn output_capacity(&self) -> usize {
        self.equipment
            .output_capacity
            .unwrap_or(self.batch_spec.capacity_units.max(1)) as usize
    }
    #[must_use]
    pub fn can_run(&self) -> bool {
        !self.service_state.fault
            && self.service_state.job.is_none()
            && (!self.supply_interrupted
                || self.equipment.supply_loss == crate::SupplyLossPolicy::Continue)
    }
    pub fn footprint_cells(&self) -> impl Iterator<Item = GridPos> {
        expand_footprint_cells(self.footprint_pos, self.footprint_size)
    }

    #[must_use]
    pub fn contains_footprint_cell(&self, pos: GridPos) -> bool {
        self.footprint_cells().any(|c| c == pos)
    }

    #[must_use]
    pub fn all_interaction_spots(&self) -> Vec<GridPos> {
        let mut spots = Vec::with_capacity(1 + self.extra_interaction_pos.len());
        spots.push(self.interaction_pos);
        spots.extend_from_slice(&self.extra_interaction_pos);
        spots
    }

    #[must_use]
    pub fn interaction_spot_for_slot(&self, slot_idx: usize) -> GridPos {
        if slot_idx == 0 {
            self.interaction_pos
        } else {
            self.extra_interaction_pos
                .get(slot_idx - 1)
                .copied()
                .unwrap_or(self.interaction_pos)
        }
    }

    #[must_use]
    pub fn has_interaction_spot(&self, pos: GridPos) -> bool {
        pos == self.interaction_pos || self.extra_interaction_pos.contains(&pos)
    }
}
