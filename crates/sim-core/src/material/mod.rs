mod inventory;
mod ledger;

pub(crate) use inventory::Inventory;
pub use ledger::{ReagentLedger, ReagentSupplyDef, TypedReagentSupplyDef};

use crate::catalog::{ContainerKind, StorageCondition};
use crate::ids::{ReagentId, SampleId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Declarative definition of a sample rack slot (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSlotDef {
    pub id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room_supplied: bool,
    #[serde(default = "one_tick", skip_serializing_if = "is_one_tick")]
    pub transfer_ticks: u64,
}

impl Default for StorageSlotDef {
    fn default() -> Self {
        Self {
            id: StorageSlotId(1),
            name: String::new(),
            pos: GridPos::default(),
            interaction_pos: GridPos::default(),
            storage_condition: StorageCondition::Ambient,
            room_supplied: false,
            transfer_ticks: 1,
        }
    }
}

/// Runtime state of a storage slot holding at most one sample (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSlotState {
    pub id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
    pub reserved_for_sample: Option<SampleId>,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room_supplied: bool,
    #[serde(default = "one_tick", skip_serializing_if = "is_one_tick")]
    pub transfer_ticks: u64,
}

fn one_tick() -> u64 {
    1
}
fn is_one_tick(value: &u64) -> bool {
    *value == 1
}

/// Authoritative unique physical location of a sample (`ThingOwner` analog).
/// No UI or secondary map may duplicate this truth.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleLocation {
    StorageSlot { slot_id: StorageSlotId },
    CarriedBy { worker_id: WorkerId },
    InsideStation { station_id: StationId },
    StationOutput { station_id: StationId },
}

/// Declarative definition of a tracked physical sample (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleDef {
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ambient_exposure_ticks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_protection: Option<StorageCondition>,
}

impl Default for SampleDef {
    fn default() -> Self {
        Self {
            id: SampleId(1),
            name: String::new(),
            home_slot: StorageSlotId(1),
            container: ContainerKind::StandardTube,
            storage_condition: StorageCondition::Ambient,
            max_ambient_exposure_ticks: None,
            container_protection: None,
        }
    }
}

/// Exclusive execution token. A worker keeps the last handling job's token between actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialClaim {
    Job(crate::JobId),
    Process(crate::ProcessId),
    Batch(StationId),
    OutputBuffer(StationId),
}

/// Authoritative runtime state for one unique sample (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleState {
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    pub location: SampleLocation,
    pub task_ref: Option<TaskId>,
    pub claim: Option<MaterialClaim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_process: Option<crate::ProcessId>,
    pub completed_stations: Vec<StationId>,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ambient_exposure_ticks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_protection: Option<StorageCondition>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub ambient_exposure_ticks: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub thermally_compromised: bool,
}

/// Second step specification for a two-station linear pipeline (`S10`: Step A -> Step B).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowupStep {
    pub station_id: StationId,
    pub load_ticks: u64,
    pub auto_ticks: u64,
    pub unload_ticks: u64,
    #[serde(default)]
    pub reagent_cost: u32,
}

/// Read-only storage slot projection in [`crate::WorldView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSlotView {
    pub id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
    pub occupant: Option<SampleId>,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtectionSource {
    Ambient,
    Room,
    Slot,
    Chamber,
    Container,
}

/// Read-only sample projection in [`crate::WorldView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<(ProtectionSource, StorageCondition)>,
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    pub location: SampleLocation,
    pub owner_task: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<MaterialClaim>,
    pub completed_stations: Vec<StationId>,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ambient_exposure_ticks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_protection: Option<StorageCondition>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub ambient_exposure_ticks: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub thermally_compromised: bool,
}

/// Read-only reagent ledger projection in [`crate::WorldView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentLedgerView {
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub total_received: u32,
    pub in_stock: u32,
    pub reserved_in_stock: u32,
    pub reservable: u32,
    pub carried_unconsumed: u32,
    pub total_consumed: u32,
}

/// Read-only typed reagent catalog entry in [`crate::WorldView`] (`S11.1+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedReagentLedgerView {
    pub id: ReagentId,
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub total_received: u32,
    pub total_produced: u32,
    pub in_stock: u32,
    pub reserved_in_stock: u32,
    pub reservable: u32,
    pub carried_unconsumed: u32,
    pub total_consumed: u32,
    pub unit_cost_milli: i64,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
}
