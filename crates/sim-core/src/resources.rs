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
        self.reserved_on_shelf
            .values()
            .fold(0u64, |sum, quantity| sum.saturating_add(*quantity))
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
        let reserved_total = self
            .reserved_on_shelf
            .values()
            .try_fold(0u64, |sum, quantity| sum.checked_add(*quantity))
            .ok_or_else(|| format!("material {} reservation count overflow", self.material_id))?;
        if reserved_total > self.shelf_available_total {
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
    FacilitySlot { station_id: StationId },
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
    FacilitySlot(StationId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationIndex {
    pub records: BTreeMap<ReservationTokenId, ReservationRecord>,
    pub worker_tokens: BTreeMap<WorkerId, ReservationTokenId>,
    pub sample_tokens: BTreeMap<SampleId, ReservationTokenId>,
    pub station_tokens: BTreeMap<StationId, ReservationTokenId>,
    pub tool_tokens: BTreeMap<ToolId, ReservationTokenId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facility_tokens: BTreeMap<StationId, BTreeSet<ReservationTokenId>>,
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
            ReservationTarget::FacilitySlot { station_id } => {
                if let Some(tokens) = self.facility_tokens.get_mut(station_id) {
                    tokens.remove(&token);
                    if tokens.is_empty() {
                        self.facility_tokens.remove(station_id);
                    }
                }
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

    /// Release all resources still owned by one job. Transferred equipment/output
    /// ownership is deliberately outside this set.
    pub fn release_owner(
        &mut self,
        owner: &ReservationOwner,
        materials: &mut BTreeMap<MaterialId, MaterialLedger>,
    ) -> Result<(), String> {
        let tokens: Vec<_> = self
            .records
            .values()
            .filter(|r| &r.owner == owner)
            .map(|r| r.token)
            .collect();
        for token in tokens {
            self.release(token, owner, materials)?;
        }
        Ok(())
    }

    pub fn validate_no_duplicates(&self) -> Result<(), String> {
        let mut worker_tokens = BTreeMap::new();
        let mut sample_tokens = BTreeMap::new();
        let mut station_tokens = BTreeMap::new();
        let mut tool_tokens = BTreeMap::new();
        let mut facility_tokens: BTreeMap<StationId, BTreeSet<ReservationTokenId>> =
            BTreeMap::new();
        for (key, rec) in &self.records {
            if key != &rec.token {
                return Err(format!(
                    "reservation key {key} differs from record token {}",
                    rec.token
                ));
            }
            let duplicate = match &rec.target {
                ReservationTarget::Worker { worker_id } => {
                    worker_tokens.insert(worker_id.clone(), rec.token).is_some()
                }
                ReservationTarget::SamplePickup { sample_id } => {
                    sample_tokens.insert(*sample_id, rec.token).is_some()
                }
                ReservationTarget::StationCapacity { station_id }
                | ReservationTarget::StationClean { station_id } => station_tokens
                    .insert(station_id.clone(), rec.token)
                    .is_some(),
                ReservationTarget::SharedTool { tool_id } => {
                    tool_tokens.insert(tool_id.clone(), rec.token).is_some()
                }
                ReservationTarget::FacilitySlot { station_id } => !facility_tokens
                    .entry(station_id.clone())
                    .or_default()
                    .insert(rec.token),
                ReservationTarget::MaterialShelf { .. } => false,
            };
            if duplicate {
                return Err(format!("duplicate reservation target {:?}", rec.target));
            }
        }
        if self.worker_tokens != worker_tokens
            || self.sample_tokens != sample_tokens
            || self.station_tokens != station_tokens
            || self.tool_tokens != tool_tokens
            || self.facility_tokens != facility_tokens
        {
            return Err("reservation records and target indices disagree".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod reservation_tests {
    use super::*;

    #[test]
    fn reservation_quantity_overflow_rejects_without_allocating_or_mutating() {
        let material_id = MaterialId::new("material").unwrap();
        let mut materials = BTreeMap::from([(
            material_id.clone(),
            MaterialLedger::new(material_id.clone(), "M".into(), "u".into(), u64::MAX),
        )]);
        let before = materials.clone();
        let mut ids = crate::ids::IdCounters::default();
        let old_ids = ids.clone();
        let mut reservations = ReservationIndex::default();
        let requests = [
            ResourceRequest::MaterialShelf {
                material_id: material_id.clone(),
                qty: u64::MAX,
            },
            ResourceRequest::MaterialShelf {
                material_id,
                qty: 1,
            },
        ];
        let result = crate::lab::try_reserve_all(
            ReservationOwner::Assignment {
                id: AssignmentId(1),
            },
            &requests,
            SimTime::ZERO,
            &mut ids,
            &mut reservations,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &mut materials,
            &BTreeMap::new(),
        );
        assert!(result.is_err());
        assert_eq!(ids, old_ids);
        assert_eq!(materials, before);
        assert!(reservations.records.is_empty());
    }

    #[test]
    fn corrupted_shelf_totals_return_an_error_instead_of_panicking() {
        let mut material = MaterialLedger::new(
            MaterialId::new("m").unwrap(),
            "M".into(),
            "u".into(),
            u64::MAX,
        );
        material
            .reserved_on_shelf
            .insert(ReservationTokenId(1), u64::MAX);
        material.reserved_on_shelf.insert(ReservationTokenId(2), 1);
        assert!(material.check_conservation().is_err());
        assert_eq!(material.reservable(), 0);
    }
}
