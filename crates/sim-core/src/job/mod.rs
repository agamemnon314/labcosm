pub(crate) mod compiler;
pub mod driver;
pub mod lease;
pub(crate) mod mind;
pub mod pather;
pub mod policy;
pub mod toil;

pub use driver::JobDriver;
pub use lease::JobLease;
pub use mind::{PREEMPT_HYSTERESIS, UNLOAD_ATTENTION_PERMILLE, UNLOAD_UTILITY};
pub use pather::PawnPather;
pub(crate) use policy::CandidatePolicyMeta;
pub use policy::DispatchPolicy;
pub use toil::{
    TOIL_AUTONOMOUS_SETUP, TOIL_BATCH_RUN, TOIL_CONSUME_REAGENT, TOIL_GOTO_HOME_SLOT,
    TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE, TOIL_LOAD_SAMPLE,
    TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE, TOIL_PLACE_SAMPLE,
    TOIL_RETURN_REAGENT, TOIL_STAGE_SAMPLE, TOIL_UNBOUND_WORK, TOIL_UNLOAD_SAMPLE, Toil,
    ToilAction, ToilCompleteMode,
};

use crate::ids::{JobId, SampleId, StationId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Closed set of concrete job behaviors dispatched exclusively in `world::jobs` (`R2`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Handling,
    ChamberTransfer,
    ManualCheck,
    UnboundWork,
    AutonomousSetup,
    SampleLoad,
    BatchSetupLoad,
    SampleUnloadReturn,
    SafeReturn,
}

impl JobKind {
    pub(crate) const fn is_unload_return(self) -> bool {
        matches!(self, Self::SampleUnloadReturn)
    }
    pub(crate) const fn practices_check(self) -> bool {
        matches!(self, Self::ManualCheck)
    }
    pub(crate) const fn is_setup(self) -> bool {
        matches!(self, Self::AutonomousSetup)
    }
    pub(crate) const fn can_return_samples(self) -> bool {
        matches!(
            self,
            Self::SafeReturn | Self::Handling | Self::SampleUnloadReturn
        )
    }
    pub(crate) const fn is_batch_load(self) -> bool {
        matches!(self, Self::BatchSetupLoad)
    }
    pub(crate) const fn is_physical_action(self) -> bool {
        matches!(self, Self::Handling | Self::ChamberTransfer)
    }
    pub(crate) const fn requires_mode(self) -> bool {
        matches!(
            self,
            Self::SampleLoad | Self::AutonomousSetup | Self::BatchSetupLoad
        )
    }

    #[must_use]
    pub const fn requires_station_reservation(self, carrying_sample: bool) -> bool {
        match self {
            Self::SafeReturn | Self::UnboundWork | Self::Handling => false,
            Self::ChamberTransfer => true,
            Self::SampleUnloadReturn => !carrying_sample,
            Self::ManualCheck | Self::AutonomousSetup | Self::SampleLoad | Self::BatchSetupLoad => {
                true
            }
        }
    }

    #[must_use]
    pub const fn completes_task_on_job_end(self) -> bool {
        matches!(
            self,
            Self::ManualCheck | Self::UnboundWork | Self::SampleUnloadReturn
        )
    }

    #[must_use]
    pub const fn is_safe_return(self) -> bool {
        matches!(self, Self::SafeReturn)
    }

    #[must_use]
    pub const fn supports_preempt_resume(self) -> bool {
        matches!(self, Self::ManualCheck | Self::UnboundWork)
    }
}

/// Completion / termination reason (mirrors `Verse.AI.JobCondition`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobCondition {
    Succeeded,
    Incompletable,
    ErroredPather,
    InterruptForced,
    Preempted,
}

/// Physical consequences fixed when the execution is admitted.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishEffect {
    pub products: crate::material::DeclaredYield,
    pub room: Option<crate::RoomId>,
    pub cycle: Option<(crate::FacilityRole, Option<crate::FamilyId>)>,
}
impl FinishEffect {
    pub fn is_empty(&self) -> bool {
        self.products.is_empty() && self.room.is_none() && self.cycle.is_none()
    }
}
/// Concrete work instance assigned to a worker (mirrors `Verse.AI.Job`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bench: Option<crate::BenchExecution>,
    #[serde(default, skip_serializing_if = "crate::job::FinishEffect::is_empty")]
    pub finish: FinishEffect,
    pub id: JobId,
    pub kind: JobKind,
    pub target_station: Option<StationId>,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
    pub start_tick: SimTick,
    #[serde(default)]
    pub lease: JobLease,
    pub environment_impact: crate::EnvironmentImpact,
    pub equipment_mode: Option<crate::EquipmentModeSpec>,
}

impl Job {
    #[must_use]
    pub fn primary_sample(&self) -> Option<SampleId> {
        self.lease.samples.first().copied()
    }
}
