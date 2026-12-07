use crate::scenario::{GridPos, RoomRect};
use std::collections::VecDeque;

/// Fixed 4-neighbor orthogonal traversal order: North, East, South, West.
const CARDINAL_DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn cell_index(room: RoomRect, pos: GridPos) -> Option<usize> {
    if !room.contains(pos) {
        return None;
    }
    let x = pos.x as usize;
    let y = pos.y as usize;
    Some(y * (room.width as usize) + x)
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
    let start_idx = cell_index(room, start)?;
    let goal_idx = cell_index(room, goal)?;

    let total_cells = (room.width as usize).checked_mul(room.height as usize)?;
    let mut is_blocked = vec![false; total_cells];
    for &b in blocked {
        if let Some(idx) = cell_index(room, b) {
            is_blocked[idx] = true;
        }
    }

    if is_blocked[start_idx] || is_blocked[goal_idx] {
        return None;
    }
    if start_idx == goal_idx {
        return Some(Vec::new());
    }

    let mut visited = vec![false; total_cells];
    let mut parent: Vec<Option<usize>> = vec![None; total_cells];
    let mut pos_by_idx = vec![GridPos { x: 0, y: 0 }; total_cells];
    for y in 0..room.height {
        for x in 0..room.width {
            let idx = (y as usize) * (room.width as usize) + (x as usize);
            pos_by_idx[idx] = GridPos {
                x: x as i32,
                y: y as i32,
            };
        }
    }

    let mut queue = VecDeque::new();
    visited[start_idx] = true;
    queue.push_back(start_idx);

    while let Some(cur_idx) = queue.pop_front() {
        let cur = pos_by_idx[cur_idx];
        for (dx, dy) in CARDINAL_DIRS {
            let next = GridPos {
                x: cur.x + dx,
                y: cur.y + dy,
            };
            let Some(next_idx) = cell_index(room, next) else {
                continue;
            };
            if is_blocked[next_idx] || visited[next_idx] {
                continue;
            }
            visited[next_idx] = true;
            parent[next_idx] = Some(cur_idx);
            if next_idx == goal_idx {
                let mut rev_steps = Vec::new();
                let mut cursor = goal_idx;
                while cursor != start_idx {
                    rev_steps.push(pos_by_idx[cursor]);
                    cursor = parent[cursor]?;
                }
                rev_steps.reverse();
                return Some(rev_steps);
            }
            queue.push_back(next_idx);
        }
    }

    None
}
