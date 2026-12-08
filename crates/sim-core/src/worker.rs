use crate::ids::{SampleId, WorkerId};
use crate::job::{Job, JobDriver, PawnPather};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    pub pather: PawnPather,
    pub cur_job: Option<Job>,
    pub cur_driver: Option<JobDriver>,
    #[serde(default)]
    pub carried_sample: Option<SampleId>,
    #[serde(default)]
    pub carried_reagent: u32,
}
