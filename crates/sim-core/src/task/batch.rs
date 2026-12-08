use super::{AtomicTaskSpec, FacilityRole, TaskBlockReason};
use crate::ids::{FamilyId, JobId, SampleId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

fn default_capacity_units() -> u32 {
    1
}

/// When finished items in a serial batch unlock downstream stages (`Potts & Kovalyov`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvailabilityMode {
    #[default]
    ItemAvailability,
    BatchAvailability,
}

/// Machine batching regime configured on a [`crate::StationState`] (`S11.2+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum BatchProcessMode {
    #[default]
    Single,
    ParallelBatch,
    SerialBatch {
        #[serde(default)]
        availability: AvailabilityMode,
    },
}

/// Declarative batch capacity, campaign setup cost, and CIP lifecycle spec on a station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationBatchSpec {
    #[serde(default)]
    pub mode: BatchProcessMode,
    #[serde(default = "default_capacity_units")]
    pub capacity_units: u32,
    #[serde(default)]
    pub max_cycles_before_cip: u32,
    #[serde(default)]
    pub family_setup_ticks: u64,
}

impl Default for StationBatchSpec {
    fn default() -> Self {
        Self {
            mode: BatchProcessMode::Single,
            capacity_units: 1,
            max_cycles_before_cip: 0,
            family_setup_ticks: 0,
        }
    }
}

/// Sequence-dependent station cleanliness & configured family state (`R2` single writer: `task/batch.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MachineState {
    #[default]
    CleanReady,
    Configured {
        family_id: FamilyId,
        cycles_used: u32,
        #[serde(default)]
        max_cycles: u32,
    },
    DirtyNeedsCip {
        last_family: FamilyId,
        cycles_used: u32,
    },
}

/// One member task inside an active [`ActiveBatchRun`] on a station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchMemberRun {
    pub task_id: TaskId,
    pub units: u32,
    pub sample_id: Option<SampleId>,
    pub total_auto_ticks: u64,
    pub ticks_remaining: u64,
    #[serde(default)]
    pub released: bool,
    #[serde(default)]
    pub holding_end_gate: bool,
}

/// Active `p-batch` or `s-batch` execution run on a station (`S11.2+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBatchRun {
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
    pub members: Vec<BatchMemberRun>,
}

/// Single authoritative writer for `StationState.machine_state` and batch compatibility rules (`R2`).
pub(crate) struct BatchController;

impl BatchController {
    pub(crate) fn check_machine_compatibility(
        station_id: StationId,
        machine_state: &MachineState,
        role: FacilityRole,
        family_id: Option<FamilyId>,
    ) -> Result<(), TaskBlockReason> {
        if matches!(
            role,
            FacilityRole::CleanInPlace | FacilityRole::RoomSanitize
        ) {
            return Ok(());
        }
        match machine_state {
            MachineState::CleanReady => Ok(()),
            MachineState::DirtyNeedsCip { last_family, .. } => {
                Err(TaskBlockReason::MachineNeedsCip {
                    station_id,
                    last_family: *last_family,
                })
            }
            MachineState::Configured {
                family_id: cur_family,
                cycles_used,
                max_cycles,
            } => {
                if *max_cycles > 0 && *cycles_used >= *max_cycles {
                    return Err(TaskBlockReason::MachineNeedsCip {
                        station_id,
                        last_family: *cur_family,
                    });
                }
                if let Some(req_family) = family_id
                    && *cur_family != req_family
                {
                    return Err(TaskBlockReason::MachineNeedsChangeover {
                        station_id,
                        current_family: *cur_family,
                        required_family: req_family,
                    });
                }
                Ok(())
            }
        }
    }

    #[must_use]
    pub(crate) fn effective_setup_work_ticks(
        batch_spec: &StationBatchSpec,
        machine_state: &MachineState,
        spec: &AtomicTaskSpec,
    ) -> u64 {
        if matches!(
            spec.facility.role,
            FacilityRole::CleanInPlace | FacilityRole::RoomSanitize
        ) || batch_spec.family_setup_ticks == 0
        {
            return spec.time.work_ticks;
        }
        let needs_family_setup = match (spec.facility.family_id, machine_state) {
            (Some(_), MachineState::CleanReady) => true,
            (Some(req_fam), MachineState::Configured { family_id, .. }) => *family_id != req_fam,
            _ => false,
        };
        if needs_family_setup {
            spec.time
                .work_ticks
                .saturating_add(batch_spec.family_setup_ticks)
        } else {
            spec.time.work_ticks
        }
    }

    #[must_use]
    pub(crate) fn remaining_cycles_before_cip(
        batch_spec: &StationBatchSpec,
        machine_state: &MachineState,
    ) -> Option<u32> {
        let cap = batch_spec.max_cycles_before_cip;
        if cap == 0 {
            return None;
        }
        match machine_state {
            MachineState::CleanReady => Some(cap),
            MachineState::Configured { cycles_used, .. } => Some(cap.saturating_sub(*cycles_used)),
            MachineState::DirtyNeedsCip { .. } => Some(0),
        }
    }

    pub(crate) fn record_cycles_completed(
        max_cycles_before_cip: u32,
        machine_state: &mut MachineState,
        family_id: Option<FamilyId>,
        cycles_delta: u32,
    ) {
        let active_family = match (&*machine_state, family_id) {
            (_, Some(f)) => Some(f),
            (MachineState::Configured { family_id: f, .. }, None) => Some(*f),
            (MachineState::DirtyNeedsCip { last_family, .. }, None) => Some(*last_family),
            (MachineState::CleanReady, None) => None,
        };
        let Some(fam) = active_family else {
            return;
        };
        let prev_cycles = match machine_state {
            MachineState::CleanReady => 0,
            MachineState::Configured { cycles_used, .. }
            | MachineState::DirtyNeedsCip { cycles_used, .. } => *cycles_used,
        };
        let next_cycles = prev_cycles.saturating_add(cycles_delta);
        if max_cycles_before_cip > 0 && next_cycles >= max_cycles_before_cip {
            *machine_state = MachineState::DirtyNeedsCip {
                last_family: fam,
                cycles_used: next_cycles,
            };
        } else {
            *machine_state = MachineState::Configured {
                family_id: fam,
                cycles_used: next_cycles,
                max_cycles: max_cycles_before_cip,
            };
        }
    }

    pub(crate) fn complete_cip(machine_state: &mut MachineState) {
        *machine_state = MachineState::CleanReady;
    }
}
