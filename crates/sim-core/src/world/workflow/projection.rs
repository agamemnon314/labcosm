use crate::{
    DoorView, PhysicalEvent, RoomView, SampleView, SimTick, StationReservation, StationView,
    StorageSlotView, TypedReagentLedgerView, WorkerView, World,
};
use serde::{Deserialize, Serialize};

/// Includes actual execution identities, custody, clocks and ordered events. No order metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalProjection {
    pub tick: SimTick,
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
        let (doors, rooms) = self.environment.project_views(self.now_tick());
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
