use crate::ids::{ReagentId, SkillMask, WorkerId};
use crate::job::{Job, JobDriver, PawnPather};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    pub pather: PawnPather,
    pub cur_job: Option<Job>,
    pub cur_driver: Option<JobDriver>,
    #[serde(default)]
    pub carried_reagents: BTreeMap<ReagentId, u32>,
}

impl WorkerState {
    #[must_use]
    pub fn carried_reagent_amount(&self, reagent_id: ReagentId) -> u32 {
        self.carried_reagents.get(&reagent_id).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn total_carried_reagents(&self) -> u32 {
        self.carried_reagents.values().copied().sum()
    }
}
