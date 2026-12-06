use crate::ids::{
    AssignmentId, MaterialId, OperationId, OrderId, ReservationTokenId, SampleId, StationId,
    ToolId, WorkerId,
};
use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Single authoritative physical location of a sample.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleLocation {
    Stored { station_id: StationId },
    Carried { worker_id: WorkerId },
    OnStation { station_id: StationId },
    Archived { station_id: StationId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub id: SampleId,
    pub order_id: OrderId,
    pub location: SampleLocation,
    pub current_stage_index: usize,
    pub received_at_ms: SimTime,
}

/// Material conservation ledger:
/// `total_received == shelf_available_total + issued_unconsumed + consumed + scrapped`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialLedger {
    pub material_id: MaterialId,
    pub name_zh: String,
    pub unit_zh: String,
    pub total_received: u64,
    pub shelf_available_total: u64,
    pub issued_unconsumed: u64,
    pub consumed: u64,
    pub scrapped: u64,
    /// Shelf reservations keyed by reservation token.
    pub reserved_on_shelf: BTreeMap<ReservationTokenId, u64>,
}

impl MaterialLedger {
    pub fn new(
        material_id: MaterialId,
        name_zh: String,
        unit_zh: String,
        initial_stock: u64,
    ) -> Self {
        Self {
            material_id,
            name_zh,
            unit_zh,
            total_received: initial_stock,
            shelf_available_total: initial_stock,
            issued_unconsumed: 0,
            consumed: 0,
            scrapped: 0,
            reserved_on_shelf: BTreeMap::new(),
        }
    }

    pub fn reserved_total(&self) -> u64 {
        self.reserved_on_shelf.values().copied().sum()
    }

    pub fn reservable(&self) -> u64 {
        self.shelf_available_total
            .saturating_sub(self.reserved_total())
    }

    pub fn check_conservation(&self) -> Result<(), String> {
        let rhs = self
            .shelf_available_total
            .checked_add(self.issued_unconsumed)
            .and_then(|v| v.checked_add(self.consumed))
            .and_then(|v| v.checked_add(self.scrapped))
            .ok_or_else(|| format!("material {} counter overflow", self.material_id))?;
        if self.total_received != rhs {
            return Err(format!(
                "material {} conservation violated: total_received ({}) != shelf({}) + issued({}) + consumed({}) + scrapped({})",
                self.material_id,
                self.total_received,
                self.shelf_available_total,
                self.issued_unconsumed,
                self.consumed,
                self.scrapped
            ));
        }
        if self.reserved_total() > self.shelf_available_total {
            return Err(format!(
                "material {} reserved ({}) > shelf_available_total ({})",
                self.material_id,
                self.reserved_total(),
                self.shelf_available_total
            ));
        }
        Ok(())
    }

    pub fn receive(&mut self, qty: u64) -> Result<(), String> {
        self.total_received = self
            .total_received
            .checked_add(qty)
            .ok_or_else(|| format!("material {} receive overflow", self.material_id))?;
        self.shelf_available_total = self
            .shelf_available_total
            .checked_add(qty)
            .ok_or_else(|| format!("material {} shelf overflow", self.material_id))?;
        Ok(())
    }

    pub fn issue_reserved(&mut self, token: ReservationTokenId, qty: u64) -> Result<(), String> {
        let reserved =
            self.reserved_on_shelf.get(&token).copied().ok_or_else(|| {
                format!("missing shelf reservation {token} for {}", self.material_id)
            })?;
        if reserved != qty {
            return Err(format!(
                "shelf reservation {token} qty mismatch: expected {reserved}, got {qty}"
            ));
        }
        if self.shelf_available_total < qty {
            return Err(format!(
                "insufficient shelf stock {} for issue {qty}",
                self.material_id
            ));
        }
        self.reserved_on_shelf.remove(&token);
        self.shelf_available_total -= qty;
        self.issued_unconsumed += qty;
        Ok(())
    }

    pub fn consume_issued(&mut self, qty: u64) -> Result<(), String> {
        if self.issued_unconsumed < qty {
            return Err(format!(
                "insufficient issued_unconsumed {} ({}) to consume {qty}",
                self.material_id, self.issued_unconsumed
            ));
        }
        self.issued_unconsumed -= qty;
        self.consumed += qty;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SharedToolState {
    Docked {
        dock_id: StationId,
    },
    CheckedOut {
        worker_id: WorkerId,
        assignment_id: AssignmentId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTool {
    pub id: ToolId,
    pub name_zh: String,
    pub dock_station_id: StationId,
    pub accepting_reservations: bool,
    pub state: SharedToolState,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReservationOwner {
    Assignment { id: AssignmentId },
    Operation { id: OperationId },
    OutputSample { id: SampleId },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReservationTarget {
    Worker { worker_id: WorkerId },
    SamplePickup { sample_id: SampleId },
    MaterialShelf { material_id: MaterialId, qty: u64 },
    StationCapacity { station_id: StationId },
    StationClean { station_id: StationId },
    SharedTool { tool_id: ToolId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationRecord {
    pub token: ReservationTokenId,
    pub owner: ReservationOwner,
    pub target: ReservationTarget,
    pub created_at_ms: SimTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceRequest {
    Worker(WorkerId),
    SamplePickup(SampleId),
    MaterialShelf { material_id: MaterialId, qty: u64 },
    StationCapacity(StationId),
    StationClean(StationId),
    SharedTool(ToolId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationIndex {
    pub records: BTreeMap<ReservationTokenId, ReservationRecord>,
    pub worker_tokens: BTreeMap<WorkerId, ReservationTokenId>,
    pub sample_tokens: BTreeMap<SampleId, ReservationTokenId>,
    pub station_tokens: BTreeMap<StationId, ReservationTokenId>,
    pub tool_tokens: BTreeMap<ToolId, ReservationTokenId>,
}

impl ReservationIndex {
    pub fn release(
        &mut self,
        token: ReservationTokenId,
        expected_owner: &ReservationOwner,
        materials: &mut BTreeMap<MaterialId, MaterialLedger>,
    ) -> Result<ReservationRecord, String> {
        let Some(existing) = self.records.get(&token) else {
            return Err(format!("reservation token {token} does not exist"));
        };
        if &existing.owner != expected_owner {
            return Err(format!(
                "reservation token {token} owner mismatch: actual {:?}, expected {:?}",
                existing.owner, expected_owner
            ));
        }
        let removed = self.records.remove(&token).expect("checked above");
        match &removed.target {
            ReservationTarget::Worker { worker_id } => {
                self.worker_tokens.remove(worker_id);
            }
            ReservationTarget::SamplePickup { sample_id } => {
                self.sample_tokens.remove(sample_id);
            }
            ReservationTarget::MaterialShelf { material_id, .. } => {
                if let Some(ledger) = materials.get_mut(material_id) {
                    ledger.reserved_on_shelf.remove(&token);
                }
            }
            ReservationTarget::StationCapacity { station_id }
            | ReservationTarget::StationClean { station_id } => {
                self.station_tokens.remove(station_id);
            }
            ReservationTarget::SharedTool { tool_id } => {
                self.tool_tokens.remove(tool_id);
            }
        }
        Ok(removed)
    }

    pub fn transfer_owner(
        &mut self,
        token: ReservationTokenId,
        expected_owner: &ReservationOwner,
        new_owner: ReservationOwner,
    ) -> Result<(), String> {
        let Some(rec) = self.records.get_mut(&token) else {
            return Err(format!("reservation token {token} does not exist"));
        };
        if &rec.owner != expected_owner {
            return Err(format!(
                "reservation token {token} transfer owner mismatch: actual {:?}, expected {:?}",
                rec.owner, expected_owner
            ));
        }
        rec.owner = new_owner;
        Ok(())
    }

    pub fn validate_no_duplicates(&self) -> Result<(), String> {
        let mut seen_workers = BTreeSet::new();
        let mut seen_samples = BTreeSet::new();
        let mut seen_stations = BTreeSet::new();
        let mut seen_tools = BTreeSet::new();
        for rec in self.records.values() {
            match &rec.target {
                ReservationTarget::Worker { worker_id } => {
                    if !seen_workers.insert(worker_id.clone()) {
                        return Err(format!("duplicate worker reservation {worker_id}"));
                    }
                }
                ReservationTarget::SamplePickup { sample_id } => {
                    if !seen_samples.insert(*sample_id) {
                        return Err(format!("duplicate sample reservation {sample_id}"));
                    }
                }
                ReservationTarget::StationCapacity { station_id }
                | ReservationTarget::StationClean { station_id } => {
                    if !seen_stations.insert(station_id.clone()) {
                        return Err(format!("duplicate station reservation {station_id}"));
                    }
                }
                ReservationTarget::SharedTool { tool_id } => {
                    if !seen_tools.insert(tool_id.clone()) {
                        return Err(format!("duplicate tool reservation {tool_id}"));
                    }
                }
                ReservationTarget::MaterialShelf { .. } => {}
            }
        }
        Ok(())
    }
}
