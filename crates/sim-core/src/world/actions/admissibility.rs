use super::{ActionBlock, ActionCheck, ActionPhase, World};
use crate::task::BatchController;
use crate::{FacilityRole, FamilyId, SkillMask, StationId, TaskBlockReason};

impl World {
    pub(in crate::world) fn check_facility_environment_gate(
        &self,
        station: StationId,
        role: FacilityRole,
        family: Option<FamilyId>,
    ) -> Result<(), TaskBlockReason> {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(TaskBlockReason::Unreachable)?];
        if !st.can_run() {
            return Err(TaskBlockReason::StationBusy {
                station_id: station,
            });
        }
        BatchController::check_machine_compatibility(station, &st.machine_state, role, family)?;
        self.check_room_cleanliness_gate(st.footprint_pos, role)
    }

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
            self.credential_gate(operator.id, station, phase)?;
            if phase == ActionPhase::Start && operator.available_attention_permille() < 1000 {
                return Err(ActionBlock::AttentionExceeded);
            }
            if !operator.skills.satisfies(st.required_skills) {
                return Err(ActionBlock::MissingSkill);
            }
        }
        self.check_facility_environment_gate(station, role, family)
            .map_err(|r| match r {
                TaskBlockReason::RoomCleanlinessTooLow { .. } => ActionBlock::RoomContaminated,
                _ => ActionBlock::MachineUnavailable,
            })
    }

    pub(in crate::world) fn check_personnel_gate(
        skills: SkillMask,
        available: u16,
        required: SkillMask,
        attention: u16,
    ) -> Result<(), TaskBlockReason> {
        if !skills.satisfies(required) {
            return Err(TaskBlockReason::NoQualifiedWorker {
                required_skills: required,
            });
        }
        if available < attention {
            return Err(TaskBlockReason::WorkerAttentionExceeded {
                required_permille: attention,
                available_permille: available,
            });
        }
        Ok(())
    }
}

use crate::material::Inventory;
use crate::{JobCondition, SimTick, ToilAction, WorkerId};
impl World {
    pub(in crate::world) fn available_operator(&self, id: WorkerId) -> Result<usize, ActionBlock> {
        let index = self.worker_idx(id).ok_or(ActionBlock::UnknownWorker)?;
        let worker = &self.workers[index];
        if worker.cur_job.is_some() {
            return Err(ActionBlock::WorkerBusy);
        }
        if worker.available_attention_permille() < 1000 {
            return Err(ActionBlock::AttentionExceeded);
        }
        self.check_worker_available_for_command(index, self.now_tick())
            .map_err(|_| ActionBlock::WorkerUnavailable)?;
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
    pub(in crate::world) fn stop_invalid_installation(&mut self, w: usize, now: SimTick) -> bool {
        let worker = &self.workers[w];
        let (Some(job), Some(driver)) = (&worker.cur_job, &worker.cur_driver) else {
            return false;
        };
        let Some(station) = job.target_station else {
            return false;
        };
        let batch = job.kind.is_batch_load();
        let Some(mode) = job.equipment_mode else {
            return false;
        };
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
            return false;
        }
        let compromised = job.lease.samples.iter().any(|&id| {
            self.sample_idx(id)
                .is_some_and(|i| self.samples[i].thermally_compromised)
        });
        let rate = if setup {
            1000
        } else {
            u64::from(worker.training.proficiency.rate_permille)
        };
        let at_commit = now > driver.toil_started_tick
            && !driver.holding_end_gate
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
        if !compromised && !invalid_mode {
            return false;
        }
        if let Some(task) = job.task_id
            && let Some(i) = self.tasks.index_of(task)
        {
            if self.worker_active_coop_task(w).is_some() {
                self.cancel_task(task);
            } else {
                let _ = self.cancel_in_progress_job(i, w, worker.id, task, job.id, now);
            }
        } else {
            self.cleanup_current_job(w, JobCondition::InterruptForced, now);
        }
        true
    }
}
