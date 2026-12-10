use super::{ActionBlock, ActionCheck, ActionPhase, World};
use crate::station::batch::BatchController;
use crate::{FacilityRole, FamilyId, StationId};

impl World {
    pub(in crate::world) fn check_station_action(
        &self,
        worker: Option<usize>,
        station: StationId,
        role: FacilityRole,
        family: Option<FamilyId>,
        phase: ActionPhase,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        if !st.can_run() {
            return Err(ActionBlock::MachineUnavailable);
        }
        if st.active_batch.is_some() {
            return Err(ActionBlock::ActiveBatch);
        }
        if let Some(w) = worker {
            let operator = &self.workers[w];
            if self.institution.enforce_credentials {
                self.credential_gate(operator.id, station, phase)?;
            }
            if phase == ActionPhase::Start && operator.available_attention_permille() < 1000 {
                return Err(ActionBlock::AttentionExceeded);
            }
            if self.institution.enforce_skills && !operator.skills.satisfies(st.required_skills) {
                return Err(ActionBlock::MissingSkill);
            }
        }
        BatchController::check_machine_compatibility(station, &st.machine_state, role, family)
            .map_err(|_| ActionBlock::MachineUnavailable)?;
        if self.institution.enforce_cleanliness
            && self.unclean_room(st.footprint_pos, role).is_some()
        {
            return Err(ActionBlock::RoomContaminated);
        }
        Ok(())
    }
}

use crate::material::Inventory;
use crate::{SimTick, ToilAction, WorkerId};
impl World {
    /// Layer 1 (Natural Physical Laws): worker exists, single-job exclusivity, attention,
    /// and non-interruptible airlock/gowning passage.
    pub(in crate::world) fn check_physical_operator(
        &self,
        id: WorkerId,
    ) -> Result<usize, ActionBlock> {
        let index = self.worker_idx(id).ok_or(ActionBlock::UnknownWorker)?;
        let worker = &self.workers[index];
        if worker.cur_job.is_some() {
            return Err(ActionBlock::WorkerBusy);
        }
        if worker.available_attention_permille() < 1000 {
            return Err(ActionBlock::AttentionExceeded);
        }
        if worker.pather.moving && (self.in_airlock(worker.pos) || worker.gown_transition.is_some())
        {
            return Err(ActionBlock::InAirlockPassage);
        }
        Ok(index)
    }

    /// Layer 3 (Management & Schedule Policy): explicit policy switches for direct actions.
    pub(in crate::world) fn check_schedule_policy_for_operator(&self, index: usize) -> ActionCheck {
        let worker = &self.workers[index];
        if self.schedule_policy.enforce_shift_on_physical_actions
            && !worker.is_on_duty(self.now_tick())
        {
            return Err(ActionBlock::OffShiftPolicy);
        }
        if self
            .schedule_policy
            .enforce_fatigue_rest_on_physical_actions
            && worker.recovering_fatigue
        {
            return Err(ActionBlock::FatigueRestPolicy);
        }
        Ok(())
    }

    pub(in crate::world) fn available_operator(&self, id: WorkerId) -> Result<usize, ActionBlock> {
        let index = self.check_physical_operator(id)?;
        self.check_schedule_policy_for_operator(index)?;
        Ok(index)
    }

    pub(in crate::world) fn tray_space(&self, i: usize) -> u32 {
        let w = &self.workers[i];
        w.tray_capacity
            .saturating_sub(Inventory::carried_samples_of(&self.samples, w.id).len() as u32)
    }

    pub(super) fn check_capacity(&self, index: usize) -> ActionCheck {
        if self.tray_space(index) == 0 {
            return Err(ActionBlock::TrayFull);
        }
        Ok(())
    }

    /// Exposure is settled at the interval boundary, before any instant toil can
    /// withdraw the next ingredient or commit a load. Recovery cannot re-enter here.
    pub(in crate::world) fn detect_invalid_installation(
        &self,
        w: usize,
        now: SimTick,
        paused: bool,
    ) -> Option<crate::JobId> {
        let worker = &self.workers[w];
        let (Some(job), Some(driver)) = (&worker.cur_job, &worker.cur_driver) else {
            return None;
        };
        let station = job.target_station?;
        let batch = job.kind.is_batch_load();
        let mode = job.equipment_mode?;
        let setup = job.kind.is_setup();
        if !setup
            && !batch
            && !driver.toils.iter().any(|t| {
                matches!(
                    t.action,
                    ToilAction::LoadSampleAndStart { .. } | ToilAction::StageSampleInStation { .. }
                )
            })
        {
            return None;
        }
        let compromised = self.institution.enforce_thermal_compromise
            && job.lease.samples.iter().any(|&id| {
                self.sample_idx(id)
                    .is_some_and(|i| self.samples[i].thermally_compromised)
            });
        let rate = if setup {
            1000
        } else {
            u64::from(worker.training.load_rate())
        };
        let at_commit = now > driver.toil_started_tick
            && !paused
            && driver.cur_toil().is_some_and(|t| {
                t.complete_mode == crate::ToilCompleteMode::Delay
                    && (batch || setup || matches!(t.action, ToilAction::LoadSampleAndStart { .. }))
            })
            && driver.ticks_left_this_toil.saturating_mul(1000)
                <= u64::from(driver.work_credit_permille) + rate;
        let charging = setup
            && driver
                .cur_toil()
                .is_some_and(|t| matches!(t.action, ToilAction::ConsumeReagent { .. }));
        let invalid_mode = (at_commit || charging)
            && self
                .check_station_action(
                    Some(w),
                    station,
                    mode.role,
                    mode.family_id,
                    ActionPhase::Commit,
                )
                .is_err();
        (compromised || invalid_mode).then_some(job.id)
    }
}
