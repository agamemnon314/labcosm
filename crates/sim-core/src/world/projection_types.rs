use super::{GatePhase, RoomCapability, WorkerView};
use crate::MachineState;
use crate::catalog::{
    CleanroomGown, ContainerKind, DoorKind, OperationDef, StorageCondition, WorkerRole,
};
use crate::ids::{DoorId, ProcessId, ReagentId, SampleId, StationId, StorageSlotId, WorkerId};
use crate::material::{ProtectionSource, SampleLocation};
use crate::scenario::GridPos;
use crate::station::ProcessStage;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Pure physical summary of an active batch on an observable station panel (zero order leaks).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedBatchSummary {
    pub process_id: ProcessId,
    pub awaiting_start: bool,
    pub ticks_remaining: u64,
    pub total_ticks: u64,
    pub member_count: usize,
    pub available_count: usize,
}

/// Local station control-panel state observable in the same room or at a connected remote console.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedStationPanel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<crate::ThermalCycle>,
    pub station_id: StationId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_stage: Option<ProcessStage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_id: Option<ProcessId>,
    pub ticks_remaining: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<ObservedBatchSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_samples: Vec<SampleId>,
    pub machine_state: MachineState,
    pub interaction_spots: Vec<crate::GridPos>,
    pub service_generation: Option<u64>,
    pub fault: bool,
    pub under_repair: bool,
    pub supply_interrupted: bool,
    pub can_run: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<OperationDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupied_by_worker: Option<WorkerId>,
}

/// Physical sample facts observable locally without workflow claim/task metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedSampleView {
    pub sample_id: SampleId,
    pub name: String,
    pub location: SampleLocation,
    pub container: ContainerKind,
    pub storage_condition: StorageCondition,
    pub protection: (ProtectionSource, StorageCondition),
    pub ambient_exposure_ticks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ambient_exposure_ticks: Option<u32>,
    pub thermally_compromised: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_process: Option<ProcessId>,
}

/// Storage slot observable in the worker's current room or standing spot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedSlotView {
    pub slot_id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
    pub storage_condition: StorageCondition,
    pub room_supplied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupant: Option<ObservedSampleView>,
}

/// Reagent dispenser observable in the worker's current room or standing spot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedReagentView {
    pub reagent_id: ReagentId,
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub in_stock: u32,
    pub reservable: u32,
    pub container: ContainerKind,
    pub storage_condition: StorageCondition,
}

/// Adjacent door or interlocked airlock visible from the worker's current room/position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedDoorView {
    pub door_id: DoorId,
    pub name: String,
    pub pos: GridPos,
    pub kind: DoorKind,
    pub is_open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interlock_phase: Option<GatePhase>,
    pub interlock_queue_len: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interlock_occupant: Option<WorkerId>,
}

/// Physical presence of another worker in the same room or position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedWorkerPresence {
    pub worker_id: WorkerId,
    pub name: String,
    pub role: WorkerRole,
    pub pos: GridPos,
    pub gown: CleanroomGown,
    pub moving: bool,
    pub busy: bool,
}

/// Observation available to a worker. Off-room non-networked equipment and business orders are excluded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerObservation {
    #[serde(default, skip_serializing_if = "crate::QuantityView::is_empty")]
    pub quantities: crate::QuantityView,
    pub tick: SimTick,
    pub worker: WorkerView,
    pub room: Option<crate::RoomId>,
    pub equipment: Vec<crate::StationId>,
    pub carried: Vec<(crate::SampleId, Option<crate::ProcessId>)>,
    pub stations: Vec<ObservedStationPanel>,
    pub carried_samples: Vec<ObservedSampleView>,
    pub visible_slots: Vec<ObservedSlotView>,
    pub visible_samples: Vec<ObservedSampleView>,
    pub visible_reagents: Vec<ObservedReagentView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_cleanliness_permille: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_min_cleanliness_permille: Option<u16>,
    pub room_capabilities: Vec<RoomCapability>,
    pub adjacent_doors: Vec<ObservedDoorView>,
    pub colocated_workers: Vec<ObservedWorkerPresence>,
    pub supervising: Vec<(ProcessId, u16)>,
}
