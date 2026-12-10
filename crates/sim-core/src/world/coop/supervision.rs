use super::{ActionBlock, ActionCheck, SimTick, WorkerId, World};
use crate::ProcessId;

impl World {
    #[must_use]
    pub fn supervisor(&self, id: ProcessId) -> Option<(WorkerId, u16)> {
        self.workers.iter().find_map(|w| {
            w.supervising
                .iter()
                .find(|(pid, _)| *pid == id)
                .map(|(_, a)| (w.id, *a))
        })
    }
    pub(in crate::world) fn monitoring_admits(&self, i: usize) -> bool {
        let st = &self.stations[i];
        let Some(minimum) = st.equipment.supervision else {
            return true;
        };
        st.running_id().is_none_or(|id| {
            self.supervisor(id).is_some_and(|(w, a)| {
                a >= minimum.get()
                    && self
                        .worker_idx(w)
                        .is_some_and(|k| self.workers[k].is_on_duty(self.now_tick()))
                    && self
                        .credential_gate(w, st.id, crate::ActionPhase::Ongoing)
                        .is_ok()
            })
        })
    }
    pub(in crate::world) fn check_supervisor(
        &self,
        id: ProcessId,
        worker: WorkerId,
        attention: u16,
    ) -> ActionCheck {
        let st = self
            .stations
            .iter()
            .find(|s| s.running_id() == Some(id))
            .ok_or(ActionBlock::WrongProcess)?;
        let w = &self.workers[self.worker_idx(worker).ok_or(ActionBlock::UnknownWorker)?];
        let now = self.now_tick();
        if w.pather.moving && (self.in_airlock(w.pos) || w.gown_transition.is_some()) {
            return Err(ActionBlock::InAirlockPassage);
        }
        if !w.is_on_duty(now) {
            return Err(ActionBlock::OffShiftPolicy);
        }
        if w.recovering_fatigue {
            return Err(ActionBlock::FatigueRestPolicy);
        }
        if w.cur_job.is_none() && w.pather.moving {
            return Err(ActionBlock::WorkerUnavailable);
        }
        self.credential_gate(worker, st.id, crate::ActionPhase::Start)?;
        if self.institution.enforce_skills && !w.skills.satisfies(st.required_skills) {
            return Err(ActionBlock::MissingSkill);
        }
        let prior = self.supervisor(id);
        if st
            .equipment
            .supervision
            .is_some_and(|n| attention < n.get())
            || attention == 0
            || prior.is_some_and(|(_, a)| a != attention)
            || w.available_attention_permille() < attention
                && prior.is_none_or(|(wid, _)| wid != worker)
        {
            return Err(ActionBlock::AttentionExceeded);
        }
        Ok(())
    }
    pub(in crate::world) fn assign_supervision(
        &mut self,
        id: ProcessId,
        worker: WorkerId,
        attention: u16,
    ) {
        let previous = self.supervisor(id).map(|(w, _)| w);
        if previous != Some(worker) {
            self.physical_events.push(
                self.now_tick(),
                crate::PhysicalEventKind::SupervisionChanged {
                    process: id,
                    previous,
                    current: Some(worker),
                    attention_permille: attention,
                },
            );
        }
        for w in &mut self.workers {
            w.release_supervision(id);
            if w.id == worker {
                w.supervise(id, attention);
            }
        }
    }
    pub(in crate::world) fn handoff_off_duty(&mut self, now: SimTick) {
        let mut handoffs = Vec::new();
        for operator in &self.workers {
            for &(id, load) in &operator.supervising {
                let Some(st) = self.stations.iter().find(|s| s.running_id() == Some(id)) else {
                    continue;
                };
                let expired = self
                    .credential_gate(operator.id, st.id, crate::ActionPhase::Ongoing)
                    .is_err();
                if expired || !operator.is_on_duty(now) {
                    handoffs.push((id, load, operator.id, st.id, expired));
                }
            }
        }
        for (id, load, old, station, expired) in handoffs {
            if expired {
                self.physical_events.push(
                    now,
                    crate::PhysicalEventKind::AuthorizationExpired {
                        worker: old,
                        station,
                    },
                );
            }
            if let Some(w) = self
                .workers
                .iter()
                .filter(|w| self.check_supervisor(id, w.id, load).is_ok())
                .map(|w| w.id)
                .min()
            {
                self.assign_supervision(id, w, load);
            } else if expired
                || self.stations[self.station_idx(station).expect("supervised station")]
                    .equipment
                    .supervision
                    .is_some()
            {
                let wi = self.worker_idx(old).expect("supervisor");
                self.workers[wi].release_supervision(id);
                self.physical_events.push(
                    now,
                    crate::PhysicalEventKind::SupervisionChanged {
                        process: id,
                        previous: Some(old),
                        current: None,
                        attention_permille: load,
                    },
                );
            }
        }
    }
    pub(super) fn validate_supervision(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for w in &self.workers {
            for &(id, load) in &w.supervising {
                if load == 0
                    || load > 1000
                    || !seen.insert(id)
                    || !self.stations.iter().any(|s| s.running_id() == Some(id))
                {
                    return Err(format!("invalid supervision for {id}"));
                }
            }
        }
        Ok(())
    }
}
