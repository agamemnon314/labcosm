use super::{ActionBlock, ActionCheck, ActionPhase, World};
use crate::{CredentialPolicy, JobCondition, SimTick, StationId, TrainingProfile, WorkerId};
impl World {
    #[must_use]
    pub fn training(&self, id: WorkerId) -> Option<(&TrainingProfile, u64)> {
        let w = &self.workers[self.worker_idx(id)?];
        Some((&w.training, w.load_experience_ticks))
    }
    pub(in crate::world) fn credential_gate(
        &self,
        worker: WorkerId,
        station: StationId,
        phase: ActionPhase,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        let Some(rule) = st.equipment.credential else {
            return Ok(());
        };
        if rule.policy == CredentialPolicy::StartOnly && phase != ActionPhase::Start {
            return Ok(());
        }
        let w = &self.workers[self.worker_idx(worker).ok_or(ActionBlock::UnknownWorker)?];
        if !w.training.permits(rule, self.now_tick()) {
            return Err(ActionBlock::InstitutionalCredential);
        }
        Ok(())
    }
    pub(in crate::world) fn stop_expired_authorization(&mut self, w: usize, now: SimTick) -> bool {
        let operator = &self.workers[w];
        let Some(job) = &operator.cur_job else {
            return false;
        };
        let Some(station) = job.lease.station else {
            return false;
        };
        if self.coop_sessions.iter().any(|s| {
            s.trainee == Some(operator.id)
                && s.station == Some(station)
                && s.members
                    .iter()
                    .any(|m| m.job == job.id && m.worker == operator.id)
        }) {
            return false;
        }
        if self
            .credential_gate(operator.id, station, ActionPhase::Ongoing)
            .is_ok()
        {
            return false;
        }
        let worker = operator.id;
        let id = job.id;
        let task = job.task_id;
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::AuthorizationExpired { worker, station },
        );
        if self.finish_direct_group(w, JobCondition::InterruptForced, now) {
            return true;
        }
        if let Some(task) = task
            && let Some(t) = self.tasks.index_of(task)
        {
            if self.interrupt_unlicensed_unload(w, t, task) {
                return true;
            }
            if self.worker_active_coop_task(w).is_some() {
                self.cancel_task(task);
            } else {
                self.cancel_in_progress_job(t, w, worker, task, id, now);
            }
        } else {
            self.cleanup_current_job(w, JobCondition::InterruptForced, now);
        }
        true
    }
}
