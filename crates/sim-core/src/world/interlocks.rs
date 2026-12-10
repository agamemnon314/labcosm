use super::World;
use crate::{DoorState, GridPos, WorkerId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GatePhase {
    Idle,
    Approaching,
    Entering,
    Dwelling,
    Exiting,
    ExitBlocked,
    NoSupply,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterlockView {
    pub side_a: GridPos,
    pub side_b: GridPos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay_a: Option<GridPos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay_b: Option<GridPos>,
    pub occupant: Option<WorkerId>,
    pub queue_len: usize,
    pub first_waiter: Option<WorkerId>,
    pub phase: GatePhase,
    pub open_side: Option<GridPos>,
    pub worker: Option<WorkerId>,
}
impl World {
    pub(in crate::world) fn interlock_state(&self, d: &DoorState) -> Option<InterlockView> {
        let def = d.interlock?;
        let occupant = self.workers.iter().find(|w| w.pos == d.pos);
        let next = occupant.or_else(|| self.workers.get(self.worker_idx(d.queue.first()?.1)?));
        let (phase, side) = if def.supply.is_some_and(|id| {
            self.station_idx(id)
                .is_none_or(|i| self.stations[i].supply_interrupted)
        }) {
            (GatePhase::NoSupply, None)
        } else if let Some(w) = occupant {
            if w.pather.step_ticks_left > 0 {
                (GatePhase::Dwelling, None)
            } else if let Some(exit) = w.pather.remaining_steps.front().copied()
                && def.opposite(exit).is_some()
                && !self
                    .workers
                    .iter()
                    .any(|other| other.id != w.id && other.pos == exit)
            {
                (GatePhase::Exiting, Some(exit))
            } else {
                (GatePhase::ExitBlocked, None)
            }
        } else if let Some(w) = next
            && def.opposite(w.pos).is_some()
            && w.pather.remaining_steps.get(1).copied() == def.opposite(w.pos)
        {
            (GatePhase::Entering, Some(w.pos))
        } else if let Some(w) = next
            && def
                .side_for_bay(w.pos)
                .is_some_and(|side| w.pather.remaining_steps.front() == Some(&side))
        {
            (GatePhase::Approaching, None)
        } else {
            (GatePhase::Idle, None)
        };
        Some(InterlockView {
            side_a: def.side_a,
            side_b: def.side_b,
            bay_a: def.bay_a,
            bay_b: def.bay_b,
            occupant: occupant.map(|w| w.id),
            queue_len: d.queue.len(),
            first_waiter: d.queue.first().map(|(_, id)| *id),
            phase,
            open_side: side,
            worker: next.map(|w| w.id),
        })
    }
    pub(in crate::world) fn block_interlocked_passages(&self, blocked: &mut HashSet<WorkerId>) {
        for d in &self.environment.doors {
            let Some(state) = self.interlock_state(d) else {
                continue;
            };
            let gate = d.interlock.expect("projected interlock");
            for w in &self.workers {
                let Some(target) = w.pather.remaining_steps.front().copied() else {
                    continue;
                };
                if gate.opposite(target).is_none() || w.pos == d.pos || state.worker == Some(w.id) {
                    continue;
                }
                let reserved_for_exit = state.occupant.is_some()
                    && state
                        .worker
                        .and_then(|id| self.worker_idx(id))
                        .is_some_and(|idx| {
                            self.workers[idx].pather.remaining_steps.front() == Some(&target)
                        })
                    || state.phase == GatePhase::Entering
                        && state.open_side.and_then(|s| gate.opposite(s)) == Some(target);
                let reserved_for_queue = d.queue.iter().any(|(_, id)| {
                    self.worker_idx(*id).is_some_and(|idx| {
                        let wk = &self.workers[idx];
                        gate.side_for_bay(wk.pos) == Some(target)
                            || wk
                                .pather
                                .remaining_steps
                                .front()
                                .and_then(|&p| gate.side_for_bay(p))
                                == Some(target)
                    })
                });
                if reserved_for_exit || reserved_for_queue {
                    blocked.insert(w.id);
                }
            }
            for &(_, w) in &d.queue {
                if !matches!(state.phase, GatePhase::Entering | GatePhase::Approaching)
                    || state.worker != Some(w)
                {
                    blocked.insert(w);
                }
            }
            if matches!(state.phase, GatePhase::ExitBlocked | GatePhase::NoSupply)
                && let Some(w) = state.worker
            {
                blocked.insert(w);
            }
        }
    }
}

impl World {
    /// Move a queued person one real grid step aside to clear an opposite exit.
    /// The return to their threshold stays in the path and the queue keeps the original ticket.
    pub(in crate::world) fn route_to_passing_bays(&mut self, blocked: &mut HashSet<WorkerId>) {
        let mut detours = Vec::new();
        for door in &self.environment.doors {
            let Some(def) = door.interlock else { continue };
            let Some(state) = self.interlock_state(door) else {
                continue;
            };
            let landing = match state.phase {
                GatePhase::Entering => state.open_side.and_then(|s| def.opposite(s)),
                GatePhase::Dwelling | GatePhase::ExitBlocked => state
                    .worker
                    .and_then(|id| self.worker_idx(id))
                    .and_then(|i| self.workers[i].pather.remaining_steps.front().copied()),
                _ => None,
            };
            let Some(side) = landing else { continue };
            let Some(bay) = def.bay(side) else { continue };
            if !self.nav.is_walkable(bay) {
                continue;
            }
            for w in self.workers.iter().filter(|w| {
                w.pos == side
                    && w.pather.remaining_steps.front() == Some(&door.pos)
                    && blocked.contains(&w.id)
            }) {
                detours.push((w.id, side, bay, door.pos));
            }
        }
        for (_, side, _, door_pos) in &detours {
            for w in &self.workers {
                if w.pos != *door_pos && w.pather.remaining_steps.front() == Some(side) {
                    blocked.insert(w.id);
                }
            }
        }
        for (id, side, bay, _) in detours {
            let i = self.worker_idx(id).expect("queued worker");
            let path = &mut self.workers[i].pather.remaining_steps;
            path.push_front(side);
            path.push_front(bay);
            blocked.remove(&id);
        }
    }
}

impl World {
    pub(super) fn complete_gate_layout(&mut self) -> Result<(), String> {
        for i in 0..self.environment.doors.len() {
            let d = &self.environment.doors[i];
            let Some(mut def) = d.interlock else { continue };
            let entry = [def.side_a, def.side_b];
            let around = |p: GridPos| {
                [(1, 0), (0, 1), (-1, 0), (0, -1)]
                    .into_iter()
                    .filter_map(move |(x, y)| {
                        Some(GridPos {
                            x: p.x.checked_add(x)?,
                            y: p.y.checked_add(y)?,
                        })
                    })
            };
            if d.kind != crate::DoorKind::Airlock
                || d.max_occupants != 1
                || entry[0] == entry[1]
                || entry
                    .iter()
                    .any(|s| !around(d.pos).any(|p| p == *s) || !self.nav.is_walkable(*s))
                || around(d.pos).any(|p| self.nav.is_walkable(p) && !entry.contains(&p))
                || def.supply.is_some_and(|s| self.station_idx(s).is_none())
            {
                return Err(format!("invalid gate faces or supply on {}", d.id));
            }
            let preferred =
                |side, other, explicit: Option<GridPos>| -> Result<Option<GridPos>, String> {
                    let valid = |p| {
                        p != d.pos
                            && p != other
                            && self.nav.is_walkable(p)
                            && self.environment.door_at(p).is_none()
                    };
                    if let Some(bay) = explicit {
                        if !around(side).any(|p| p == bay) || !valid(bay) {
                            return Err(format!("invalid passing bay on {}", d.id));
                        }
                        return Ok(Some(bay));
                    }
                    Ok(around(side)
                        .filter(|p| valid(*p))
                        .min_by_key(|p| (p.y, p.x)))
                };
            def.bay_a = preferred(def.side_a, def.side_b, def.bay_a)?;
            def.bay_b = preferred(def.side_b, def.side_a, def.bay_b)?;
            self.environment.doors[i].interlock = Some(def);
        }
        Ok(())
    }
}
