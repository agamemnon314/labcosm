use crate::catalog::{ContainerKind, StorageCondition};
use crate::ids::ReagentId;
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

fn default_reagent_id() -> ReagentId {
    ReagentId(1)
}

/// Declarative legacy reagent stock point (`S9–S10`, defaults to `ReagentId(1)`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentSupplyDef {
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub initial_stock: u32,
}

/// Declarative typed reagent catalog entry (`S11.1+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedReagentSupplyDef {
    pub id: ReagentId,
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub initial_stock: u32,
    #[serde(default)]
    pub unit_cost_milli: i64,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
}

impl Default for TypedReagentSupplyDef {
    fn default() -> Self {
        Self {
            id: ReagentId(1),
            name: String::new(),
            stock_pos: GridPos::default(),
            interaction_pos: GridPos::default(),
            initial_stock: 0,
            unit_cost_milli: 0,
            container: ContainerKind::StandardTube,
            storage_condition: StorageCondition::Ambient,
        }
    }
}

/// Double-entry consumable & producible reagent ledger (`S9+` / `S11.1+`):
/// `total_received + total_produced == in_stock + carried_unconsumed + total_consumed`,
/// `reservable == in_stock - reserved_in_stock`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentLedger {
    #[serde(default = "default_reagent_id")]
    pub id: ReagentId,
    pub name: String,
    pub stock_pos: GridPos,
    pub interaction_pos: GridPos,
    pub total_received: u32,
    #[serde(default)]
    pub total_produced: u32,
    pub in_stock: u32,
    pub reserved_in_stock: u32,
    pub carried_unconsumed: u32,
    pub total_consumed: u32,
    #[serde(default)]
    pub unit_cost_milli: i64,
    #[serde(default, skip_serializing_if = "ContainerKind::is_default")]
    pub container: ContainerKind,
    #[serde(default, skip_serializing_if = "StorageCondition::is_default")]
    pub storage_condition: StorageCondition,
}

impl ReagentLedger {
    #[must_use]
    pub fn from_def(def: &ReagentSupplyDef) -> Self {
        Self {
            id: ReagentId(1),
            name: def.name.clone(),
            stock_pos: def.stock_pos,
            interaction_pos: def.interaction_pos,
            total_received: def.initial_stock,
            total_produced: 0,
            in_stock: def.initial_stock,
            reserved_in_stock: 0,
            carried_unconsumed: 0,
            total_consumed: 0,
            unit_cost_milli: 0,
            container: ContainerKind::StandardTube,
            storage_condition: StorageCondition::Ambient,
        }
    }

    #[must_use]
    pub fn from_typed_def(def: &TypedReagentSupplyDef) -> Self {
        Self {
            id: def.id,
            name: def.name.clone(),
            stock_pos: def.stock_pos,
            interaction_pos: def.interaction_pos,
            total_received: def.initial_stock,
            total_produced: 0,
            in_stock: def.initial_stock,
            reserved_in_stock: 0,
            carried_unconsumed: 0,
            total_consumed: 0,
            unit_cost_milli: def.unit_cost_milli,
            container: def.container,
            storage_condition: def.storage_condition,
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
                    "reagent {} reserved {} exceeds in_stock {}",
                    self.id, self.reserved_in_stock, self.in_stock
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

    pub fn try_produce(&mut self, amount: u32) -> Result<(), String> {
        if amount == 0 {
            return Ok(());
        }
        let next_produced = self
            .total_produced
            .checked_add(amount)
            .ok_or_else(|| "reagent total_produced overflow on produce".to_owned())?;
        let next_stock = self
            .in_stock
            .checked_add(amount)
            .ok_or_else(|| "reagent in_stock overflow on produce".to_owned())?;
        self.total_produced = next_produced;
        self.in_stock = next_stock;
        Ok(())
    }

    pub fn try_reserve(&mut self, amount: u32) -> Result<(), String> {
        let avail = self.try_reservable()?;
        if avail < amount {
            return Err(format!(
                "insufficient reservable reagent {}: required {amount}, reservable {avail}",
                self.id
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
                "cannot release {amount} reserved reagent {} from {}",
                self.id, self.reserved_in_stock
            )
        })?;
        self.reserved_in_stock = next_reserved;
        Ok(())
    }

    pub fn try_pickup_reserved(&mut self, amount: u32) -> Result<(), String> {
        let next_reserved = self.reserved_in_stock.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot pickup {amount} reserved reagent {} from {}",
                self.id, self.reserved_in_stock
            )
        })?;
        let next_stock = self.in_stock.checked_sub(amount).ok_or_else(|| {
            format!(
                "cannot pickup {amount} reagent {} from in_stock {}",
                self.id, self.in_stock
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
                "cannot return {amount} carried reagent {} from {}",
                self.id, self.carried_unconsumed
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
                "cannot consume {amount} carried reagent {} from {}",
                self.id, self.carried_unconsumed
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

    pub fn try_consume_direct(&mut self, amount: u32) -> Result<(), String> {
        let avail = self.try_reservable()?;
        if avail < amount {
            return Err(format!(
                "insufficient reservable reagent {}: required {amount}, reservable {avail}",
                self.id
            ));
        }
        let next_stock = self
            .in_stock
            .checked_sub(amount)
            .ok_or_else(|| "reagent in_stock underflow on direct consume".to_owned())?;
        let next_consumed = self
            .total_consumed
            .checked_add(amount)
            .ok_or_else(|| "reagent total_consumed overflow on direct consume".to_owned())?;
        self.in_stock = next_stock;
        self.total_consumed = next_consumed;
        Ok(())
    }

    pub fn check_conservation(&self) -> Result<(), String> {
        let supply = self
            .total_received
            .checked_add(self.total_produced)
            .ok_or_else(|| "reagent supply overflow".to_owned())?;
        let accounted = self
            .in_stock
            .checked_add(self.carried_unconsumed)
            .and_then(|v| v.checked_add(self.total_consumed))
            .ok_or_else(|| {
                format!(
                    "reagent {} conservation overflow: stock {} + carried {} + consumed {}",
                    self.id, self.in_stock, self.carried_unconsumed, self.total_consumed
                )
            })?;
        if accounted != supply {
            return Err(format!(
                "reagent {} conservation violated: received {} + produced {} != stock {} + carried {} + consumed {}",
                self.id,
                self.total_received,
                self.total_produced,
                self.in_stock,
                self.carried_unconsumed,
                self.total_consumed
            ));
        }
        if self.reserved_in_stock > self.in_stock {
            return Err(format!(
                "reagent {} reserved {} exceeds in_stock {}",
                self.id, self.reserved_in_stock, self.in_stock
            ));
        }
        Ok(())
    }
}
