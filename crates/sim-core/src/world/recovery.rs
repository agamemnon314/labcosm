use super::{ActionBlock, ActionCheck, CommandOutcome, World};
use crate::{
    JobId, SampleId, SampleLocation, SimTick, StorageSlotId, ToilAction, ToilCompleteMode, WorkerId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldingForRecovery {
    pub worker: WorkerId,
    pub job: JobId,
    pub sample: SampleId,
    pub destination: StorageSlotId,
}

impl World {
    // A direct interruption retains the user's control of carried items. When
    // their return is blocked, keep a real transfer job that can be redirected.
    pub(super) fn hold_blocked_direct_return(&mut self, w: usize) {
        let worker_id = self.workers[w].id;
        if self.workers[w].cur_job.is_some() || self.workers[w].pather.moving {
            return;
        }
        let Some(s) = self.samples.iter().find(|s| {
            s.location == SampleLocation::CarriedBy { worker_id }
                && self.return_block(w, s.home_slot).is_err()
        }) else {
            return;
        };
        let action = super::PhysicalAction::PlaceSample {
            worker_id,
            sample_id: s.id,
            slot_id: s.home_slot,
        };
        super::jobs::physical_sample::launch(self, action);
    }

    fn return_target(&self, w: usize) -> Option<(usize, SampleId, StorageSlotId)> {
        let operator = &self.workers[w];
        if !operator.cur_job.as_ref()?.kind.can_return_samples() {
            return None;
        }
        let d = operator.cur_driver.as_ref()?;
        let mut i = d.cur_toil_index?;
        if d.toils.get(i)?.complete_mode == ToilCompleteMode::PatherArrival {
            i += 1;
        }
        let ToilAction::PlaceSampleHome { sample_id, slot_id } = d.toils.get(i)?.action else {
            return None;
        };
        if i == 0 || d.toils[i - 1].complete_mode != ToilCompleteMode::PatherArrival {
            return None;
        }
        Some((i, sample_id, slot_id))
    }
    #[must_use]
    pub fn recovery_hold(&self, worker: WorkerId) -> Option<HoldingForRecovery> {
        let w = self.worker_idx(worker)?;
        let d = self.workers[w].cur_driver.as_ref()?;
        if !d.holding_for_recovery {
            return None;
        }
        let (_, sample, destination) = self.return_target(w)?;
        Some(HoldingForRecovery {
            worker,
            job: d.job_id,
            sample,
            destination,
        })
    }
    fn return_block(&self, w: usize, slot: StorageSlotId) -> ActionCheck {
        let p = self.storage_slots[self.slot_idx(slot).ok_or(ActionBlock::UnknownSlot)?]
            .interaction_pos;
        if !self.can_reach(self.workers[w].pos, p) {
            return Err(ActionBlock::Unreachable);
        }
        self.check_vacancy(w, slot)
    }

    pub(super) fn check_vacancy(&self, w: usize, slot: StorageSlotId) -> ActionCheck {
        let occupied = self
            .samples
            .iter()
            .any(|s| s.location == (SampleLocation::StorageSlot { slot_id: slot }));
        let reserved=self.workers.iter().enumerate().any(|(i,worker)| {
            i!=w && worker.cur_driver.as_ref().is_some_and(|d| {
                !d.holding_for_recovery && d.toils.iter().skip(d.cur_toil_index.unwrap_or(d.toils.len())).any(|t|
                    matches!(t.action,ToilAction::PlaceSampleHome{slot_id,..} if slot_id==slot))
            })
        });
        if occupied || reserved {
            return Err(ActionBlock::SlotOccupied);
        }
        Ok(())
    }
    pub(super) fn should_hold_return(&self, w: usize) -> bool {
        self.return_target(w)
            .is_some_and(|(_, _, slot)| self.return_block(w, slot).is_err())
    }
    pub(super) fn resume_recovery(
        &mut self,
        w: usize,
        now: SimTick,
        out: &mut super::physical_step::PhysicalStepOutcome,
        defer_job_end: bool,
    ) -> bool {
        if self.should_hold_return(w) {
            return false;
        }
        self.workers[w]
            .cur_driver
            .as_mut()
            .expect("return driver")
            .holding_for_recovery = false;
        if let Some(cond) = self.settle_instant_and_zero_walk_toils_with(w, now, out) {
            if defer_job_end {
                out.finished_workers.push((w, cond));
            } else {
                self.cleanup_current_job(w, cond, now);
            }
            return true;
        }
        false
    }
    pub(super) fn check_redirect(
        &self,
        held: HoldingForRecovery,
        sample: SampleId,
        slot: StorageSlotId,
    ) -> ActionCheck {
        if held.sample != sample {
            return Err(ActionBlock::WrongLocation);
        }
        self.return_block(self.worker_idx(held.worker).expect("known holder"), slot)
    }
    pub(super) fn redirect_recovery(
        &mut self,
        worker: WorkerId,
        slot: StorageSlotId,
    ) -> CommandOutcome {
        let w = self.worker_idx(worker).expect("holder");
        let now = self.now_tick();
        let (i, sample, _) = self.return_target(w).expect("return leg");
        let p = self.storage_slots[self.slot_idx(slot).expect("checked")].interaction_pos;
        let steps = self
            .nav
            .find_path(&mut self.path_ws.0, self.workers[w].pos, p)
            .expect("checked path");
        let transfer = self.storage_slots[self.slot_idx(slot).expect("slot")].transfer_ticks;
        let d = self.workers[w].cur_driver.as_mut().expect("holding");
        if d.toils[i].complete_mode == ToilCompleteMode::Delay {
            d.toils[i].default_duration = transfer;
        }
        let job_id = d.job_id;
        d.toils[i].action = ToilAction::PlaceSampleHome {
            sample_id: sample,
            slot_id: slot,
        };
        d.toils[i].target_pos = Some(p);
        d.toils[i - 1].target_pos = Some(p);
        d.cur_toil_index = Some(i - 1);
        let mut out = super::physical_step::PhysicalStepOutcome::default();
        self.resume_recovery(w, now, &mut out, false);
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick: SimTick(now.0.saturating_add(self.nav.path_ticks(&steps))),
        }
    }
}
