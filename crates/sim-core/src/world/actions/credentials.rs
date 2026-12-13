use super::{ActionBlock, ActionCheck, ActionPhase, World};
use crate::{CredentialPolicy, SimTick, StationId, TrainingProfile, WorkerId};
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
        self.credential_at(worker, station, phase, self.now_tick())
    }
    pub(super) fn credential_at(
        &self,
        worker: WorkerId,
        station: StationId,
        phase: ActionPhase,
        tick: SimTick,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        if !self.institution.enforce_credentials {
            return Ok(());
        }
        let Some(rule) = st.equipment.credential else {
            return Ok(());
        };
        if rule.policy == CredentialPolicy::StartOnly && phase != ActionPhase::Start {
            return Ok(());
        }
        let w = &self.workers[self.worker_idx(worker).ok_or(ActionBlock::UnknownWorker)?];
        if !w.training.permits(rule, tick) {
            return Err(ActionBlock::InstitutionalCredential);
        }
        Ok(())
    }
    pub(in crate::world) fn detect_expired_authorization(
        &mut self,
        w: usize,
        now: SimTick,
    ) -> Option<crate::JobId> {
        let operator = &self.workers[w];
        let job = operator.cur_job.as_ref()?;
        let station = job.lease.station?;
        if self.coop_sessions.iter().any(|s| {
            s.trainee == Some(operator.id)
                && s.station == Some(station)
                && s.members
                    .iter()
                    .any(|m| m.job == job.id && m.worker == operator.id)
        }) {
            return None;
        }
        if self
            .credential_gate(operator.id, station, ActionPhase::Ongoing)
            .is_ok()
        {
            return None;
        }
        let worker = operator.id;
        let id = job.id;
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::AuthorizationExpired { worker, station },
        );
        Some(id)
    }
}
