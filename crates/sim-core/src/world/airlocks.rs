use super::World;
use crate::{DoorId, DoorKind, GridPos, WorkerId, WorkerState};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirlockPassage {
    Cycling { ticks_left: u16 },
    ReadyToExit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirlockView {
    pub door: DoorId,
    pub capacity: u8,
    pub occupants: Vec<(WorkerId, AirlockPassage)>,
    pub queue: Vec<WorkerId>,
}
fn requests(w: &WorkerState, pos: GridPos) -> bool {
    w.pather.moving
        && w.pather.step_ticks_left == 0
        && w.pather.remaining_steps.front() == Some(&pos)
}
impl World {
    #[must_use]
    pub fn airlocks(&self) -> Vec<AirlockView> {
        self.environment
            .doors
            .iter()
            .filter(|d| d.kind == DoorKind::Airlock)
            .map(|d| AirlockView {
                door: d.id,
                capacity: d.max_occupants,
                queue: d.queue.iter().map(|&(_, w)| w).collect(),
                occupants: self
                    .workers
                    .iter()
                    .filter(|w| w.pos == d.pos)
                    .map(|w| {
                        (
                            w.id,
                            if w.pather.step_ticks_left == 0 {
                                AirlockPassage::ReadyToExit
                            } else {
                                AirlockPassage::Cycling {
                                    ticks_left: w.pather.step_ticks_left,
                                }
                            },
                        )
                    })
                    .collect(),
            })
            .collect()
    }
    pub(super) fn refresh_airlocks(&mut self) {
        for d in self
            .environment
            .doors
            .iter_mut()
            .filter(|d| d.kind == DoorKind::Airlock)
        {
            let waiting = self
                .workers
                .iter()
                .filter(|w| requests(w, d.pos))
                .map(|w| w.id)
                .collect();
            d.update_queue(waiting, self.clock.ticks_game);
        }
    }
    /// Use occupancy at the left boundary. Leaving never grants a second admission in the same interval.
    pub(super) fn airlock_blocked_workers(&self) -> HashSet<WorkerId> {
        let mut blocked = HashSet::new();
        for d in self
            .environment
            .doors
            .iter()
            .filter(|d| d.kind == DoorKind::Airlock && !d.queue.is_empty())
        {
            let used = self.workers.iter().filter(|w| w.pos == d.pos).count();
            let vacant = usize::from(d.max_occupants).saturating_sub(used);
            blocked.extend(d.queue.iter().skip(vacant).map(|&(_, w)| w));
        }
        blocked
    }
    pub(in crate::world) fn validate_airlocks(&self) -> Result<(), String> {
        for d in &self.environment.doors {
            let queued: HashSet<_> = d.queue.iter().map(|&(_, w)| w).collect();
            if d.kind != DoorKind::Airlock {
                if !queued.is_empty() {
                    return Err("ordinary door has airlock queue".into());
                }
                continue;
            }
            let waiting: HashSet<_> = self
                .workers
                .iter()
                .filter(|w| requests(w, d.pos))
                .map(|w| w.id)
                .collect();
            if !d.queue.is_sorted()
                || d.queue.iter().any(|(t, _)| *t > self.now_tick())
                || d.max_occupants == 0
                || self.workers.iter().filter(|w| w.pos == d.pos).count()
                    > usize::from(d.max_occupants)
                || queued.len() != d.queue.len()
                || waiting != queued
            {
                return Err(format!("invalid airlock state on {}", d.id));
            }
        }
        Ok(())
    }
}
