use super::{CommandOutcome, RejectReason, World};
use crate::ids::{SampleId, StationId, StorageSlotId, WorkerId};
use crate::material::{Inventory, SampleLocation};
use crate::record::{PhysicalEvent, PhysicalEventKind};
use crate::station::{ProcessRun, ProcessStage};
mod types;
pub use types::{ActionBlock, ActionCheck, PhysicalAction};

impl World {
    #[must_use]
    pub fn physical_events(&self) -> &[PhysicalEvent] {
        self.physical_events.entries()
    }

    #[must_use]
    pub fn process(&self, station: StationId) -> Option<&ProcessRun> {
        self.stations
            .get(self.station_idx(station)?)?
            .autonomous_process
            .as_ref()
    }

    #[must_use]
    pub fn material_claim(&self, sample: SampleId) -> Option<crate::MaterialClaim> {
        self.samples.get(self.sample_idx(sample)?)?.claim
    }

    fn available_operator(&self, id: WorkerId) -> Result<usize, ActionBlock> {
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

    fn check_capacity(&self, index: usize) -> ActionCheck {
        let worker = &self.workers[index];
        if Inventory::carried_samples_of(&self.samples, worker.id).len()
            >= worker.tray_capacity as usize
        {
            return Err(ActionBlock::TrayFull);
        }
        Ok(())
    }

    fn check_transfer(
        &self,
        w: usize,
        sample_id: SampleId,
        slot_id: StorageSlotId,
        pickup: bool,
    ) -> ActionCheck {
        let slot = &self.storage_slots[self.slot_idx(slot_id).ok_or(ActionBlock::UnknownSlot)?];
        let sample = &self.samples[self
            .sample_idx(sample_id)
            .ok_or(ActionBlock::UnknownSample)?];
        let worker = &self.workers[w];
        if worker.pos != slot.interaction_pos {
            return Err(ActionBlock::WrongPosition);
        }
        let location = SampleLocation::StorageSlot { slot_id };
        if pickup {
            if sample.claim.is_some() {
                return Err(ActionBlock::SampleClaimed);
            }
            if sample.location != location {
                return Err(ActionBlock::WrongLocation);
            }
            self.check_capacity(w)?;
        } else {
            if sample.location
                != (SampleLocation::CarriedBy {
                    worker_id: worker.id,
                })
            {
                return Err(ActionBlock::WrongLocation);
            }
            if self.samples.iter().any(|s| s.location == location)
                || self
                    .workers
                    .iter()
                    .filter_map(|w| w.cur_driver.as_ref())
                    .any(|d| {
                        d.toils.iter().any(|t| {
                            matches!(t.action,
                crate::ToilAction::PlaceSampleHome { slot_id: id,.. } if id==slot_id)
                        })
                    })
            {
                return Err(ActionBlock::SlotOccupied);
            }
        }
        Ok(())
    }

    fn check_chamber(
        &self,
        w: usize,
        sample_id: SampleId,
        station_id: StationId,
        load: bool,
        task: Option<crate::TaskId>,
    ) -> ActionCheck {
        let station = &self.stations[self
            .station_idx(station_id)
            .ok_or(ActionBlock::UnknownStation)?];
        let sample = &self.samples[self
            .sample_idx(sample_id)
            .ok_or(ActionBlock::UnknownSample)?];
        let worker = &self.workers[w];
        if !station.has_interaction_spot(worker.pos) {
            return Err(ActionBlock::WrongPosition);
        }
        if self.reservations.is_reserved(station_id) {
            return Err(ActionBlock::StationBusy);
        }
        if load {
            if self.station_is_busy(station_id) {
                return Err(ActionBlock::StationBusy);
            }
            let mode = station.physical_mode.ok_or(ActionBlock::ModeUnavailable)?;
            if mode.load_ticks == 0 || mode.auto_ticks == 0 || mode.unload_ticks == 0 {
                return Err(ActionBlock::ModeUnavailable);
            }
            if sample.location
                != (SampleLocation::CarriedBy {
                    worker_id: worker.id,
                })
            {
                return Err(ActionBlock::WrongLocation);
            }
            if sample.thermally_compromised {
                return Err(ActionBlock::Compromised);
            }
        } else {
            self.check_capacity(w)?;
            if sample.task_ref.is_some() && sample.task_ref != task {
                return Err(ActionBlock::SampleClaimed);
            }
            if sample.location == (SampleLocation::StationOutput { station_id }) {
                if !matches!(sample.claim, Some(crate::MaterialClaim::OutputBuffer(_))) {
                    return Err(ActionBlock::SampleClaimed);
                }
                return Ok(());
            }
            let process = station
                .autonomous_process
                .as_ref()
                .ok_or(ActionBlock::WrongProcess)?;
            if process.sample_id != Some(sample_id) {
                return Err(ActionBlock::WrongProcess);
            }
            if process.stage == ProcessStage::Running {
                return Err(ActionBlock::StillRunning);
            }
        }
        Ok(())
    }

    pub fn check_action(&self, action: &PhysicalAction) -> ActionCheck {
        self.check_action_for(action, None)
    }
    fn check_action_for(
        &self,
        action: &PhysicalAction,
        task: Option<crate::TaskId>,
    ) -> ActionCheck {
        use PhysicalAction::*;
        match *action {
            PickupSample {
                worker_id,
                sample_id,
                slot_id,
            }
            | PlaceSample {
                worker_id,
                sample_id,
                slot_id,
            } => self.check_transfer(
                self.available_operator(worker_id)?,
                sample_id,
                slot_id,
                matches!(action, PickupSample { .. }),
            ),
            MoveWorker {
                worker_id,
                destination,
            } => {
                let worker = &self.workers[self.available_operator(worker_id)?];
                if !self.can_reach(worker.pos, destination) {
                    return Err(ActionBlock::Unreachable);
                }
                Ok(())
            }
            LoadChamber {
                worker_id,
                sample_id,
                station_id,
            }
            | UnloadChamber {
                worker_id,
                sample_id,
                station_id,
            } => self.check_chamber(
                self.available_operator(worker_id)?,
                sample_id,
                station_id,
                matches!(action, LoadChamber { .. }),
                task,
            ),
            StartProcess {
                station_id,
                process_id,
            } => {
                let p = self.process(station_id).ok_or(ActionBlock::WrongProcess)?;
                if p.id != process_id {
                    return Err(ActionBlock::WrongProcess);
                }
                if p.stage != ProcessStage::Loaded {
                    return Err(ActionBlock::NotLoaded);
                }
                if self.reservations.is_reserved(station_id) {
                    return Err(ActionBlock::StationBusy);
                }
                if p.sample_id
                    .and_then(|id| self.sample_idx(id))
                    .is_some_and(|i| self.samples[i].thermally_compromised)
                {
                    return Err(ActionBlock::Compromised);
                }
                Ok(())
            }
        }
    }

    pub(super) fn submit_action(&mut self, action: PhysicalAction) -> CommandOutcome {
        self.submit_action_for(action, None)
    }
    pub(in crate::world) fn submit_action_for(
        &mut self,
        action: PhysicalAction,
        task: Option<crate::TaskId>,
    ) -> CommandOutcome {
        if let Err(reason) = self.check_action_for(&action, task) {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked { reason },
            };
        }
        if let PhysicalAction::StartProcess {
            station_id,
            process_id,
        } = action
        {
            let now = self.now_tick();
            let i = self.station_idx(station_id).expect("checked station");
            self.stations[i]
                .autonomous_process
                .as_mut()
                .expect("checked process")
                .start_run(now);
            self.physical_events.push(
                now,
                PhysicalEventKind::ProcessStarted {
                    station: station_id,
                    process: process_id,
                },
            );
            return CommandOutcome::ProcessStarted { process_id };
        }
        super::jobs::physical_sample::launch(self, action, task)
    }
}
