mod astar;
mod grid;

pub use astar::{SearchWorkspace, find_shortest_path};
pub use grid::NavigationGrid;

use crate::scenario::{GridPos, RoomRect};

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
