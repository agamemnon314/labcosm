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
        self.try_reservable().unwrap_or(0)
    }

    pub fn try_reservable(&self) -> Result<u32, String> {
        self.in_stock
            .checked_sub(self.reserved_in_stock)
            .ok_or_else(|| {
                format!(
                    "reagent reserved {} exceeds in_stock {}",
                    self.reserved_in_stock, self.in_stock
                )
            })
    }

    pub fn try_restock(&mut self, amount: u32) -> Result<(), String> {
        if amount == 0 {
            return Err("reagent restock amount must be >= 1".to_owned());
        }
        let next_received = self
            .total_received
            .checked_add(amount)
            .ok_or_else(|| "reagent total_received overflow on restock".to_owned())?;
        let next_stock = self
            .in_stock
            .checked_add(amount)
            .ok_or_else(|| "reagent in_stock overflow on restock".to_owned())?;
        self.total_received = next_received;
        self.in_stock = next_stock;
        Ok(())
    }

    pub fn try_reserve(&mut self, amount: u32) -> Result<(), String> {
        let avail = self.try_reservable()?;
        if avail < amount {
            return Err(format!(
                "insufficient reservable reagent: required {amount}, reservable {avail}"
            ));
        }
        let next_reserved = self
            .reserved_in_stock
            .checked_add(amount)
            .ok_or_else(|| "reagent reserved_in_stock overflow".to_owned())?;
        self.reserved_in_stock = next_reserved;
        Ok(())
    }

    pub fn try_release_reservation(&mut self, amount: u32) -> Result<(), String> {
        let next_reserved = self.reserved_in_stock.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot release {amount} reserved reagent from {}",
                self.reserved_in_stock
            )
        })?;
        self.reserved_in_stock = next_reserved;
        Ok(())
    }

    pub fn try_pickup_reserved(&mut self, amount: u32) -> Result<(), String> {
        let next_reserved = self.reserved_in_stock.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot pickup {amount} reserved reagent from {}",
                self.reserved_in_stock
            )
        })?;
        let next_stock = self.in_stock.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot pickup {amount} reagent from in_stock {}",
                self.in_stock
            )
        })?;
        let next_carried = self
            .carried_unconsumed
            .checked_add(amount)
            .ok_or_else(|| "reagent carried_unconsumed overflow on pickup".to_owned())?;
        self.reserved_in_stock = next_reserved;
        self.in_stock = next_stock;
        self.carried_unconsumed = next_carried;
        Ok(())
    }

    pub fn try_return_carried(&mut self, amount: u32) -> Result<(), String> {
        let next_carried = self.carried_unconsumed.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot return {amount} carried reagent from {}",
                self.carried_unconsumed
            )
        })?;
        let next_stock = self
            .in_stock
            .checked_add(amount)
            .ok_or_else(|| "reagent in_stock overflow on return".to_owned())?;
        self.carried_unconsumed = next_carried;
        self.in_stock = next_stock;
        Ok(())
    }

    pub fn try_consume_carried(&mut self, amount: u32) -> Result<(), String> {
        let next_carried = self.carried_unconsumed.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot consume {amount} carried reagent from {}",
                self.carried_unconsumed
            )
        })?;
        let next_consumed = self
            .total_consumed
            .checked_add(amount)
            .ok_or_else(|| "reagent total_consumed overflow on consume".to_owned())?;
        self.carried_unconsumed = next_carried;
        self.total_consumed = next_consumed;
        Ok(())
    }

    pub fn check_conservation(&self) -> Result<(), String> {
        let accounted = self
            .in_stock
            .checked_add(self.carried_unconsumed)
            .and_then(|v| v.checked_add(self.total_consumed))
            .ok_or_else(|| {
                format!(
                    "reagent conservation overflow: stock {} + carried {} + consumed {}",
                    self.in_stock, self.carried_unconsumed, self.total_consumed
                )
            })?;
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
