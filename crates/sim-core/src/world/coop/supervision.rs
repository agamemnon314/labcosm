use super::{ActionBlock, ActionCheck, SimTick, WorkerId, World};
use crate::{ProcessId, ProcessStage};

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
    pub(in crate::world) fn check_supervisor(
        &self,
        id: ProcessId,
        worker: WorkerId,
        attention: u16,
    ) -> ActionCheck {
        let st = self
            .stations
            .iter()
            .find(|s| {
                s.autonomous_process
                    .as_ref()
                    .is_some_and(|p| p.id == id && p.stage == ProcessStage::Running)
            })
            .ok_or(ActionBlock::WrongProcess)?;
        let w = &self.workers[self.worker_idx(worker).ok_or(ActionBlock::UnknownWorker)?];
        if !w.is_available_for_work(self.now_tick()) {
            return Err(ActionBlock::WorkerUnavailable);
        }
        self.credential_gate(worker, st.id, crate::ActionPhase::Start)?;
        if !w.skills.satisfies(st.required_skills) {
            return Err(ActionBlock::MissingSkill);
        }
        let prior = self.supervisor(id);
        if attention == 0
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
        for w in &mut self.workers {
            w.release_supervision(id);
            if w.id == worker {
                w.supervise(id, attention);
            }
        }
    }
    pub(in crate::world) fn handoff_off_duty(&mut self, now: SimTick) {
        let handoffs: Vec<_> = self
            .workers
            .iter()
            .filter(|w| !w.supervising.is_empty() && !w.is_on_duty(now))
            .flat_map(|w| w.supervising.iter().copied())
            .collect();
        for (id, load) in handoffs {
            if let Some(w) = self
                .workers
                .iter()
                .filter(|w| self.check_supervisor(id, w.id, load).is_ok())
                .map(|w| w.id)
                .min()
            {
                self.assign_supervision(id, w, load);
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
                    || !self.stations.iter().any(|s| {
                        s.autonomous_process
                            .as_ref()
                            .is_some_and(|p| p.id == id && p.stage == ProcessStage::Running)
                    })
                {
                    return Err(format!("invalid supervision for {id}"));
                }
            }
        }
        Ok(())
    }
}
