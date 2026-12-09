use crate::{
    DoorView, PhysicalEvent, RoomView, SampleView, SimTick, StationReservation, StationView,
    StorageSlotView, TypedReagentLedgerView, WorkerView, World,
};
use serde::{Deserialize, Serialize};

/// Includes actual execution identities, custody, clocks and ordered events. No order metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalProjection {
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
        let (slots, samples) = self.project_materials();
        let (_, reagents) = self.project_reagents();
        let (doors, rooms) = self.physical_environment_views();
        let samples = samples
            .into_iter()
            .map(|s| SampleView {
                owner_task: None,
                claim: self.material_claim(s.id),
                ..s
            })
            .collect();
        let stations = self
            .stations
            .iter()
            .map(|s| self.project_station(s))
            .map(|s| StationView {
                autonomous: None,
                active_batch: s.active_batch.map(|mut batch| {
                    for m in &mut batch.members {
                        *m = crate::BatchMemberRun {
                            task_ref: None,
                            ..m.clone()
                        };
                    }
                    batch
                }),
                process: self.process(s.id).map(|p| crate::ProcessRun {
                    task_ref: None,
                    ..p.clone()
                }),
                ..s
            })
            .collect();
        let reservations = self.reservations.all().to_vec();
        PhysicalProjection {
            next_process_id: self.ids.next_process_id,
            next_job_id: self.ids.next_job_id,
            room_capabilities: self.room_capabilities(),
            tick: self.now_tick(),
            workers: self
                .workers
                .iter()
                .map(|w| self.project_worker(w))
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

/// Observation available to a worker. Off-room equipment and institutional audit logs are excluded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerObservation {
    pub tick: SimTick,
    pub worker: WorkerView,
    pub room: Option<crate::RoomId>,
    pub equipment: Vec<crate::StationId>,
    pub carried: Vec<(crate::SampleId, Option<crate::ProcessId>)>,
}
impl World {
    pub fn observe_worker(&self, id: crate::WorkerId) -> Option<WorkerObservation> {
        let worker = &self.workers[self.worker_idx(id)?];
        let room = self.environment.room_at(worker.pos).map(|r| r.id);
        let mut equipment: Vec<_> = self
            .stations
            .iter()
            .filter(|st| {
                st.has_interaction_spot(worker.pos)
                    || room.is_some_and(|id| {
                        self.environment
                            .room_at(st.footprint_pos)
                            .is_some_and(|r| r.id == id)
                    })
            })
            .map(|s| s.id)
            .collect();
        equipment.sort_unstable();
        let mut carried: Vec<_> = self
            .samples
            .iter()
            .filter(|s| s.location == (crate::SampleLocation::CarriedBy { worker_id: id }))
            .map(|s| (s.id, s.last_process))
            .collect();
        carried.sort_unstable();
        Some(WorkerObservation {
            tick: self.now_tick(),
            worker: self.project_worker(worker),
            room,
            equipment,
            carried,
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
