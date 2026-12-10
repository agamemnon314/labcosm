use crate::ids::{JobId, ReagentId, SampleId, StationId, WorkerId};
use crate::job::JobCondition;

#[derive(Default)]
pub(in crate::world) struct PhysicalStepOutcome {
    pub state_freed: bool,
    pub started_rest: Vec<WorkerId>,
    pub moved_from_airlock: Vec<usize>,
    pub loaded_samples: Vec<SampleId>,
    pub consumed_reagents: Vec<(JobId, ReagentId, u32)>,
    pub unloads: Vec<(SampleId, StationId, WorkerId, JobId)>,
    pub placements: Vec<(SampleId, WorkerId, JobId)>,
    pub interrupted_jobs: Vec<(usize, JobId)>,
    pub finished_workers: Vec<(usize, JobCondition)>,
}
