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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gates: Option<super::InterlockView>,
    pub occupants: Vec<(WorkerId, AirlockPassage)>,
    pub queue: Vec<WorkerId>,
}
fn requests(w: &WorkerState, d: &crate::DoorState) -> bool {
    let pos = d.pos;
    w.pather.moving
        && w.pather.step_ticks_left == 0
        && (w.pather.remaining_steps.front() == Some(&pos)
            || d.interlock.is_some_and(|k| {
                k.side_for_bay(w.pos).is_some_and(|side| {
                    w.pather.remaining_steps.front() == Some(&side)
                        && w.pather.remaining_steps.get(1) == Some(&pos)
                })
            }))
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
                gates: self.interlock_state(d),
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
                .filter(|w| requests(w, d))
                .map(|w| w.id)
                .collect();
            d.update_queue(waiting, self.clock.ticks_game);
        }
    }
    /// A contiguous bank admits at most the capacity of its narrowest chamber.
    /// A worker already inside has priority to exit, including across adjacent doors.
    pub(super) fn airlock_blocked_workers(&self) -> HashSet<WorkerId> {
        let mut blocked = HashSet::new();
        let mut pending: Vec<_> = self
            .environment
            .doors
            .iter()
            .filter(|d| d.kind == DoorKind::Airlock)
            .collect();
        while let Some(seed) = pending.pop() {
            let mut bank = vec![seed];
            let mut cursor = 0;
            while cursor < bank.len() {
                let p = bank[cursor].pos;
                pending.retain(|d| {
                    if (d.pos.x - p.x).abs() + (d.pos.y - p.y).abs() == 1 {
                        bank.push(*d);
                        false
                    } else {
                        true
                    }
                });
                cursor += 1;
            }
            let occupants: HashSet<_> = self
                .workers
                .iter()
                .filter(|w| bank.iter().any(|d| d.pos == w.pos))
                .map(|w| w.id)
                .collect();
            let cap = bank
                .iter()
                .map(|d| usize::from(d.max_occupants))
                .min()
                .unwrap();
            let mut queue: Vec<_> = bank
                .iter()
                .flat_map(|d| d.queue.iter().copied())
                .filter(|(_, id)| !occupants.contains(id))
                .collect();
            queue.sort_unstable();
            blocked.extend(
                queue
                    .into_iter()
                    .skip(cap.saturating_sub(occupants.len()))
                    .map(|(_, id)| id),
            );
        }
        self.block_interlocked_passages(&mut blocked);
        blocked
    }

    pub(in crate::world) fn in_airlock(&self, p: GridPos) -> bool {
        self.environment
            .door_at(p)
            .is_some_and(|d| d.kind == DoorKind::Airlock)
    }

    // Cancel the work, not the physical trip through a chamber. Preserve unspent
    // traversal time and the shortest prefix to a non-airlock cell.
    pub(in crate::world) fn stop_or_exit(&mut self, w: usize) {
        let operator = &self.workers[w];
        let egress = self
            .in_airlock(operator.pos)
            .then(|| {
                operator
                    .pather
                    .remaining_steps
                    .iter()
                    .enumerate()
                    .find(|(_, p)| !self.in_airlock(**p))
                    .map(|(i, p)| (i, *p))
            })
            .flatten();
        let fallback = self
            .environment
            .door_at(operator.pos)
            .and_then(|d| d.interlock)
            .and_then(|d| {
                let exit = operator.pather.remaining_steps.front().copied()?;
                let back = d.opposite(exit)?;
                (self.workers.iter().any(|p| p.pos == exit)
                    && !self.workers.iter().any(|p| p.pos == back))
                .then_some(back)
            });
        let residual = operator.gown_transition.is_some()
            && operator.pather.step_ticks_left > 0
            && self.environment.doors.iter().any(|d| {
                d.interlock
                    .is_some_and(|gate| gate.opposite(operator.pos).is_some())
            });
        let current = operator.pos;
        let path = &mut self.workers[w].pather;
        if let Some(back) = fallback {
            path.remaining_steps.clear();
            path.remaining_steps.push_back(back);
            path.destination = Some(back);
            return;
        }
        if egress.is_none() && residual {
            path.remaining_steps.clear();
            path.destination = Some(current);
            return;
        }
        if let Some((n, exit)) = egress {
            path.remaining_steps.truncate(n + 1);
            path.destination = Some(exit);
        } else {
            path.stop_dead();
        }
        self.workers[w].sync_gowning_with_pather();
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
                .filter(|w| requests(w, d))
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
