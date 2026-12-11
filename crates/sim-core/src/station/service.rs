use super::StationState;
use crate::{JobId, ServiceDef};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceState {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spare_committed: bool,
    pub generation: u64,
    pub worked: u64,
    pub fault: bool,
    pub job: Option<JobId>,
}
impl ServiceState {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub(crate) fn worked_interval(&mut self, def: ServiceDef) -> bool {
        if self.fault {
            return false;
        }
        self.worked = self.worked.saturating_add(1);
        self.fault = self.worked >= def.max_intervals.get();
        if self.fault && self.spare_committed {
            self.spare_committed = false;
            self.generation = self.generation.saturating_add(1);
        }
        self.fault
    }
    pub(crate) fn inject_fault(&mut self, def: ServiceDef) -> bool {
        if self.fault || self.job.is_some() {
            return false;
        }
        self.worked = def.max_intervals.get();
        self.fault = true;
        true
    }
    pub(crate) fn commit_spare(&mut self) {
        self.spare_committed = true;
    }
    pub(crate) fn begin(&mut self, job: JobId) {
        self.job = Some(job)
    }
    pub(crate) fn finish(&mut self, job: JobId, success: bool) -> bool {
        if self.job != Some(job) {
            return false;
        }
        self.job = None;
        if success {
            self.spare_committed = false;
            self.fault = false;
            self.worked = 0;
            self.generation = self.generation.saturating_add(1)
        }
        success
    }
}
impl StationState {
    pub(crate) fn needs_service_check(&self) -> bool {
        self.equipment.service.is_some() && self.can_run() && self.running_id().is_some()
    }
}
