use crate::ids::StationId;
use crate::lab::{StationCleanliness, StationState};
use crate::scenario::StationKind;
use crate::spatial::{GridPos, MapDef, RoomDef, TileKind};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// PD room effects are model parameters, not a reconstruction of RimWorld's
/// room stats. Speed is neutral until a scenario explicitly calibrates it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RoomTuning {
    pub dedicated_speed_permille: u32,
    pub contaminated_speed_permille: u32,
    pub dirty_station_penalty: u16,
    pub mixed_use_penalty: u16,
}

impl Default for RoomTuning {
    fn default() -> Self {
        Self {
            dedicated_speed_permille: 1000,
            contaminated_speed_permille: 1000,
            dirty_station_penalty: 35,
            mixed_use_penalty: 60,
        }
    }
}

impl RoomTuning {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=10_000).contains(&self.dedicated_speed_permille)
            || !(1..=10_000).contains(&self.contaminated_speed_permille)
        {
            return Err("room speed permille must be in 1..=10000".into());
        }
        Ok(())
    }
}

/// Four-connected enclosed floors with independently defined PD room roles.
/// This is a full-map flood fill, not RimWorld's incremental region graph.
pub fn recompute_enclosed_rooms(
    map: &mut MapDef,
    stations: &BTreeMap<StationId, StationState>,
    custom_room_names: &BTreeMap<GridPos, String>,
    tuning: &RoomTuning,
) {
    let w = map.width as usize;
    let h = map.height as usize;
    if w == 0 || h == 0 || map.tiles.len() != w * h {
        return;
    }

    let old_rooms = std::mem::take(&mut map.rooms);
    let old_room_tiles: Vec<BTreeSet<GridPos>> = old_rooms
        .iter()
        .map(|r| {
            if !r.cells.is_empty() {
                r.cells.iter().copied().collect()
            } else {
                let mut set = BTreeSet::new();
                for ry in r.y..r.y.saturating_add(r.height) {
                    for rx in r.x..r.x.saturating_add(r.width) {
                        set.insert(GridPos::new(rx, ry));
                    }
                }
                set
            }
        })
        .collect();

    let mut visited = vec![false; w * h];
    let mut components: Vec<Vec<GridPos>> = Vec::new();
    const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

    for y in 0..map.height {
        for x in 0..map.width {
            let idx = (y as usize) * w + (x as usize);
            if visited[idx] || map.tiles[idx] != TileKind::Floor {
                continue;
            }
            visited[idx] = true;
            let mut queue = VecDeque::new();
            let start = GridPos::new(x, y);
            queue.push_back(start);

            let mut cells = Vec::new();
            let mut enclosed = true;

            while let Some(cur) = queue.pop_front() {
                cells.push(cur);
                if cur.x == 0 || cur.y == 0 || cur.x + 1 == map.width || cur.y + 1 == map.height {
                    enclosed = false;
                }
                for (dx, dy) in DIRS {
                    let nx = cur.x as i32 + dx;
                    let ny = cur.y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= map.width as i32 || ny >= map.height as i32 {
                        enclosed = false;
                        continue;
                    }
                    let np = GridPos::new(nx as u16, ny as u16);
                    let nidx = (np.y as usize) * w + (np.x as usize);
                    match map.tiles[nidx] {
                        TileKind::Floor => {
                            if !visited[nidx] {
                                visited[nidx] = true;
                                queue.push_back(np);
                            }
                        }
                        TileKind::Outdoor => {
                            // Direct contact with Outdoor without Wall/Door leaves room unenclosed.
                            enclosed = false;
                        }
                        TileKind::Wall | TileKind::Door => {}
                    }
                }
            }

            if enclosed && !cells.is_empty() {
                cells.sort();
                components.push(cells);
            }
        }
    }

    let mut used_old = vec![false; old_rooms.len()];
    let mut next_auto_idx = 1usize;
    let mut used_ids: BTreeSet<String> = old_rooms.iter().map(|r| r.room_id.clone()).collect();
    let mut new_rooms = Vec::with_capacity(components.len());

    for cells in components {
        let cell_set: BTreeSet<GridPos> = cells.iter().copied().collect();

        // Find stations inside this enclosed room
        let room_stations: Vec<&StationState> = stations
            .values()
            .filter(|st| {
                st.footprint.iter().any(|p| cell_set.contains(p))
                    || (st.kind == StationKind::Timeclock && cell_set.contains(&st.entry_pos))
            })
            .collect();

        let (role_kind, default_role_name, cleanliness_score, work_speed_permille) = classify_room(
            &cells,
            &room_stations,
            &map.tiles,
            map.width,
            map.height,
            tuning,
        );

        // Match best overlapping old room to retain stable IDs where possible
        let mut best_old: Option<(usize, usize)> = None;
        for (oi, oset) in old_room_tiles.iter().enumerate() {
            if used_old[oi] {
                continue;
            }
            let overlap = cell_set.intersection(oset).count();
            if overlap > 0
                && best_old
                    .map(|(_, best_cov)| overlap > best_cov)
                    .unwrap_or(true)
            {
                best_old = Some((oi, overlap));
            }
        }

        let mut custom_name: Option<String> =
            cells.iter().find_map(|p| custom_room_names.get(p).cloned());

        let (room_id, name_zh) = if let Some((oi, _)) = best_old {
            used_old[oi] = true;
            let old_r = &old_rooms[oi];
            if custom_name.is_none()
                && (old_r.role_kind.as_deref() == Some(role_kind) || old_r.role_kind.is_none())
                && role_kind != "unassigned_room"
            {
                custom_name = Some(old_r.name_zh.clone());
            }
            (
                old_r.room_id.clone(),
                custom_name.unwrap_or_else(|| default_role_name.to_string()),
            )
        } else {
            while used_ids.contains(&format!("room-auto-{next_auto_idx}")) {
                next_auto_idx += 1;
            }
            let rid = format!("room-auto-{next_auto_idx}");
            used_ids.insert(rid.clone());
            next_auto_idx += 1;
            (
                rid,
                custom_name.unwrap_or_else(|| default_role_name.to_string()),
            )
        };

        let mut min_x = u16::MAX;
        let mut max_x = 0u16;
        let mut min_y = u16::MAX;
        let mut max_y = 0u16;
        for &p in &cells {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }

        new_rooms.push(RoomDef {
            room_id,
            name_zh,
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
            role_kind: Some(role_kind.to_string()),
            cleanliness_score: Some(cleanliness_score),
            work_speed_permille: Some(work_speed_permille),
            tile_count: Some(cells.len() as u32),
            cells,
        });
    }

    map.rooms = new_rooms;
}

fn classify_room(
    cells: &[GridPos],
    room_stations: &[&StationState],
    tiles: &[TileKind],
    width: u16,
    height: u16,
    tuning: &RoomTuning,
) -> (&'static str, &'static str, i32, u32) {
    let has_processing = room_stations.iter().any(|s| s.kind.is_processing());
    let has_messy_facility = room_stations
        .iter()
        .any(|s| matches!(s.kind, StationKind::Restroom | StationKind::Cafeteria));
    let dirty_count = room_stations
        .iter()
        .filter(|s| s.kind.is_processing() && !matches!(s.cleanliness, StationCleanliness::Clean))
        .count() as i32;

    if has_processing && has_messy_facility {
        let clean = -(i32::from(tuning.mixed_use_penalty))
            - dirty_count * i32::from(tuning.dirty_station_penalty);
        return (
            "contaminated_lab",
            "混用污染实验室",
            clean,
            tuning.contaminated_speed_permille,
        );
    }

    let has = |k: StationKind| room_stations.iter().any(|s| s.kind == k);
    let (role, label, base_clean, dedicated_lab) = if has(StationKind::Chromatography)
        || has(StationKind::Tff)
    {
        ("purification_lab", "纯化与超滤室", 15, true)
    } else if has(StationKind::Analytics) {
        ("analytics_lab", "质控分析室", 15, true)
    } else if has(StationKind::BufferPrep) || has(StationKind::Prep) || has(StationKind::Centrifuge)
    {
        ("prep_lab", "样品与配液室", 15, true)
    } else if has(StationKind::Storage) || has(StationKind::Archive) {
        ("cold_storage", "冷链仓储与留样间", 10, false)
    } else if has(StationKind::ToolDock) {
        ("cleaning_room", "洗消维护间", 5, false)
    } else if has(StationKind::Cafeteria) {
        ("cafeteria_room", "员工餐厅", 0, false)
    } else if has(StationKind::Lounge) {
        ("lounge_room", "咖啡休息室", 5, false)
    } else if has(StationKind::Restroom) {
        ("restroom", "卫生间", -10, false)
    } else if has(StationKind::Timeclock) {
        ("lobby_room", "门厅考勤大厅", 5, false)
    } else {
        // Count adjacent doors to distinguish corridor from empty room
        let mut adjacent_doors = BTreeSet::new();
        for &c in cells {
            for (dx, dy) in [(0i32, -1i32), (1, 0), (0, 1), (-1, 0)] {
                let nx = c.x as i32 + dx;
                let ny = c.y as i32 + dy;
                if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                    let np = GridPos::new(nx as u16, ny as u16);
                    let idx = (np.y as usize) * (width as usize) + (np.x as usize);
                    if tiles[idx] == TileKind::Door {
                        adjacent_doors.insert(np);
                    }
                }
            }
        }
        if adjacent_doors.len() >= 3 {
            ("corridor", "洁净走廊", 5, false)
        } else {
            ("unassigned_room", "待分配洁净间", 10, false)
        }
    };

    let cleanliness = base_clean - dirty_count * i32::from(tuning.dirty_station_penalty);
    let speed = if has_processing && cleanliness < 0 {
        tuning.contaminated_speed_permille
    } else if dedicated_lab && cleanliness >= 0 {
        tuning.dedicated_speed_permille
    } else {
        1000
    };
    (role, label, cleanliness, speed)
}

pub fn room_for_station<'a>(map: &'a MapDef, st: &StationState) -> Option<&'a RoomDef> {
    map.rooms.iter().find(|r| {
        if !r.cells.is_empty() {
            st.footprint.iter().any(|p| r.cells.contains(p)) || r.cells.contains(&st.entry_pos)
        } else {
            st.footprint.iter().any(|p| {
                p.x >= r.x
                    && p.x < r.x.saturating_add(r.width)
                    && p.y >= r.y
                    && p.y < r.y.saturating_add(r.height)
            })
        }
    })
}

pub fn room_at_pos(map: &MapDef, pos: GridPos) -> Option<&RoomDef> {
    map.rooms.iter().find(|r| {
        if !r.cells.is_empty() {
            r.cells.contains(&pos)
        } else {
            pos.x >= r.x
                && pos.x < r.x.saturating_add(r.width)
                && pos.y >= r.y
                && pos.y < r.y.saturating_add(r.height)
        }
    })
}
