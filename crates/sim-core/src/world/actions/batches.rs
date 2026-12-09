use super::{ActionBlock, ActionCheck, CommandOutcome, PhysicalAction, PhysicalEventKind, World};
use crate::{BatchProcessMode, EquipmentCapabilities, JobId, StationId, WorkerId};

impl World {
    #[must_use]
    pub fn equipment(&self, station: StationId) -> Option<EquipmentCapabilities> {
        self.station_idx(station)
            .map(|i| self.stations[i].equipment)
    }
    pub(super) fn check_batch_load(&self, worker: WorkerId, station: StationId) -> ActionCheck {
        let ids = crate::material::Inventory::carried_samples_of(&self.samples, worker);
        self.check_members(worker, station, &ids)
    }
    pub(super) fn check_members(
        &self,
        worker: WorkerId,
        station: StationId,
        ids: &[crate::SampleId],
    ) -> ActionCheck {
        let w = self.available_operator(worker)?;
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        if st.batch_spec.mode == BatchProcessMode::Single {
            return Err(ActionBlock::ModeUnavailable);
        }
        let first = &self.samples[self
            .sample_idx(*ids.first().ok_or(ActionBlock::WrongLocation)?)
            .ok_or(ActionBlock::UnknownSample)?];
        let mut count = 0;
        let mut seen = std::collections::BTreeSet::new();
        for &id in ids {
            if !seen.insert(id) {
                return Err(ActionBlock::IncompatibleBatch);
            }
            let sample = &self.samples[self.sample_idx(id).ok_or(ActionBlock::UnknownSample)?];
            self.check_chamber(w, sample.id, station, true)?;
            count += 1;
            if count > st.batch_spec.capacity_units
                || sample.container != first.container
                || sample.storage_condition != first.storage_condition
            {
                return Err(ActionBlock::IncompatibleBatch);
            }
        }
        if matches!(st.batch_spec.mode, BatchProcessMode::SerialBatch { .. })
            && crate::station::batch::BatchController::remaining_cycles_before_cip(
                &st.batch_spec,
                &st.machine_state,
            )
            .is_some_and(|n| count > n)
        {
            return Err(ActionBlock::MachineUnavailable);
        }
        Ok(())
    }
    pub(super) fn check_batch_start(&self, station: StationId, job: JobId) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        let b = st
            .active_batch
            .as_ref()
            .filter(|b| b.setup_job_id == job)
            .ok_or(ActionBlock::WrongProcess)?;
        self.check_batch_process(station, b.id)
    }
    pub(super) fn check_batch_process(
        &self,
        station: StationId,
        process: crate::ProcessId,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        let b = st
            .active_batch
            .as_ref()
            .filter(|b| b.id == process)
            .ok_or(ActionBlock::WrongProcess)?;
        if self.reservations.is_reserved(station) {
            return Err(ActionBlock::StationBusy);
        }
        if !b.awaiting_start {
            return Err(ActionBlock::NotLoaded);
        }
        crate::station::batch::BatchController::check_machine_compatibility(
            station,
            &st.machine_state,
            st.physical_mode
                .map_or(crate::FacilityRole::Process, |m| m.role),
            b.family_id,
        )
        .map_err(|_| ActionBlock::MachineUnavailable)?;
        if !st.can_run() {
            return Err(ActionBlock::MachineUnavailable);
        }
        if self
            .unclean_room(st.footprint_pos, crate::FacilityRole::Process)
            .is_some()
        {
            return Err(ActionBlock::RoomContaminated);
        }
        if b.members.iter().filter_map(|m| m.sample_id).any(|id| {
            self.sample_idx(id)
                .is_none_or(|i| self.samples[i].thermally_compromised)
        }) {
            return Err(ActionBlock::Compromised);
        }
        Ok(())
    }
    pub(super) fn apply_equipment_action(
        &mut self,
        action: PhysicalAction,
    ) -> Option<CommandOutcome> {
        use PhysicalAction::*;
        let now = self.now_tick();
        let station_id = match action {
            LoadBatch {
                station_id,
                worker_id,
            } => return Some(self.load_carried_batch(station_id, worker_id, now)),
            SetSupply {
                station_id,
                available,
            } => {
                let i = self.station_idx(station_id)?;
                self.stations[i].supply_interrupted = !available;
                self.physical_events.push(
                    now,
                    PhysicalEventKind::SupplyChanged {
                        station: station_id,
                        available,
                    },
                );
                station_id
            }
            StartBatchRun { station_id, .. } | StartBatch { station_id, .. } => {
                let i = self.station_idx(station_id)?;
                let b = self.stations[i].active_batch.as_mut()?;
                b.start_batch(now);
                self.physical_events.push(
                    now,
                    PhysicalEventKind::BatchStarted {
                        station: station_id,
                        process: b.id,
                    },
                );
                station_id
            }
            _ => return None,
        };
        Some(CommandOutcome::EquipmentUpdated { station_id })
    }
}
