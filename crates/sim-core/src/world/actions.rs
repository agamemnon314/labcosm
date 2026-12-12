use super::{CommandOutcome, Inventory, RejectReason, World};
use crate::ids::{SampleId, StationId, StorageSlotId};
use crate::material::SampleLocation;
use crate::record::{PhysicalEvent, PhysicalEventKind};
use crate::station::{ProcessRun, ProcessStage};
mod admissibility;
mod authority;
mod batches;
mod courses;
mod credentials;
mod operation;
mod service;
mod types;
pub use types::{
    ActionBlock, ActionCategory, ActionCheck, ActionDiagnostic, ActionPhase, PhysicalAction,
};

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

    pub fn sample_process(&self, id: SampleId) -> Option<crate::ProcessId> {
        self.samples.get(self.sample_idx(id)?)?.last_process
    }

    fn check_sanitize(
        &self,
        worker_id: crate::WorkerId,
        room_id: crate::RoomId,
        duration_ticks: u64,
    ) -> ActionCheck {
        let w = self.available_operator(worker_id)?;
        if duration_ticks == 0 {
            return Err(ActionBlock::InvalidDuration);
        }
        if self.environment.room_by_id(room_id).is_none() {
            return Err(ActionBlock::UnknownRoom);
        }
        if self
            .environment
            .room_at(self.workers[w].pos)
            .is_none_or(|r| r.id != room_id)
        {
            return Err(ActionBlock::WrongPosition);
        }
        Ok(())
    }
    fn check_transfer(
        &self,
        w: usize,
        sample_id: SampleId,
        slot_id: StorageSlotId,
        pickup: bool,
        wait_for_slot: bool,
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
            if !wait_for_slot {
                self.check_vacancy(w, slot_id)?;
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
            if let Some(op) = station.equipment.operation {
                match op {
                    crate::OperationDef::Load { container, .. }
                        if container == sample.container => {}
                    _ => return Err(ActionBlock::ModeUnavailable),
                }
            }
            // A declared output buffer has a separate physical location from its chamber.
            if station.autonomous_process.is_some()
                || station.active_batch.is_some()
                || (station.equipment.output_capacity.is_none() && self.station_is_busy(station_id))
            {
                return Err(ActionBlock::StationBusy);
            }
            let mode = station.physical_mode.ok_or(ActionBlock::ModeUnavailable)?;
            self.check_station_action(
                Some(w),
                station_id,
                mode.role,
                mode.family_id,
                ActionPhase::Start,
            )?;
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
            if self.institution.enforce_thermal_compromise && sample.thermally_compromised {
                return Err(ActionBlock::Compromised);
            }
        } else {
            if self.institution.enforce_skills && !worker.skills.satisfies(station.required_skills)
            {
                return Err(ActionBlock::MissingSkill);
            }
            self.credential_gate(worker.id, station_id, ActionPhase::Start)?;
            self.check_capacity(w)?;
            if sample.location == (SampleLocation::StationOutput { station_id }) {
                if !matches!(sample.claim, Some(crate::MaterialClaim::OutputBuffer(_))) {
                    return Err(ActionBlock::SampleClaimed);
                }
                return Ok(());
            }
            if let Some(b) = &station.active_batch
                && b.members.iter().any(|m| {
                    m.sample_id == Some(sample_id)
                        && !m.released
                        && (b.awaiting_start || m.available_in_chamber || m.ticks_remaining > 0)
                })
            {
                return if b.awaiting_start
                    || b.ticks_remaining == 0
                    || b.members
                        .iter()
                        .any(|m| m.sample_id == Some(sample_id) && m.available_in_chamber)
                {
                    Ok(())
                } else {
                    Err(ActionBlock::StillRunning)
                };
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
        self.check_action_mode(action, false)
    }
    pub(in crate::world) fn check_action_mode(
        &self,
        action: &PhysicalAction,
        allow_versioned_load: bool,
    ) -> ActionCheck {
        use PhysicalAction::*;
        if let PlaceSample {
            worker_id,
            sample_id,
            slot_id,
        } = *action
            && let Some(held) = self.recovery_hold(worker_id)
        {
            return self.check_redirect(held, sample_id, slot_id);
        }
        match *action {
            SetupSelfCheck {
                operator,
                station_id,
                setup_ticks,
                auto_ticks,
            } => {
                if auto_ticks == 0 {
                    return Err(ActionBlock::InvalidDuration);
                }
                let st = &self.stations[self
                    .station_idx(station_id)
                    .ok_or(ActionBlock::UnknownStation)?];
                if st.equipment.named_start
                    || st.equipment.remote_console.is_some()
                    || st.physical_mode.is_some()
                    || st.equipment.thermal_cycle.is_some()
                {
                    return Err(ActionBlock::ModeUnavailable);
                }
                self.check_action(&ManualCheck {
                    operator,
                    station_id,
                    duration_ticks: setup_ticks,
                })
            }
            ManualCheck {
                operator,
                station_id,
                duration_ticks,
            } => {
                let i = self.available_operator(operator)?;
                let s = self
                    .station_idx(station_id)
                    .ok_or(ActionBlock::UnknownStation)?;
                let station = &self.stations[s];
                if duration_ticks == 0 {
                    return Err(ActionBlock::InvalidDuration);
                }
                if station.equipment.operation.is_some() || station.equipment.joint_witness {
                    return Err(ActionBlock::ModeUnavailable);
                }
                if self.station_is_busy(station_id)
                    || self.reservations.reserved_by(station_id).is_some()
                    || station.autonomous_process.is_some()
                    || Inventory::output_sample_of(&self.samples, station_id).is_some()
                {
                    return Err(ActionBlock::StationBusy);
                }
                self.check_station_action(
                    Some(i),
                    station_id,
                    crate::FacilityRole::Process,
                    None,
                    ActionPhase::Start,
                )?;
                if !self.can_reach(self.workers[i].pos, station.interaction_pos) {
                    return Err(ActionBlock::Unreachable);
                }
                Ok(())
            }
            Bench {
                worker_id,
                station_id,
                operation,
            } => self.check_bench(worker_id, station_id, operation),
            SanitizeRoom {
                worker_id,
                room_id,
                duration_ticks,
            } => self.check_sanitize(worker_id, room_id, duration_ticks),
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
                allow_versioned_load,
            ),
            MoveWorker {
                worker_id,
                destination,
            } => {
                let worker = &self.workers[self.available_operator(worker_id)?];
                if self.in_airlock(destination) || !self.can_reach(worker.pos, destination) {
                    return Err(ActionBlock::Unreachable);
                }
                Ok(())
            }
            UnloadChamber { station_id, .. } if self.legacy_start_allowed(station_id).is_err() => {
                Err(ActionBlock::WrongProcess)
            }
            LoadChamber { station_id, .. }
                if !allow_versioned_load
                    && self
                        .equipment(station_id)
                        .is_some_and(|e| e.operation.is_some()) =>
            {
                Err(ActionBlock::ModeUnavailable)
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
            ),
            TakeFromRun {
                worker_id,
                station_id,
                sample_id,
                process_id,
            } => {
                if self.sample_process(sample_id) != Some(process_id) {
                    return Err(ActionBlock::WrongProcess);
                }
                self.check_chamber(
                    self.available_operator(worker_id)?,
                    sample_id,
                    station_id,
                    false,
                )
            }
            other => self.check_equipment_request(other),
        }
    }

    fn check_equipment_request(&self, action: PhysicalAction) -> ActionCheck {
        use PhysicalAction::*;
        match action {
            LoadBatch {
                station_id,
                worker_id,
            } => {
                if self
                    .equipment(station_id)
                    .is_some_and(|c| c.operation.is_some())
                {
                    return Err(ActionBlock::ModeUnavailable);
                }
                self.check_batch_load(worker_id, station_id)
            }
            DefinedCheck {
                station_id,
                version,
                operator,
                witness,
            } => {
                let (skill, ticks) = self.defined_check(station_id, version)?;
                self.check_joint(station_id, operator, witness, skill, ticks)
            }
            Maintain {
                station_id,
                operator,
                generation,
            } => self.check_maintenance(station_id, operator, generation),
            Train {
                station_id,
                mentor,
                trainee,
            } => self.check_train(station_id, mentor, trainee),
            Assess {
                station_id,
                assessor,
                trainee,
                session,
            } => self.check_assess(station_id, assessor, trainee, session),
            StartRun {
                station_id,
                process_id,
                operator,
                remote,
            } => self.check_named_start(station_id, process_id, operator, remote),
            StartBatchRun {
                station_id,
                process_id,
            } => {
                self.legacy_start_allowed(station_id)?;
                self.check_batch_process(station_id, process_id)
            }
            StartBatch {
                station_id,
                setup_job_id,
            } => {
                self.legacy_start_allowed(station_id)?;
                self.check_batch_start(station_id, setup_job_id)
            }
            JointCheck {
                station_id,
                operator,
                witness,
                witness_skill,
                duration_ticks,
            } => self.check_joint(station_id, operator, witness, witness_skill, duration_ticks),
            Supervise {
                process_id,
                worker_id,
                attention_permille,
            } => self.check_supervisor(process_id, worker_id, attention_permille),
            StartProcess {
                station_id,
                process_id,
            } => {
                self.legacy_start_allowed(station_id)?;
                self.check_process_start(station_id, process_id)
            }
            _ => Err(ActionBlock::ModeUnavailable),
        }
    }
    fn resolved_start(&self, action: PhysicalAction) -> PhysicalAction {
        if let PhysicalAction::StartRun {
            station_id,
            process_id,
            ..
        } = action
        {
            if self.process(station_id).is_some() {
                PhysicalAction::StartProcess {
                    station_id,
                    process_id,
                }
            } else {
                PhysicalAction::StartBatchRun {
                    station_id,
                    process_id,
                }
            }
        } else {
            action
        }
    }
    pub(super) fn submit_action(&mut self, action: PhysicalAction) -> CommandOutcome {
        self.submit_action_mode(action, false, Default::default())
    }
    pub(in crate::world) fn submit_action_from_route(
        &mut self,
        action: PhysicalAction,
    ) -> CommandOutcome {
        self.submit_action_mode(action, true, Default::default())
    }
    pub(in crate::world) fn admit_load_with_effect(
        &mut self,
        worker_id: crate::WorkerId,
        sample_id: SampleId,
        station_id: StationId,
        effect: crate::FinishEffect,
    ) -> CommandOutcome {
        self.submit_action_mode(
            PhysicalAction::LoadChamber {
                worker_id,
                sample_id,
                station_id,
            },
            true,
            effect,
        )
    }
    fn submit_action_mode(
        &mut self,
        action: PhysicalAction,
        allow_versioned_load: bool,
        effect: crate::FinishEffect,
    ) -> CommandOutcome {
        if let Err(reason) = self.check_action_mode(&action, allow_versioned_load) {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked { reason },
            };
        }
        if let PhysicalAction::PlaceSample {
            worker_id, slot_id, ..
        } = action
            && self.recovery_hold(worker_id).is_some()
        {
            return self.redirect_recovery(worker_id, slot_id);
        }
        if let PhysicalAction::SetupSelfCheck {
            operator,
            station_id,
            setup_ticks,
            auto_ticks,
        } = action
        {
            return self.start_physical_self_check(operator, station_id, setup_ticks, auto_ticks);
        }
        if let PhysicalAction::ManualCheck {
            operator,
            station_id,
            duration_ticks,
        } = action
        {
            return self.start_manual_check(operator, station_id, Some(duration_ticks));
        }
        if let PhysicalAction::DefinedCheck {
            station_id,
            version,
            operator,
            witness,
        } = action
        {
            let (_, ticks) = self.defined_check(station_id, version).expect("checked");
            return self.start_joint(station_id, operator, witness, ticks);
        }
        if let Some(outcome) = self.apply_course(action) {
            return outcome;
        }
        self.record_start_authority(action);
        let action = self.resolved_start(action);
        if let Some(result) = self.apply_equipment_action(action) {
            return result;
        }
        if let PhysicalAction::JointCheck {
            station_id,
            operator,
            witness,
            duration_ticks,
            ..
        } = action
        {
            return self.start_joint(station_id, operator, witness, duration_ticks);
        }
        if let PhysicalAction::Supervise {
            process_id,
            worker_id,
            attention_permille,
        } = action
        {
            self.assign_supervision(process_id, worker_id, attention_permille);
            return CommandOutcome::SupervisionTransferred {
                process_id,
                worker_id,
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
        super::jobs::physical_sample::launch_with_effect(self, action, effect)
    }
}

impl World {
    fn check_process_start(
        &self,
        station_id: StationId,
        process_id: crate::ProcessId,
    ) -> ActionCheck {
        let p = self.process(station_id).ok_or(ActionBlock::WrongProcess)?;
        if p.id != process_id {
            return Err(ActionBlock::WrongProcess);
        }
        self.check_station_action(
            None,
            station_id,
            p.mode.role,
            p.mode.family_id,
            ActionPhase::Commit,
        )?;
        if p.stage != ProcessStage::Loaded {
            return Err(ActionBlock::NotLoaded);
        }
        if self.reservations.is_reserved(station_id) {
            return Err(ActionBlock::StationBusy);
        }
        if self.institution.enforce_thermal_compromise
            && p.sample_id
                .and_then(|id| self.sample_idx(id))
                .is_some_and(|i| self.samples[i].thermally_compromised)
        {
            return Err(ActionBlock::Compromised);
        }
        Ok(())
    }
}
