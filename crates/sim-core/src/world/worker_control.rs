use super::{CommandOutcome, RejectReason, World};
use crate::{ActionBlock, GridPos, JobId, RoomZoneKind, WorkerId};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkerControl {
    Stop { job_id: JobId },
    RestDestination { destination: Option<GridPos> },
}
impl World {
    pub(super) fn control_worker(
        &mut self,
        id: WorkerId,
        request: WorkerControl,
    ) -> CommandOutcome {
        let Some(i) = self.worker_idx(id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: id },
            };
        };
        match request {
            WorkerControl::Stop { job_id } => {
                if self.workers[i].cur_job.as_ref().map(|j| j.id) != Some(job_id)
                    || self.group_for(i).is_some_and(|g| g.members[0].worker != id)
                {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::JobNotActive { job_id },
                    };
                }
                if self.workers[i]
                    .cur_job
                    .as_ref()
                    .is_some_and(|j| j.kind.is_safe_return())
                    || self.in_airlock(self.workers[i].pos)
                {
                    self.stop_requests.insert(id, job_id);
                    return CommandOutcome::StopAtSafePoint { job_id };
                }
                self.cancel_job(job_id)
            }
            WorkerControl::RestDestination { destination } => {
                if let Some(pos) = destination {
                    if !self
                        .environment
                        .room_at(pos)
                        .is_some_and(|r| r.kind == RoomZoneKind::OfficeRest)
                        || !self.can_reach(self.workers[i].pos, pos)
                    {
                        return CommandOutcome::Rejected {
                            reason: RejectReason::ActionBlocked {
                                reason: ActionBlock::Unreachable,
                            },
                        };
                    }
                    self.rest_destinations.insert(id, pos);
                } else {
                    self.rest_destinations.remove(&id);
                }
                CommandOutcome::RestDestinationSet { worker_id: id }
            }
        }
    }
    pub(super) fn finish_safe_stops(&mut self) {
        if self.stop_requests.is_empty() {
            return;
        }
        for (id, jid) in std::mem::take(&mut self.stop_requests) {
            if self
                .worker_idx(id)
                .and_then(|i| self.workers[i].cur_job.as_ref())
                .is_some_and(|j| j.id == jid)
            {
                self.control_worker(id, WorkerControl::Stop { job_id: jid });
            }
        }
    }
}
