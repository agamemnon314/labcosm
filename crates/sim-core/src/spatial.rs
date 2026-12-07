use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GridPos {
    pub x: u16,
    pub y: u16,
}

impl GridPos {
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileKind {
    Floor,
    Wall,
    Door,
    Outdoor,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    South,
    North,
    East,
    West,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RoomDef {
    pub room_id: String,
    pub name_zh: String,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanliness_score: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_speed_permille: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<GridPos>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapDef {
    pub width: u16,
    pub height: u16,
    /// Row-major `height * width` tiles.
    pub tiles: Vec<TileKind>,
    pub rooms: Vec<RoomDef>,
}

/// Deterministic movement segment tracked for both DES step scheduling and UI interpolation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerMotion {
    /// A new walk or route revision uses a fresh deterministic event sequence.
    /// Path indices alone can repeat after construction or another movement toil.
    pub generation: u64,
    /// The authoritative driver action that owns this movement.
    pub toil_index: usize,
    pub path: Vec<GridPos>,
    /// Index of the tile the worker is currently moving INTO (`1..path.len()`).
    pub path_index: usize,
    pub from: GridPos,
    pub to: GridPos,
    pub starts_at_ms: SimTime,
    pub arrives_at_ms: SimTime,
}

/// Walkability grid combining map tiles and station footprints.
#[derive(Clone, Debug)]
pub struct GridMap {
    width: u16,
    height: u16,
    walkable: Vec<bool>,
}

impl GridMap {
    pub fn build(map: &MapDef, footprints: &[GridPos]) -> Result<Self, String> {
        if map.width == 0 || map.height == 0 {
            return Err("map dimensions must be > 0".into());
        }
        let expected = (map.width as usize) * (map.height as usize);
        if map.tiles.len() != expected {
            return Err(format!(
                "map tile count {} does not match {}x{} ({})",
                map.tiles.len(),
                map.width,
                map.height,
                expected
            ));
        }

        let mut walkable: Vec<bool> = map
            .tiles
            .iter()
            .map(|t| matches!(t, TileKind::Floor | TileKind::Door | TileKind::Outdoor))
            .collect();

        for pos in footprints {
            if pos.x >= map.width || pos.y >= map.height {
                return Err(format!(
                    "station footprint ({}, {}) out of bounds {}x{}",
                    pos.x, pos.y, map.width, map.height
                ));
            }
            let idx = (pos.y as usize) * (map.width as usize) + (pos.x as usize);
            walkable[idx] = false;
        }

        Ok(Self {
            width: map.width,
            height: map.height,
            walkable,
        })
    }

    pub fn in_bounds(&self, pos: GridPos) -> bool {
        pos.x < self.width && pos.y < self.height
    }

    pub fn is_walkable(&self, pos: GridPos) -> bool {
        if !self.in_bounds(pos) {
            return false;
        }
        let idx = (pos.y as usize) * (self.width as usize) + (pos.x as usize);
        self.walkable[idx]
    }

    /// Deterministic 4-neighbor BFS using fixed neighbor order `[North, East, South, West]`.
    pub fn find_path(&self, start: GridPos, goal: GridPos) -> Option<Vec<GridPos>> {
        if !self.is_walkable(start) || !self.is_walkable(goal) {
            return None;
        }
        if start == goal {
            return Some(vec![start]);
        }

        let total = (self.width as usize) * (self.height as usize);
        let to_idx = |p: GridPos| (p.y as usize) * (self.width as usize) + (p.x as usize);
        let start_idx = to_idx(start);
        let goal_idx = to_idx(goal);

        let mut visited = vec![false; total];
        let mut parent = vec![u32::MAX; total];
        let mut queue = VecDeque::new();

        visited[start_idx] = true;
        queue.push_back(start);

        const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

        while let Some(cur) = queue.pop_front() {
            let cur_idx = to_idx(cur);
            if cur_idx == goal_idx {
                let mut rev = Vec::new();
                let mut walk = goal_idx;
                while walk != start_idx {
                    let x = (walk % (self.width as usize)) as u16;
                    let y = (walk / (self.width as usize)) as u16;
                    rev.push(GridPos::new(x, y));
                    let p = parent[walk];
                    if p == u32::MAX {
                        return None;
                    }
                    walk = p as usize;
                }
                rev.push(start);
                rev.reverse();
                return Some(rev);
            }

            for (dx, dy) in DIRS {
                let nx = cur.x as i32 + dx;
                let ny = cur.y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= self.width as i32 || ny >= self.height as i32 {
                    continue;
                }
                let np = GridPos::new(nx as u16, ny as u16);
                let nidx = to_idx(np);
                if !visited[nidx] && self.walkable[nidx] {
                    visited[nidx] = true;
                    parent[nidx] = cur_idx as u32;
                    queue.push_back(np);
                }
            }
        }

        None
    }

    pub fn tile_distance(&self, start: GridPos, goal: GridPos) -> Option<u32> {
        self.find_path(start, goal)
            .map(|p| p.len().saturating_sub(1) as u32)
    }

    /// Single-source deterministic 4-neighbor BFS distance table to all walkable tiles.
    pub fn distances_from(&self, start: GridPos) -> Vec<u32> {
        let total = (self.width as usize) * (self.height as usize);
        let mut dist = vec![u32::MAX; total];
        if !self.is_walkable(start) {
            return dist;
        }
        let to_idx = |p: GridPos| (p.y as usize) * (self.width as usize) + (p.x as usize);
        let start_idx = to_idx(start);
        dist[start_idx] = 0;
        let mut queue = VecDeque::new();
        queue.push_back(start);

        const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        while let Some(cur) = queue.pop_front() {
            let d = dist[to_idx(cur)];
            for (dx, dy) in DIRS {
                let nx = cur.x as i32 + dx;
                let ny = cur.y as i32 + dy;
                if nx < 0 || ny < 0 || nx >= self.width as i32 || ny >= self.height as i32 {
                    continue;
                }
                let np = GridPos::new(nx as u16, ny as u16);
                let nidx = to_idx(np);
                if dist[nidx] == u32::MAX && self.walkable[nidx] {
                    dist[nidx] = d + 1;
                    queue.push_back(np);
                }
            }
        }
        dist
    }

    #[inline]
    pub fn lookup_distance(&self, dist_table: &[u32], goal: GridPos) -> Option<u32> {
        if !self.in_bounds(goal) {
            return None;
        }
        let d = dist_table[(goal.y as usize) * (self.width as usize) + (goal.x as usize)];
        if d == u32::MAX { None } else { Some(d) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bfs_avoids_walls_and_footprints_deterministically() {
        let map = MapDef {
            width: 5,
            height: 3,
            tiles: vec![
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Wall,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Wall,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Floor,
                TileKind::Door,
                TileKind::Floor,
                TileKind::Floor,
            ],
            rooms: vec![],
        };
        let grid = GridMap::build(&map, &[GridPos::new(1, 0)]).unwrap();
        let path = grid
            .find_path(GridPos::new(0, 0), GridPos::new(4, 0))
            .unwrap();
        assert!(!path.contains(&GridPos::new(1, 0)));
        assert!(!path.contains(&GridPos::new(2, 0)));
        assert!(!path.contains(&GridPos::new(2, 1)));
        assert!(path.contains(&GridPos::new(2, 2)));
        assert_eq!(path.len(), 9); // 8 edges
    }
}
