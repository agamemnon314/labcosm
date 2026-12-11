use super::workflow::{BatchTaskBinding, ProcessTaskBinding};
use crate::catalog::{
    CleanroomGown, EquipmentArchetype, FootprintSize, WorkerRole, expand_footprint_cells,
};
use crate::ids::{
    FamilyId, JobId, ProcessId, ReagentId, SampleId, SkillMask, StationId, StorageSlotId, TaskId,
    WorkerId,
};
use crate::material::{MaterialClaim, ProtectionSource, SampleLocation};
use crate::scenario::GridPos;
use crate::station::batch::{BatchProcessMode, BatchProcessRun};
use crate::station::{EquipmentModeSpec, ProcessRun, ProcessStage, StationOccupancy};
use crate::task::{MachineState, StationBatchSpec};
use crate::time::SimTick;
use crate::worker::ShiftSchedule;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_tray_capacity() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

/// Read-only UI/headless projection of [`crate::World`] worker state (`view()` has zero side effects).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    #[serde(default, skip_serializing_if = "crate::TrainingProfile::is_default")]
    pub training: crate::TrainingProfile,
    pub id: WorkerId,
    pub name: String,
    #[serde(default, skip_serializing_if = "WorkerRole::is_default")]
    pub role: WorkerRole,
    pub pos: GridPos,
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    pub busy: bool,
    pub moving: bool,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub airlock_ticks_left: u16,
    pub cur_toil_kind: Option<String>,
    pub path_remaining: Vec<GridPos>,
    pub active_job_id: Option<JobId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<crate::HoldingForRecovery>,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_duration: u64,
    pub carried_sample: Option<SampleId>,
    #[serde(default)]
    pub carried_samples: Vec<SampleId>,
    #[serde(default)]
    pub active_attention_permille: u16,
    pub carried_reagent: u32,
    pub carried_reagents: BTreeMap<ReagentId, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub on_duty: bool,
    #[serde(default, skip_serializing_if = "CleanroomGown::is_default")]
    pub gown: CleanroomGown,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub gowning_ticks_left: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gown_transition: Option<crate::GownTransition>,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub fatigue_permille: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub recovering_fatigue: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_ergonomics: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_refusals: Vec<(WorkerId, crate::ActionPhase, crate::ActionBlock)>,
    #[serde(default, skip_serializing_if = "crate::ServiceState::is_default")]
    pub service: crate::ServiceState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::OperationDef>,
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
    #[serde(default)]
    pub machine_state: MachineState,
    #[serde(default)]
    pub active_batch: Option<ActiveBatchView>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub supply_interrupted: bool,
    pub occupied_by: Option<StationOccupancy>,
    pub autonomous: Option<AutonomousProcess>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<ProcessRunView>,
    pub output_sample: Option<SampleId>,
    #[serde(default)]
    pub output_samples: Vec<SampleId>,
    pub is_busy: bool,
}

impl StationView {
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
    pub fn has_interaction_spot(&self, pos: GridPos) -> bool {
        pos == self.interaction_pos || self.extra_interaction_pos.contains(&pos)
    }
}

/// Backward compatible order annotation derived only when building a view.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationReservationView {
    pub station_id: StationId,
    pub claimant: WorkerId,
    pub job_id: JobId,
    pub task_id: Option<TaskId>,
    pub reserved_tick: SimTick,
    #[serde(
        default = "crate::reservation::default_one_u8",
        skip_serializing_if = "crate::reservation::is_one_u8"
    )]
    pub max_claimants: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<(ProtectionSource, crate::StorageCondition)>,
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    pub location: SampleLocation,
    pub owner_task: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<MaterialClaim>,
    pub completed_stations: Vec<StationId>,
    #[serde(default, skip_serializing_if = "crate::ContainerKind::is_default")]
    pub container: crate::ContainerKind,
    #[serde(default, skip_serializing_if = "crate::StorageCondition::is_default")]
    pub storage_condition: crate::StorageCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ambient_exposure_ticks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_protection: Option<crate::StorageCondition>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub ambient_exposure_ticks: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub thermally_compromised: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRunView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<crate::ThermalCycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::OperationDef>,
    pub id: ProcessId,
    pub mode: EquipmentModeSpec,
    pub environment_impact: crate::EnvironmentImpact,
    pub stage: ProcessStage,
    pub task_ref: Option<TaskId>,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub task_start_tick: SimTick,
    pub auto_start_tick: SimTick,
    pub walk_ticks: u64,
    pub ticks_remaining: u64,
    pub sample_id: Option<SampleId>,
}

impl ProcessRunView {
    pub(in crate::world) fn from_physical(
        run: &ProcessRun,
        binding: Option<&ProcessTaskBinding>,
    ) -> Self {
        Self {
            thermal: run.thermal,
            operation: run.operation,
            id: run.id,
            mode: run.mode,
            environment_impact: run.environment_impact,
            stage: run.stage,
            task_ref: binding.map(|b| b.task_id),
            started_by: run.started_by,
            setup_job_id: run.setup_job_id,
            task_start_tick: binding.map_or(run.auto_start_tick, |b| b.task_start_tick),
            auto_start_tick: run.auto_start_tick,
            walk_ticks: run.walk_ticks,
            ticks_remaining: run.ticks_remaining,
            sample_id: run.sample_id,
        }
    }
}

/// Active autonomous process on a station (`S8` / `S10`).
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchMemberView {
    #[serde(default, rename = "task_id", skip_serializing_if = "Option::is_none")]
    pub task_ref: Option<TaskId>,
    pub units: u32,
    pub sample_id: Option<SampleId>,
    pub total_auto_ticks: u64,
    pub ticks_remaining: u64,
    #[serde(default)]
    pub released: bool,
    #[serde(default)]
    pub available_in_chamber: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBatchView {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_ordinals: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<crate::OperationDef>,
    pub id: ProcessId,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_start: bool,
    pub mode: BatchProcessMode,
    #[serde(default)]
    pub family_id: Option<FamilyId>,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub batch_start_tick: SimTick,
    pub auto_start_tick: SimTick,
    pub walk_ticks: u64,
    pub setup_ticks: u64,
    pub cur_member_idx: usize,
    pub ticks_remaining: u64,
    pub total_auto_ticks: u64,
    pub members: Vec<BatchMemberView>,
}

impl ActiveBatchView {
    pub(in crate::world) fn from_physical(
        run: &BatchProcessRun,
        binding: Option<&BatchTaskBinding>,
    ) -> Self {
        let members = run
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let ord = run.member_ordinal(i);
                let task_ref = binding.and_then(|b| b.members.get(&ord).map(|bm| bm.task_id));
                BatchMemberView {
                    task_ref,
                    units: m.units,
                    sample_id: m.sample_id,
                    total_auto_ticks: m.total_auto_ticks,
                    ticks_remaining: m.ticks_remaining,
                    released: m.released,
                    available_in_chamber: m.available_in_chamber,
                }
            })
            .collect();
        Self {
            member_ordinals: run.member_ordinals.clone(),
            operation: run.operation,
            id: run.id,
            awaiting_start: run.awaiting_start,
            mode: run.mode,
            family_id: run.family_id,
            started_by: run.started_by,
            setup_job_id: run.setup_job_id,
            batch_start_tick: run.batch_start_tick,
            auto_start_tick: run.auto_start_tick,
            walk_ticks: run.walk_ticks,
            setup_ticks: run.setup_ticks,
            cur_member_idx: run.cur_member_idx,
            ticks_remaining: run.ticks_remaining,
            total_auto_ticks: run.total_auto_ticks,
            members,
        }
    }

    #[must_use]
    pub fn member_ordinal(&self, index: usize) -> usize {
        self.member_ordinals.get(index).copied().unwrap_or(index)
    }
}
