use crate::ids::{SampleId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

/// Declarative definition of a sample rack slot (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSlotDef {
    pub id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
}

/// Runtime state of a storage slot holding at most one sample (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSlotState {
    pub id: StorageSlotId,
    pub name: String,
    pub pos: GridPos,
    pub interaction_pos: GridPos,
    pub reserved_for_sample: Option<SampleId>,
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
}

/// Authoritative runtime state for one unique sample (`S8+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleState {
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    pub location: SampleLocation,
    pub owner_task: Option<TaskId>,
    pub completed_stations: Vec<StationId>,
}

/// Declarative reagent stock point (`S9+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentSupplyDef {
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub initial_stock: u32,
}

/// Double-entry consumable ledger (`S9+`):
/// `total_received == in_stock + carried_unconsumed + total_consumed`,
/// `reservable == in_stock - reserved_in_stock`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentLedger {
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub total_received: u32,
    pub in_stock: u32,
    pub reserved_in_stock: u32,
    pub carried_unconsumed: u32,
    pub total_consumed: u32,
}

impl ReagentLedger {
    #[must_use]
    pub fn from_def(def: &ReagentSupplyDef) -> Self {
        Self {
            name: def.name.clone(),
            stock_pos: def.stock_pos,
            interaction_pos: def.interaction_pos,
            total_received: def.initial_stock,
            in_stock: def.initial_stock,
            reserved_in_stock: 0,
            carried_unconsumed: 0,
            total_consumed: 0,
        }
    }

    #[must_use]
    pub fn reservable(&self) -> u32 {
        self.in_stock.saturating_sub(self.reserved_in_stock)
    }

    pub fn check_conservation(&self) -> Result<(), String> {
        let accounted = self
            .in_stock
            .saturating_add(self.carried_unconsumed)
            .saturating_add(self.total_consumed);
        if accounted != self.total_received {
            return Err(format!(
                "reagent conservation violated: received {} != stock {} + carried {} + consumed {}",
                self.total_received, self.in_stock, self.carried_unconsumed, self.total_consumed
            ));
        }
        if self.reserved_in_stock > self.in_stock {
            return Err(format!(
                "reagent reserved {} exceeds in_stock {}",
                self.reserved_in_stock, self.in_stock
            ));
        }
        Ok(())
    }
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
}

/// Read-only sample projection in [`crate::WorldView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleView {
    pub id: SampleId,
    pub name: String,
    pub home_slot: StorageSlotId,
    pub location: SampleLocation,
    pub owner_task: Option<TaskId>,
    pub completed_stations: Vec<StationId>,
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
