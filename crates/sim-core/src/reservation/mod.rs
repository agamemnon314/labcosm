pub mod wait_queue;

pub(crate) use wait_queue::WaitQueue;
pub use wait_queue::WaitRequest;

use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Authoritative exclusive reservation record for a capacity-1 station
/// (mirrors `Verse.AI.ReservationManager.Reservation`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationReservation {
    pub station_id: StationId,
    pub claimant: WorkerId,
    pub job_id: JobId,
    pub task_id: Option<TaskId>,
    pub reserved_tick: SimTick,
}

/// Centralized reservation ledger (mirrors `Verse.AI.ReservationManager`).
/// Stations with capacity 1 permit at most one active `StationReservation` at a time.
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
        match self.reserved_by(station_id) {
            None => true,
            Some(existing) => existing.claimant == claimant,
        }
    }

    #[must_use]
    pub fn reserved_by(&self, station_id: StationId) -> Option<StationReservation> {
        self.reservations
            .iter()
            .copied()
            .find(|r| r.station_id == station_id)
    }

    pub fn reserve(
        &mut self,
        station_id: StationId,
        claimant: WorkerId,
        job_id: JobId,
        task_id: Option<TaskId>,
        now: SimTick,
    ) -> bool {
        if let Some(existing) = self.reserved_by(station_id) {
            return existing.claimant == claimant && existing.job_id == job_id;
        }
        self.reservations.push(StationReservation {
            station_id,
            claimant,
            job_id,
            task_id,
            reserved_tick: now,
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
