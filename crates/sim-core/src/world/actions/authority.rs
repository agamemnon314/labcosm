use super::{ActionBlock, ActionCheck, ActionPhase, World};
use crate::{ProcessId, StationId, WorkerId};
impl World {
    /// Static and credential preconditions for a prospective operator, independent
    /// of occupancy. Does not imply admission or reserve the station.
    pub fn qualified_operator(
        &self,
        worker: WorkerId,
        station: StationId,
        start: crate::SimTick,
        last: crate::SimTick,
    ) -> bool {
        let Some(p) = self.worker_idx(worker) else {
            return false;
        };
        let Some(i) = self.station_idx(station) else {
            return false;
        };
        (!self.institution.enforce_skills
            || self.workers[p]
                .skills
                .satisfies(self.stations[i].required_skills))
            && start <= last
            && self
                .credential_at(worker, station, ActionPhase::Start, start)
                .is_ok()
            && self
                .credential_at(worker, station, ActionPhase::Ongoing, last)
                .is_ok()
    }

    pub fn diagnose_action(&self, action: super::PhysicalAction) -> super::ActionDiagnostic {
        super::ActionDiagnostic {
            action,
            phase: ActionPhase::Start,
            refusal: self.check_action(&action).err(),
        }
    }
    pub(super) fn record_start_authority(&mut self, action: super::PhysicalAction) {
        use super::{PhysicalAction, PhysicalEventKind};
        if let PhysicalAction::StartRun {
            station_id,
            process_id,
            operator,
            remote,
        } = action
            && self.equipment(station_id).is_some_and(|c| {
                c.named_start
                    || c.operation.is_some()
                    || c.credential.is_some()
                    || c.remote_console.is_some()
            })
        {
            self.physical_events.push(
                self.now_tick(),
                PhysicalEventKind::StartAuthorized {
                    station: station_id,
                    process: process_id,
                    operator,
                    remote,
                },
            );
        }
    }
    pub(super) fn legacy_start_allowed(&self, station: StationId) -> ActionCheck {
        let caps = self.equipment(station).ok_or(ActionBlock::UnknownStation)?;
        if self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?]
        .required_skills
            != crate::SkillMask::NONE
            || !caps.legacy_device_commands
            || caps.supervision.is_some()
            || caps.joint_witness
            || caps.named_start
            || caps.operation.is_some()
            || caps.credential.is_some()
            || caps.remote_console.is_some()
        {
            return Err(ActionBlock::InstitutionalCredential);
        }
        Ok(())
    }
    pub(super) fn check_named_start(
        &self,
        station: StationId,
        id: ProcessId,
        operator: WorkerId,
        remote: bool,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        let w = &self.workers[self.available_operator(operator)?];
        if remote {
            let grant = st.equipment.remote_credential.or(st.equipment.credential);
            if st.equipment.remote_console != Some(w.pos)
                || (self.institution.enforce_credentials
                    && !grant.is_some_and(|rule| w.training.permits(rule, self.now_tick())))
            {
                return Err(ActionBlock::InstitutionalCredential);
            }
        } else if !st.has_interaction_spot(w.pos) {
            return Err(ActionBlock::WrongPosition);
        }
        self.credential_gate(operator, station, ActionPhase::Start)?;
        if self.institution.enforce_skills && !w.skills.satisfies(st.required_skills) {
            return Err(ActionBlock::MissingSkill);
        }
        if w.available_attention_permille() < 1000 {
            return Err(ActionBlock::AttentionExceeded);
        }
        if st.active_batch.is_some() {
            self.check_batch_process(station, id)
        } else {
            self.check_process_start(station, id)
        }
    }
}

impl World {
    /// Read-only reasons at a regulated station. A commit row is a forecast using the present facts.
    pub(in crate::world) fn station_refusals(
        &self,
        st: &crate::StationState,
    ) -> Vec<(crate::WorkerId, ActionPhase, super::ActionBlock)> {
        let caps = st.equipment;
        if caps.operation.is_none()
            && !caps.named_start
            && caps.remote_console.is_none()
            && caps.service.is_none()
        {
            return Vec::new();
        }
        let loaded = st
            .autonomous_process
            .as_ref()
            .filter(|p| p.stage == crate::ProcessStage::Loaded)
            .map(|p| p.id)
            .or_else(|| {
                st.active_batch
                    .as_ref()
                    .filter(|b| b.awaiting_start)
                    .map(|b| b.id)
            });
        let mut out = Vec::new();
        for (i, w) in self.workers.iter().enumerate() {
            let job = w
                .cur_job
                .as_ref()
                .filter(|j| j.target_station == Some(st.id));
            if let Some(job) = job {
                if self
                    .cooperative_sessions()
                    .iter()
                    .any(|s| s.trainee == Some(w.id) && s.station == Some(st.id))
                {
                    continue;
                }
                if let Err(reason) = self.credential_gate(w.id, st.id, ActionPhase::Ongoing) {
                    out.push((w.id, ActionPhase::Ongoing, reason));
                    continue;
                }
                if let Some(mode) = job.equipment_mode
                    && (job.kind.is_setup()
                        || job.kind.is_batch_load()
                        || w.cur_driver.as_ref().is_some_and(|d| {
                            d.toils.iter().any(|t| {
                                matches!(t.action, crate::ToilAction::LoadSampleAndStart { .. })
                            })
                        }))
                    && let Err(reason) = self.check_station_action(
                        Some(i),
                        st.id,
                        mode.role,
                        mode.family_id,
                        ActionPhase::Commit,
                    )
                {
                    out.push((w.id, ActionPhase::Commit, reason));
                }
            } else if st.has_interaction_spot(w.pos) || caps.remote_console == Some(w.pos) {
                let check = if let Some(pid) = loaded {
                    self.check_named_start(st.id, pid, w.id, !st.has_interaction_spot(w.pos))
                } else if st.service_state.fault {
                    self.check_maintenance(st.id, w.id, st.service_state.generation)
                } else {
                    continue;
                };
                if let Err(reason) = check {
                    out.push((w.id, ActionPhase::Start, reason));
                }
            }
        }
        out
    }
}
