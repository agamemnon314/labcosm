use super::{ActionBlock, ActionCheck, CommandOutcome, PhysicalAction, World};
use crate::{CoopGroupId, CourseDef, SkillMask, StationId, WorkerId};
impl World {
    fn course(&self, id: StationId) -> Result<CourseDef, ActionBlock> {
        self.equipment(id)
            .and_then(|c| c.course)
            .ok_or(ActionBlock::ModeUnavailable)
    }
    pub(super) fn check_train(
        &self,
        id: StationId,
        mentor: WorkerId,
        trainee: WorkerId,
    ) -> ActionCheck {
        let c = self.course(id)?;
        if c.mentor != mentor || mentor == trainee {
            return Err(ActionBlock::RoleMismatch);
        }
        self.check_pair(id, mentor, trainee, SkillMask::none(), c.ticks.get(), true)
    }
    pub(super) fn check_assess(
        &self,
        id: StationId,
        assessor: WorkerId,
        trainee: WorkerId,
        session: CoopGroupId,
    ) -> ActionCheck {
        let c = self.course(id)?;
        if c.assessor != assessor || assessor == trainee || assessor == c.mentor {
            return Err(ActionBlock::RoleMismatch);
        }
        let st = &self.stations[self.station_idx(id).ok_or(ActionBlock::UnknownStation)?];
        if !st.can_run() || self.reservations.is_reserved(id) {
            return Err(ActionBlock::StationBusy);
        }
        self.credential_gate(assessor, id, super::ActionPhase::Start)?;
        for w in [assessor, trainee] {
            if !st.has_interaction_spot(self.workers[self.available_operator(w)?].pos) {
                return Err(ActionBlock::WrongPosition);
            }
        }
        let w = self.worker_idx(trainee).ok_or(ActionBlock::UnknownWorker)?;
        if !self.workers[w].training.courses.iter().any(|r| {
            r.session == session && r.station == id && r.mentor == c.mentor && r.assessed.is_none()
        }) {
            return Err(ActionBlock::InstitutionalCredential);
        }
        Ok(())
    }
    pub(super) fn apply_course(&mut self, action: PhysicalAction) -> Option<CommandOutcome> {
        match action {
            PhysicalAction::Train {
                station_id,
                mentor,
                trainee,
            } => {
                let c = self.course(station_id).ok()?;
                let out = self.start_joint(station_id, mentor, trainee, c.ticks.get());
                self.coop_sessions.last_mut()?.trainee = Some(trainee);
                Some(out)
            }
            PhysicalAction::Assess {
                station_id,
                assessor,
                trainee,
                session,
            } => {
                let c = self.course(station_id).ok()?;
                let now = self.now_tick();
                let i = self.worker_idx(trainee)?;
                let profile = &mut self.workers[i].training;
                profile.issue_after_assessment(session, assessor, now, c)?;
                Some(CommandOutcome::EquipmentUpdated { station_id })
            }
            _ => None,
        }
    }
}
