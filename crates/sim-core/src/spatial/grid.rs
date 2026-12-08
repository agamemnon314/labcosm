use super::{CARDINAL_DIRS, cell_index};
use crate::scenario::{GridPos, RoomRect};
use std::collections::VecDeque;

/// Cell traversal cost denoting an impassable cell (mirrors `PathGrid.ImpassableCost`).
pub const IMPASSABLE_COST: u16 = u16::MAX;

/// Persistent 1D navigation cost grid + 4-neighbor connected component index
/// (mirrors `Verse.AI.PathGrid` + `Verse.Reachability` O(1) region/district check).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationGrid {
    room: RoomRect,
    cell_cost: Vec<u16>,
    component_id: Vec<u32>,
}

impl Default for NavigationGrid {
    fn default() -> Self {
        Self {
            room: RoomRect {
                width: 0,
                height: 0,
            },
            cell_cost: Vec::new(),
            component_id: Vec::new(),
        }
    }
}

impl NavigationGrid {
    /// Builds a `NavigationGrid` from `room` and impassable `blocked` cells, computing
    /// 4-neighbor connected components in a single linear pass for O(1) `can_reach`.
    #[must_use]
    pub fn from_blocked(room: RoomRect, blocked: &[GridPos]) -> Self {
        Self::from_blocked_and_costs(room, blocked, &[])
    }

    /// Builds a weighted `NavigationGrid` applying custom `extra_costs` (e.g. door/airlock
    /// traversal ticks) to non-blocked walkable cells (`RimWorld.PathGrid` analog).
    #[must_use]
    pub fn from_blocked_and_costs(
        room: RoomRect,
        blocked: &[GridPos],
        extra_costs: &[(GridPos, u16)],
    ) -> Self {
        let Some(total_cells) = (room.width as usize).checked_mul(room.height as usize) else {
            return Self::default();
        };
        if total_cells == 0 {
            return Self::default();
        }
        let mut cell_cost = vec![1u16; total_cells];
        for &(pos, cost) in extra_costs {
            if let Some(idx) = cell_index(room, pos) {
                cell_cost[idx] = cost.clamp(1, IMPASSABLE_COST - 1);
            }
        }
        for &b in blocked {
            if let Some(idx) = cell_index(room, b) {
                cell_cost[idx] = IMPASSABLE_COST;
            }
        }

        let mut component_id = vec![0u32; total_cells];
        let mut queue = VecDeque::new();
        let mut next_comp = 1u32;
        let w = room.width as i32;
        let h = room.height as i32;

        for start_idx in 0..total_cells {
            if cell_cost[start_idx] == IMPASSABLE_COST || component_id[start_idx] != 0 {
                continue;
            }
            let comp = next_comp;
            next_comp = next_comp.saturating_add(1);
            component_id[start_idx] = comp;
            queue.push_back(start_idx);

            while let Some(cur_idx) = queue.pop_front() {
                let cx = (cur_idx % (room.width as usize)) as i32;
                let cy = (cur_idx / (room.width as usize)) as i32;
                for (dx, dy) in CARDINAL_DIRS {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let n_idx = (ny as usize) * (room.width as usize) + (nx as usize);
                    if cell_cost[n_idx] != IMPASSABLE_COST && component_id[n_idx] == 0 {
                        component_id[n_idx] = comp;
                        queue.push_back(n_idx);
                    }
                }
            }
        }

        Self {
            room,
            cell_cost,
            component_id,
        }
    }

    #[must_use]
    pub fn room(&self) -> RoomRect {
        self.room
    }

    #[must_use]
    pub fn is_walkable(&self, pos: GridPos) -> bool {
        cell_index(self.room, pos)
            .is_some_and(|idx| self.cell_cost.get(idx).copied() != Some(IMPASSABLE_COST))
    }

    #[must_use]
    pub fn cost_at(&self, pos: GridPos) -> u16 {
        cell_index(self.room, pos)
            .and_then(|idx| self.cell_cost.get(idx).copied())
            .unwrap_or(IMPASSABLE_COST)
    }

    #[must_use]
    pub fn path_ticks(&self, steps: &[GridPos]) -> u64 {
        steps
            .iter()
            .map(|&p| u64::from(self.cost_at(p).max(1)))
            .sum()
    }

    /// O(1) reachability check via connected component equality (`Reachability.CanReach` analog).
    #[must_use]
    pub fn can_reach(&self, start: GridPos, goal: GridPos) -> bool {
        let Some(si) = cell_index(self.room, start) else {
            return false;
        };
        let Some(gi) = cell_index(self.room, goal) else {
            return false;
        };
        let ca = self.component_id.get(si).copied().unwrap_or(0);
        let cb = self.component_id.get(gi).copied().unwrap_or(0);
        ca != 0 && ca == cb
    }

    pub(super) fn cell_cost(&self, idx: usize) -> u16 {
        self.cell_cost[idx]
    }

    pub(super) fn total_cells(&self) -> usize {
        self.cell_cost.len()
    }
}
