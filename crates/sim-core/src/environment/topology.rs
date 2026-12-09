use super::{DoorDef, DoorState, EnvironmentState, RoomState, RoomZoneDef};
use crate::catalog::RoomZoneKind;
use crate::ids::RoomId;
use crate::scenario::{GridPos, RoomRect};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvTopologyError {
    DuplicateSeedInSameRoom {
        first: RoomId,
        second: RoomId,
        pos: GridPos,
    },
}

/// Flood-fills enclosed interior cells delimited by `obstacles` and `doors`,
/// mirroring `Verse.RegionAndRoomUpdater.RebuildAllRegionsAndRooms`.
pub fn build_environment(
    bounds: RoomRect,
    obstacles: &[GridPos],
    doors: &[DoorDef],
    room_zones: &[RoomZoneDef],
) -> Result<EnvironmentState, EnvTopologyError> {
    if doors.is_empty() && room_zones.is_empty() {
        return Ok(EnvironmentState::default());
    }
    let wall_set: HashSet<GridPos> = obstacles.iter().copied().collect();
    let door_set: HashSet<GridPos> = doors.iter().map(|d| d.pos).collect();
    let components = flood_fill_components(bounds, &wall_set, &door_set);
    let rooms = assign_rooms_to_components(components, room_zones)?;

    let door_states = doors
        .iter()
        .map(|d| DoorState {
            interlock: d.interlock,
            max_occupants: d.max_occupants,
            queue: vec![],
            id: d.id,
            name: if d.name.is_empty() {
                d.kind.label_cn().to_owned()
            } else {
                d.name.clone()
            },
            pos: d.pos,
            kind: d.kind,
            traversal_ticks: d.effective_traversal_ticks(),
            open_until_tick: None,
        })
        .collect();

    Ok(EnvironmentState {
        doors: door_states,
        rooms,
    })
}

fn flood_fill_components(
    bounds: RoomRect,
    wall_set: &HashSet<GridPos>,
    door_set: &HashSet<GridPos>,
) -> Vec<Vec<GridPos>> {
    let w = bounds.width as i32;
    let h = bounds.height as i32;
    let mut visited = HashSet::new();
    let mut components = Vec::new();
    let mut queue = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let start = GridPos { x, y };
            if wall_set.contains(&start) || door_set.contains(&start) || visited.contains(&start) {
                continue;
            }
            visited.insert(start);
            queue.push_back(start);
            let mut cells = Vec::new();
            while let Some(cur) = queue.pop_front() {
                cells.push(cur);
                for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let nxt = GridPos {
                        x: cur.x + dx,
                        y: cur.y + dy,
                    };
                    if bounds.contains(nxt)
                        && !wall_set.contains(&nxt)
                        && !door_set.contains(&nxt)
                        && visited.insert(nxt)
                    {
                        queue.push_back(nxt);
                    }
                }
            }
            cells.sort_by_key(|c| (c.y, c.x));
            components.push(cells);
        }
    }
    components
}

fn assign_rooms_to_components(
    components: Vec<Vec<GridPos>>,
    room_zones: &[RoomZoneDef],
) -> Result<Vec<RoomState>, EnvTopologyError> {
    let mut next_auto_id = room_zones.iter().map(|z| z.id.0).max().unwrap_or(0) + 1;
    let mut rooms = Vec::with_capacity(components.len());

    for cells in components {
        let mut matched: Vec<&RoomZoneDef> = room_zones
            .iter()
            .filter(|z| {
                cells
                    .binary_search_by_key(&(z.seed_pos.y, z.seed_pos.x), |c| (c.y, c.x))
                    .is_ok()
            })
            .collect();
        if matched.len() > 1 {
            return Err(EnvTopologyError::DuplicateSeedInSameRoom {
                first: matched[0].id,
                second: matched[1].id,
                pos: matched[1].seed_pos,
            });
        }
        if let Some(zone) = matched.pop() {
            rooms.push(RoomState {
                id: zone.id,
                furnishings: zone.furnishings.clone(),
                floor_markings: zone.floor_markings.clone(),
                name: zone.name.clone(),
                kind: zone.kind,
                cells,
                cleanliness_permille: zone.initial_cleanliness_permille,
                min_cleanliness_permille: zone
                    .min_cleanliness_permille
                    .unwrap_or_else(|| zone.kind.default_min_cleanliness_permille()),
                shed_per_tick_permille: zone
                    .shed_per_tick_permille
                    .unwrap_or_else(|| zone.kind.default_shed_per_tick_permille()),
            });
        } else {
            let rid = RoomId(next_auto_id);
            next_auto_id += 1;
            rooms.push(RoomState {
                id: rid,
                furnishings: Vec::new(),
                floor_markings: Vec::new(),
                name: format!("房间 {rid}"),
                kind: RoomZoneKind::GeneralLab,
                cells,
                cleanliness_permille: 1000,
                min_cleanliness_permille: 0,
                shed_per_tick_permille: 0,
            });
        }
    }
    rooms.sort_by_key(|r| r.id);
    Ok(rooms)
}
