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
    pub events: Vec<PhysicalEvent>,
}

impl World {
    #[must_use]
    pub fn physical_projection(&self) -> PhysicalProjection {
        let v = self.view();
        let samples = v
            .samples
            .into_iter()
            .map(|s| SampleView {
                owner_task: None,
                claim: self.material_claim(s.id),
                ..s
            })
            .collect();
        let stations = v
            .stations
            .into_iter()
            .map(|s| StationView {
                autonomous: None,
                process: self.process(s.id).map(|p| crate::ProcessRun {
                    task_ref: None,
                    ..p.clone()
                }),
                ..s
            })
            .collect();
        let reservations = v
            .reservations
            .into_iter()
            .map(|r| StationReservation { task_id: None, ..r })
            .collect();
        PhysicalProjection {
            tick: v.now_tick,
            workers: v.workers,
            stations,
            samples,
            slots: v.storage_slots,
            reagents: v.reagent_catalog,
            rooms: v.rooms,
            doors: v.doors,
            reservations,
            events: self.physical_events().to_vec(),
        }
    }
}
