use crate::scenario::{GridPos, RoomRect};
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, VecDeque};

/// Fixed 4-neighbor orthogonal traversal order: North, East, South, West.
const CARDINAL_DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Cell traversal cost denoting an impassable cell (mirrors `PathGrid.ImpassableCost`).
pub const IMPASSABLE_COST: u16 = u16::MAX;

#[inline]
fn cell_index(room: RoomRect, pos: GridPos) -> Option<usize> {
    if !room.contains(pos) {
        return None;
    }
    Some((pos.y as usize) * (room.width as usize) + (pos.x as usize))
}

#[inline]
fn index_to_pos(width: u32, idx: usize) -> GridPos {
    let w = width as usize;
    GridPos {
        x: (idx % w) as i32,
        y: (idx / w) as i32,
    }
}

#[inline]
fn manhattan_dist(a: GridPos, b: GridPos) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
struct AStarNode {
    f: u32,
    g: u32,
    dir_rank: u8,
    idx: usize,
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // BinaryHeap is a max-heap: smallest f first, then largest g (tie-break toward goal),
        // then smallest cardinal dir_rank (N, E, S, W), then smallest cell index.
        Reverse(self.f)
            .cmp(&Reverse(other.f))
            .then_with(|| self.g.cmp(&other.g))
            .then_with(|| Reverse(self.dir_rank).cmp(&Reverse(other.dir_rank)))
            .then_with(|| Reverse(self.idx).cmp(&Reverse(other.idx)))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Reusable preallocated A* search workspace using generation counters to avoid
/// per-query heap allocations and full-grid clears (mirrors `Verse.PathFinderJob` buffers).
#[derive(Clone, Debug, Default)]
pub struct SearchWorkspace {
    seen_gen: Vec<u32>,
    closed_gen: Vec<u32>,
    g_cost: Vec<u32>,
    parent: Vec<usize>,
    generation: u32,
    heap: BinaryHeap<AStarNode>,
}

impl SearchWorkspace {
    fn begin_search(&mut self, total_cells: usize) -> u32 {
        if self.seen_gen.len() != total_cells {
            self.seen_gen.resize(total_cells, 0);
            self.closed_gen.resize(total_cells, 0);
            self.g_cost.resize(total_cells, 0);
            self.parent.resize(total_cells, 0);
            self.generation = 1;
        } else if self.generation == u32::MAX {
            self.seen_gen.fill(0);
            self.closed_gen.fill(0);
            self.generation = 1;
        } else {
            self.generation += 1;
        }
        self.heap.clear();
        self.generation
    }
}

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
        let Some(total_cells) = (room.width as usize).checked_mul(room.height as usize) else {
            return Self::default();
        };
        if total_cells == 0 {
            return Self::default();
        }
        let mut cell_cost = vec![1u16; total_cells];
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

    /// Computes a deterministic shortest 4-neighbor orthogonal path from `start` to `goal`
    /// using preallocated `ws` and Manhattan A*.
    pub fn find_path(
        &self,
        ws: &mut SearchWorkspace,
        start: GridPos,
        goal: GridPos,
    ) -> Option<Vec<GridPos>> {
        if !self.can_reach(start, goal) {
            return None;
        }
        let start_idx = cell_index(self.room, start)?;
        let goal_idx = cell_index(self.room, goal)?;
        if start_idx == goal_idx {
            return Some(Vec::new());
        }

        let total_cells = self.cell_cost.len();
        let search_gen = ws.begin_search(total_cells);
        let w = self.room.width as i32;
        let h = self.room.height as i32;
        let w_usize = self.room.width as usize;

        ws.seen_gen[start_idx] = search_gen;
        ws.g_cost[start_idx] = 0;
        ws.parent[start_idx] = start_idx;
        ws.heap.push(AStarNode {
            f: manhattan_dist(start, goal),
            g: 0,
            dir_rank: 0,
            idx: start_idx,
        });

        while let Some(cur) = ws.heap.pop() {
            if ws.closed_gen[cur.idx] == search_gen {
                continue;
            }
            if cur.idx == goal_idx {
                let mut rev_steps = Vec::with_capacity(cur.g as usize);
                let mut cursor = goal_idx;
                while cursor != start_idx {
                    rev_steps.push(index_to_pos(self.room.width, cursor));
                    cursor = ws.parent[cursor];
                }
                rev_steps.reverse();
                return Some(rev_steps);
            }
            ws.closed_gen[cur.idx] = search_gen;

            let cx = (cur.idx % w_usize) as i32;
            let cy = (cur.idx / w_usize) as i32;
            for (dir_idx, &(dx, dy)) in CARDINAL_DIRS.iter().enumerate() {
                let nx = cx + dx;
                let ny = cy + dy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let next_idx = (ny as usize) * w_usize + (nx as usize);
                let step_cost = self.cell_cost[next_idx];
                if step_cost == IMPASSABLE_COST || ws.closed_gen[next_idx] == search_gen {
                    continue;
                }
                let next_g = cur.g.saturating_add(u32::from(step_cost));
                if ws.seen_gen[next_idx] == search_gen && ws.g_cost[next_idx] <= next_g {
                    continue;
                }
                ws.seen_gen[next_idx] = search_gen;
                ws.g_cost[next_idx] = next_g;
                ws.parent[next_idx] = cur.idx;
                let next_pos = GridPos { x: nx, y: ny };
                ws.heap.push(AStarNode {
                    f: next_g.saturating_add(manhattan_dist(next_pos, goal)),
                    g: next_g,
                    dir_rank: dir_idx as u8,
                    idx: next_idx,
                });
            }
        }

        None
    }
}

/// Computes the deterministic shortest 4-neighbor orthogonal path from `start` to `goal`
/// inside `room`, treating all positions in `blocked` as `Impassable`.
///
/// Returns:
/// - `Some(vec![])` when `start == goal` and walkable
/// - `Some(steps)` (excluding `start`, including `goal`) when reachable (`steps.len()` ticks)
/// - `None` if `start` or `goal` is out of bounds/blocked, or no valid path exists
#[must_use]
pub fn find_shortest_path(
    room: RoomRect,
    blocked: &[GridPos],
    start: GridPos,
    goal: GridPos,
) -> Option<Vec<GridPos>> {
    let nav = NavigationGrid::from_blocked(room, blocked);
    let mut ws = SearchWorkspace::default();
    nav.find_path(&mut ws, start, goal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_bfs_len(
        room: RoomRect,
        blocked: &[GridPos],
        start: GridPos,
        goal: GridPos,
    ) -> Option<usize> {
        let total = (room.width as usize) * (room.height as usize);
        let mut blk = vec![false; total];
        for &b in blocked {
            if let Some(i) = cell_index(room, b) {
                blk[i] = true;
            }
        }
        let si = cell_index(room, start)?;
        let gi = cell_index(room, goal)?;
        if blk[si] || blk[gi] {
            return None;
        }
        if si == gi {
            return Some(0);
        }
        let mut dist = vec![usize::MAX; total];
        let mut q = VecDeque::new();
        dist[si] = 0;
        q.push_back(si);
        while let Some(u) = q.pop_front() {
            let p = index_to_pos(room.width, u);
            for (dx, dy) in CARDINAL_DIRS {
                let np = GridPos {
                    x: p.x + dx,
                    y: p.y + dy,
                };
                let Some(v) = cell_index(room, np) else {
                    continue;
                };
                if blk[v] || dist[v] != usize::MAX {
                    continue;
                }
                dist[v] = dist[u] + 1;
                if v == gi {
                    return Some(dist[v]);
                }
                q.push_back(v);
            }
        }
        None
    }

    #[test]
    fn navigation_grid_matches_bfs_reachability_and_optimal_lengths_across_maze() {
        let room = RoomRect {
            width: 32,
            height: 20,
        };
        let mut blocked = Vec::new();
        // Serpentine walls + an enclosed pocket at (29, 2..4)
        for col in (4..28).step_by(4) {
            let gap_top = ((col / 4) % 2) == 0;
            for y in 0..20 {
                if (gap_top && y <= 1) || (!gap_top && y >= 18) {
                    continue;
                }
                blocked.push(GridPos { x: col, y });
            }
        }
        blocked.extend([
            GridPos { x: 29, y: 1 },
            GridPos { x: 29, y: 3 },
            GridPos { x: 28, y: 2 },
            GridPos { x: 30, y: 2 },
        ]);

        let nav = NavigationGrid::from_blocked(room, &blocked);
        let mut ws = SearchWorkspace::default();

        let cases = [
            (GridPos { x: 1, y: 1 }, GridPos { x: 1, y: 1 }),
            (GridPos { x: 1, y: 1 }, GridPos { x: 26, y: 1 }),
            (GridPos { x: 26, y: 18 }, GridPos { x: 2, y: 2 }),
            (GridPos { x: 1, y: 1 }, GridPos { x: 29, y: 2 }), // enclosed pocket
            (GridPos { x: 1, y: 1 }, GridPos { x: 4, y: 5 }),  // blocked cell
        ];
        for (start, goal) in cases {
            let expected_len = reference_bfs_len(room, &blocked, start, goal);
            assert_eq!(nav.can_reach(start, goal), expected_len.is_some());
            let path = nav.find_path(&mut ws, start, goal);
            assert_eq!(path.as_ref().map(Vec::len), expected_len);
            if let Some(steps) = path {
                let mut prev = start;
                for s in steps {
                    assert!(nav.is_walkable(s));
                    assert_eq!(manhattan_dist(prev, s), 1);
                    prev = s;
                }
                assert_eq!(prev, goal);
            }
        }
    }
}
