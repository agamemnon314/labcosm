use crate::ids::{ReagentId, SkillMask, TaskId, WorkerId};
use crate::job::{Job, JobDriver, PawnPather};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_tray_capacity() -> u32 {
    1
}

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    #[serde(default)]
    pub supervising: Vec<(TaskId, u16)>,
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

    #[must_use]
    pub fn supervision_attention_permille(&self) -> u16 {
        self.supervising
            .iter()
            .fold(0u16, |acc, (_, permille)| acc.saturating_add(*permille))
    }

    #[must_use]
    pub fn active_attention_permille(&self) -> u16 {
        let job_att = self
            .cur_job
            .as_ref()
            .map_or(0, |job| job.lease.attention_permille);
        self.supervision_attention_permille()
            .saturating_add(job_att)
    }

    #[must_use]
    pub fn available_attention_permille(&self) -> u16 {
        1000u16.saturating_sub(self.active_attention_permille())
    }

    pub fn release_supervision(&mut self, task_id: TaskId) {
        self.supervising.retain(|(tid, _)| *tid != task_id);
    }
}
