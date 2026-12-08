pub mod driver;
pub mod pather;
pub mod toil;

pub use driver::JobDriver;
pub use pather::PawnPather;
pub use toil::{
    TOIL_AUTONOMOUS_SETUP, TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT,
    TOIL_GOTO_SAMPLE, TOIL_LOAD_SAMPLE, TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE,
    TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};

use crate::ids::{JobDefId, JobId, SampleId, StationId, TaskId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Canonical JobDef ID for S1–S5 manual station inspection.
pub const JOB_DEF_MANUAL_CHECK: &str = "ManualStationCheck";
/// Canonical JobDef ID for S6 worker startup phase before autonomous station run.
pub const JOB_DEF_AUTONOMOUS_SETUP: &str = "AutonomousSelfCheckSetup";
/// Canonical JobDef ID for S8–S10 haul reagent/sample + load into station.
pub const JOB_DEF_SAMPLE_LOAD: &str = "SampleHaulAndLoad";
/// Canonical JobDef ID for S8–S10 unload from station output and return sample to home rack.
pub const JOB_DEF_SAMPLE_UNLOAD_RETURN: &str = "SampleUnloadAndReturn";
/// Canonical JobDef ID for S8–S9 mandatory safe-return of carried sample/reagent upon cancellation.
pub const JOB_DEF_SAFE_RETURN: &str = "SafeReturnCarriedMaterials";

/// Completion / termination reason (mirrors `Verse.AI.JobCondition`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobCondition {
    Succeeded,
    Incompletable,
    ErroredPather,
    InterruptForced,
}

/// Concrete work instance assigned to a worker (mirrors `Verse.AI.Job`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub def_id: JobDefId,
    pub task_id: Option<TaskId>,
    pub target_station: StationId,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
    pub start_tick: SimTick,
    #[serde(default)]
    pub sample_id: Option<SampleId>,
    #[serde(default)]
    pub reagent_reserved: u32,
    #[serde(default)]
    pub reagent_cost: u32,
}
