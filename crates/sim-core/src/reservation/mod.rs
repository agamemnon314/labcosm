pub mod wait_queue;

pub(crate) use wait_queue::WaitQueue;
pub use wait_queue::WaitRequest;

use crate::ids::{CoopGroupId, JobId, StationId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

pub(crate) fn default_one_u8() -> u8 {
    1
}

pub(crate) fn is_one_u8(v: &u8) -> bool {
    *v == 1
}

/// Authoritative reservation record for a station (`max_claimants = 1` exclusive or
/// `> 1` cooperative gang bound to one shared `CoopGroupId`, mirroring `Verse.AI.ReservationManager`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationReservation {
    pub station_id: StationId,
    pub claimant: WorkerId,
    pub job_id: JobId,
    pub coop_group: Option<CoopGroupId>,
    pub reserved_tick: SimTick,
    #[serde(default = "default_one_u8", skip_serializing_if = "is_one_u8")]
    pub max_claimants: u8,
}

/// Centralized reservation ledger (mirrors `Verse.AI.ReservationManager`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationManager {
    reservations: Vec<StationReservation>,
}

impl ReservationManager {
    #[must_use]
    pub fn is_reserved(&self, station_id: StationId) -> bool {
        self.reservations.iter().any(|r| r.station_id == station_id)
    }

    #[must_use]
    pub fn can_reserve(&self, station_id: StationId, claimant: WorkerId) -> bool {
        self.can_reserve_for_group(station_id, claimant, None, 1)
    }

    #[must_use]
    pub fn can_reserve_for_group(
        &self,
        station_id: StationId,
        claimant: WorkerId,
        coop_group: Option<CoopGroupId>,
        max_claimants: u8,
    ) -> bool {
        let mut count = 0usize;
        for r in self
            .reservations
            .iter()
            .filter(|r| r.station_id == station_id)
        {
            if r.claimant == claimant {
                return true;
            }
            if max_claimants <= 1
                || coop_group.is_none()
                || r.max_claimants != max_claimants
                || r.coop_group != coop_group
            {
                return false;
            }
            count += 1;
        }
        count < usize::from(max_claimants.max(1))
    }

    #[must_use]
    pub fn reserved_by(&self, station_id: StationId) -> Option<StationReservation> {
        self.reservations
            .iter()
            .copied()
            .find(|r| r.station_id == station_id)
    }

    #[must_use]
    pub fn reserved_by_claimant(
        &self,
        station_id: StationId,
        claimant: WorkerId,
    ) -> Option<StationReservation> {
        self.reservations
            .iter()
            .copied()
            .find(|r| r.station_id == station_id && r.claimant == claimant)
    }

    pub fn reservations_on(
        &self,
        station_id: StationId,
    ) -> impl Iterator<Item = &StationReservation> {
        self.reservations
            .iter()
            .filter(move |r| r.station_id == station_id)
    }

    pub fn reserve(
        &mut self,
        station_id: StationId,
        claimant: WorkerId,
        job_id: JobId,
        coop_group: Option<CoopGroupId>,
        now: SimTick,
    ) -> bool {
        self.reserve_multi(station_id, claimant, job_id, coop_group, 1, now)
    }

    pub fn reserve_multi(
        &mut self,
        station_id: StationId,
        claimant: WorkerId,
        job_id: JobId,
        coop_group: Option<CoopGroupId>,
        max_claimants: u8,
        now: SimTick,
    ) -> bool {
        let max_c = max_claimants.max(1);
        if let Some(existing) = self.reserved_by_claimant(station_id, claimant) {
            return existing.job_id == job_id
                && existing.coop_group == coop_group
                && existing.max_claimants == max_c;
        }
        if !self.can_reserve_for_group(station_id, claimant, coop_group, max_c) {
            return false;
        }
        self.reservations.push(StationReservation {
            station_id,
            claimant,
            job_id,
            coop_group,
            reserved_tick: now,
            max_claimants: max_c,
        });
        true
    }

    pub fn release_claimed_by(&mut self, claimant: WorkerId, job_id: JobId) {
        self.reservations
            .retain(|r| !(r.claimant == claimant && r.job_id == job_id));
    }

    #[must_use]
    pub fn all(&self) -> &[StationReservation] {
        &self.reservations
    }
}
