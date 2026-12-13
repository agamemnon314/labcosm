use super::projection_types::{
    ObservedBatchSummary, ObservedDoorView, ObservedReagentView, ObservedSampleView,
    ObservedSlotView, ObservedStationPanel, ObservedWorkerPresence, WorkerObservation,
};
use crate::material::{Inventory, SampleLocation, SampleState};
use crate::{
    DoorView, PhysicalEvent, RoomView, SampleView, SimTick, StationReservation, StationState,
    StationView, StorageSlotView, TypedReagentLedgerView, WorkerState, WorkerView, World,
};
use serde::{Deserialize, Serialize};

/// Includes actual execution identities, custody, clocks and ordered events. No order metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalProjection {
    #[serde(default, skip_serializing_if = "crate::QuantityView::is_empty")]
    pub quantities: crate::QuantityView,
    pub tick: SimTick,
    pub next_process_id: u64,
    pub next_job_id: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub room_capabilities: Vec<crate::RoomCapability>,
    pub workers: Vec<WorkerView>,
    pub stations: Vec<StationView>,
    pub slots: Vec<StorageSlotView>,
    pub samples: Vec<SampleView>,
    pub reagents: Vec<TypedReagentLedgerView>,
    pub rooms: Vec<RoomView>,
    pub doors: Vec<DoorView>,
    pub reservations: Vec<StationReservation>,
    pub airlocks: Vec<crate::AirlockView>,
    pub groups: Vec<crate::CoopExecutionSession>,
    pub load_experience: Vec<(crate::WorkerId, u64)>,
    pub events: Vec<PhysicalEvent>,
}

impl World {
    #[must_use]
    pub fn physical_projection(&self) -> PhysicalProjection {
        let (slots, samples) = self.project_materials_physical();
        let (_, reagents) = self.project_reagents();
        let (doors, rooms) = self.physical_environment_views();
        let stations = self
            .stations
            .iter()
            .map(|s| self.project_station_physical(s))
            .collect();
        let reservations = self.reservations.all().to_vec();
        PhysicalProjection {
            quantities: self.quantities.view(|_| true, |_| true),
            next_process_id: self.ids.next_process_id,
            next_job_id: self.ids.next_job_id,
            room_capabilities: self.room_capabilities(),
            tick: self.now_tick(),
            workers: self
                .workers
                .iter()
                .map(|w| self.project_worker_with(w, false))
                .collect(),
            airlocks: self.airlocks(),
            groups: self.cooperative_sessions().to_vec(),
            load_experience: self
                .workers
                .iter()
                .map(|w| (w.id, w.load_experience_ticks))
                .collect(),
            stations,
            samples,
            slots,
            reagents,
            rooms,
            doors,
            reservations,
            events: self.physical_events().to_vec(),
        }
    }
}

impl World {
    fn observe_sample(&self, s: &SampleState) -> ObservedSampleView {
        ObservedSampleView {
            sample_id: s.id,
            name: s.name.clone(),
            location: s.location,
            container: s.container,
            storage_condition: s.storage_condition,
            protection: self.material_protection(s),
            ambient_exposure_ticks: s.ambient_exposure_ticks,
            max_ambient_exposure_ticks: s.max_ambient_exposure_ticks,
            thermally_compromised: s.thermally_compromised,
            last_process: s.last_process,
        }
    }

    fn observe_station_panel(&self, st: &StationState) -> ObservedStationPanel {
        let (process_stage, process_id, ticks_remaining) = match &st.autonomous_process {
            Some(p) => (Some(p.stage), Some(p.id), p.ticks_remaining),
            None => (None, None, 0),
        };
        let batch = st.active_batch.as_ref().map(|b| ObservedBatchSummary {
            process_id: b.id,
            awaiting_start: b.awaiting_start,
            ticks_remaining: b.ticks_remaining,
            total_ticks: b.total_auto_ticks,
            member_count: b.members.len(),
            available_count: b
                .members
                .iter()
                .filter(|m| !m.released && (b.awaiting_start || m.available_in_chamber))
                .count(),
        });
        ObservedStationPanel {
            station_id: st.id,
            name: st.name.clone(),
            thermal: st.autonomous_process.as_ref().and_then(|p| p.thermal),
            process_stage,
            process_id,
            ticks_remaining,
            batch,
            output_samples: Inventory::output_samples_of(&self.samples, st.id),
            machine_state: st.machine_state.clone(),
            interaction_spots: st.all_interaction_spots(),
            service_generation: st.equipment.service.map(|_| st.service_state.generation),
            fault: st.service_state.fault,
            under_repair: st.service_state.job.is_some(),
            supply_interrupted: st.supply_interrupted,
            can_run: st.can_run(),
            operation: st.equipment.operation,
            occupied_by_worker: self.reservations.reserved_by(st.id).map(|r| r.claimant),
        }
    }

    fn observe_local_doors(
        &self,
        worker: &WorkerState,
        worker_room: Option<&crate::RoomState>,
    ) -> Vec<ObservedDoorView> {
        let now = self.now_tick();
        let mut doors: Vec<_> = self
            .environment
            .doors
            .iter()
            .filter(|d| {
                d.pos == worker.pos
                    || d.pos.x.abs_diff(worker.pos.x) + d.pos.y.abs_diff(worker.pos.y) == 1
                    || worker_room.is_some_and(|r| {
                        r.cells
                            .iter()
                            .any(|c| c.x.abs_diff(d.pos.x) + c.y.abs_diff(d.pos.y) == 1)
                    })
            })
            .map(|d| {
                let interlock = self.interlock_state(d);
                ObservedDoorView {
                    door_id: d.id,
                    name: d.name.clone(),
                    pos: d.pos,
                    kind: d.kind,
                    is_open: interlock.map_or_else(|| d.is_open(now), |v| v.open_side.is_some()),
                    interlock_phase: interlock.map(|v| v.phase),
                    interlock_queue_len: interlock.map_or(0, |v| v.queue_len),
                    interlock_occupant: interlock.and_then(|v| v.occupant),
                }
            })
            .collect();
        doors.sort_by_key(|d| d.door_id);
        doors
    }

    fn observe_local_materials(
        &self,
        worker: &WorkerState,
        room: Option<crate::RoomId>,
        equipment: &[crate::StationId],
    ) -> (
        Vec<ObservedSampleView>,
        Vec<ObservedSlotView>,
        Vec<ObservedSampleView>,
        Vec<ObservedReagentView>,
    ) {
        let open_lab = self.environment.rooms.is_empty();
        let same_room = |pos| {
            open_lab
                || room
                    .is_some_and(|rid| self.environment.room_at(pos).is_some_and(|r| r.id == rid))
        };
        let mut carried_samples: Vec<_> = self
            .samples
            .iter()
            .filter(|s| {
                s.location
                    == (SampleLocation::CarriedBy {
                        worker_id: worker.id,
                    })
            })
            .map(|s| self.observe_sample(s))
            .collect();
        carried_samples.sort_by_key(|s| s.sample_id);

        let mut visible_slots: Vec<_> = self
            .storage_slots
            .iter()
            .filter(|slot| same_room(slot.pos) || slot.interaction_pos == worker.pos)
            .map(|slot| ObservedSlotView {
                slot_id: slot.id,
                name: slot.name.clone(),
                pos: slot.pos,
                interaction_pos: slot.interaction_pos,
                storage_condition: slot.storage_condition,
                room_supplied: slot.room_supplied,
                occupant: self
                    .samples
                    .iter()
                    .find(|s| s.location == (SampleLocation::StorageSlot { slot_id: slot.id }))
                    .map(|s| self.observe_sample(s)),
            })
            .collect();
        visible_slots.sort_by_key(|s| s.slot_id);

        let mut visible_samples: Vec<_> = self
            .samples
            .iter()
            .filter(|s| match s.location {
                SampleLocation::CarriedBy { worker_id } => worker_id == worker.id,
                SampleLocation::StorageSlot { slot_id } => {
                    visible_slots.iter().any(|slot| slot.slot_id == slot_id)
                }
                SampleLocation::InsideStation { station_id }
                | SampleLocation::StationOutput { station_id } => equipment.contains(&station_id),
            })
            .map(|s| self.observe_sample(s))
            .collect();
        visible_samples.sort_by_key(|s| s.sample_id);

        let mut visible_reagents: Vec<_> = self
            .reagents
            .iter()
            .filter(|(_, r)| same_room(r.stock_pos) || r.interaction_pos == worker.pos)
            .map(|(&reagent_id, r)| ObservedReagentView {
                reagent_id,
                name: r.name.clone(),
                stock_pos: r.stock_pos,
                interaction_pos: r.interaction_pos,
                in_stock: r.in_stock,
                reservable: r.reservable(),
                container: r.container,
                storage_condition: r.storage_condition,
            })
            .collect();
        visible_reagents.sort_by_key(|r| r.reagent_id);

        (
            carried_samples,
            visible_slots,
            visible_samples,
            visible_reagents,
        )
    }

    /// The same personal view as `observe_worker`, without building nearby
    /// panels, material inventories or the world's event history.
    #[must_use]
    pub fn observe_person(&self, id: crate::WorkerId) -> Option<WorkerView> {
        Some(self.project_worker_with(&self.workers[self.worker_idx(id)?], false))
    }

    pub fn observe_worker(&self, id: crate::WorkerId) -> Option<WorkerObservation> {
        let worker = &self.workers[self.worker_idx(id)?];
        let worker_room = self.environment.room_at(worker.pos);
        let room = worker_room.map(|r| r.id);
        let open_lab = self.environment.rooms.is_empty();
        let same_room = |pos| {
            open_lab
                || room
                    .is_some_and(|rid| self.environment.room_at(pos).is_some_and(|r| r.id == rid))
        };
        let mut stations: Vec<_> = self
            .stations
            .iter()
            .filter(|st| {
                st.has_interaction_spot(worker.pos)
                    || st.equipment.remote_console == Some(worker.pos)
                    || same_room(st.footprint_pos)
            })
            .map(|st| self.observe_station_panel(st))
            .collect();
        stations.sort_by_key(|s| s.station_id);
        let equipment: Vec<_> = stations.iter().map(|s| s.station_id).collect();
        let (carried_samples, visible_slots, visible_samples, visible_reagents) =
            self.observe_local_materials(worker, room, &equipment);
        let carried: Vec<_> = carried_samples
            .iter()
            .map(|s| (s.sample_id, s.last_process))
            .collect();
        let mut colocated_workers: Vec<_> = self
            .workers
            .iter()
            .filter(|other| {
                other.id != worker.id && (other.pos == worker.pos || same_room(other.pos))
            })
            .map(|other| ObservedWorkerPresence {
                worker_id: other.id,
                name: other.name.clone(),
                role: other.role,
                pos: other.pos,
                gown: other.gown,
                moving: other.pather.moving,
                busy: other.cur_job.is_some(),
            })
            .collect();
        colocated_workers.sort_by_key(|w| w.worker_id);
        let room_capabilities = self
            .room_capabilities()
            .into_iter()
            .filter(|c| room.is_some_and(|rid| c.room == rid))
            .collect();
        let adjacent_doors = self.observe_local_doors(worker, worker_room);
        let quantities = self.quantities.view(
            |id| visible_samples.iter().any(|s| s.sample_id == id),
            |id| equipment.contains(&id),
        );
        Some(WorkerObservation {
            quantities,
            tick: self.now_tick(),
            worker: self.project_worker_with(worker, false),
            room,
            equipment,
            carried,
            stations,
            carried_samples,
            visible_slots,
            visible_samples,
            visible_reagents,
            room_cleanliness_permille: worker_room.map(|r| r.cleanliness_permille),
            room_min_cleanliness_permille: worker_room.map(|r| r.min_cleanliness_permille),
            room_capabilities,
            adjacent_doors,
            colocated_workers,
            supervising: worker.supervising.clone(),
        })
    }

    /// Read the same authorisation rule used by admission and continuation without issuing work.
    pub fn observe_credential(
        &self,
        id: crate::WorkerId,
        station: crate::StationId,
        phase: crate::ActionPhase,
    ) -> crate::ActionCheck {
        if !self
            .observe_worker(id)
            .ok_or(crate::ActionBlock::UnknownWorker)?
            .equipment
            .contains(&station)
        {
            return Err(crate::ActionBlock::WrongPosition);
        }
        self.credential_gate(id, station, phase)
    }
}

impl World {
    pub(super) fn physical_environment_views(&self) -> (Vec<DoorView>, Vec<RoomView>) {
        let (mut doors, rooms) = self.environment.project_views(self.now_tick());
        for door in &mut doors {
            if let Some(view) = self
                .environment
                .door_at(door.pos)
                .and_then(|d| self.interlock_state(d))
            {
                door.is_open = view.open_side.is_some();
            }
        }
        (doors, rooms)
    }
}
