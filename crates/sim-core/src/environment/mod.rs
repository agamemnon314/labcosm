mod furniture;
mod topology;
pub use furniture::{Furnishing, FurnitureKind};

pub use topology::{EnvTopologyError, build_environment};

use crate::catalog::{DoorKind, RoomZoneKind};
use crate::ids::{DoorId, RoomId};
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

fn default_cleanliness_1000() -> u16 {
    1000
}

/// Declarative interior door / airlock placement in a scenario (`S14+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interlock: Option<InterlockDef>,
    #[serde(default = "one_occupant", skip_serializing_if = "one_place")]
    pub max_occupants: u8,
    pub id: DoorId,
    #[serde(default)]
    pub name: String,
    pub pos: GridPos,
    #[serde(default, skip_serializing_if = "DoorKind::is_default")]
    pub kind: DoorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traversal_ticks: Option<u16>,
}

/// One chamber tile between two independently gated thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterlockDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay_a: Option<GridPos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay_b: Option<GridPos>,
    pub side_a: GridPos,
    pub side_b: GridPos,
    pub supply: Option<crate::StationId>,
}
impl InterlockDef {
    pub(crate) fn bay(self, side: GridPos) -> Option<GridPos> {
        if side == self.side_a {
            self.bay_a
        } else if side == self.side_b {
            self.bay_b
        } else {
            None
        }
    }
    pub(crate) fn side_for_bay(self, bay: GridPos) -> Option<GridPos> {
        if self.bay_a == Some(bay) {
            Some(self.side_a)
        } else if self.bay_b == Some(bay) {
            Some(self.side_b)
        } else {
            None
        }
    }
    pub fn opposite(self, p: GridPos) -> Option<GridPos> {
        if p == self.side_a {
            Some(self.side_b)
        } else if p == self.side_b {
            Some(self.side_a)
        } else {
            None
        }
    }
}
fn one_occupant() -> u8 {
    1
}
fn one_place(value: &u8) -> bool {
    *value == 1
}

impl DoorDef {
    #[must_use]
    pub fn effective_traversal_ticks(&self) -> u16 {
        self.traversal_ticks
            .unwrap_or_else(|| self.kind.default_traversal_ticks())
    }
}

/// A floor finish or painted outline. Markings do not occupy navigation cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloorMarking {
    pub kind: FloorMarkingKind,
    pub pos: GridPos,
    #[serde(default, skip_serializing_if = "crate::FootprintSize::is_default")]
    pub size: crate::FootprintSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorMarkingKind {
    BlueFloor,
    YellowOutline,
}

/// Declarative enclosed room zone seed & cleanliness parameters (`S14+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomZoneDef {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub furnishings: Vec<Furnishing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floor_markings: Vec<FloorMarking>,
    pub id: RoomId,
    pub name: String,
    pub seed_pos: GridPos,
    #[serde(default, skip_serializing_if = "RoomZoneKind::is_default")]
    pub kind: RoomZoneKind,
    #[serde(default = "default_cleanliness_1000")]
    pub initial_cleanliness_permille: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_cleanliness_permille: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shed_per_tick_permille: Option<u16>,
}

/// Runtime state of an interior door / airlock (`S14+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interlock: Option<InterlockDef>,
    #[serde(default = "one_occupant")]
    pub max_occupants: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<(SimTick, crate::WorkerId)>,
    pub id: DoorId,
    pub name: String,
    pub pos: GridPos,
    pub kind: DoorKind,
    pub traversal_ticks: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_until_tick: Option<SimTick>,
}

impl DoorState {
    #[must_use]
    pub fn is_open(&self, now: SimTick) -> bool {
        self.open_until_tick.is_some_and(|t| now.0 <= t.0)
    }
}

/// Runtime state of an enclosed room partition (`S14+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub furnishings: Vec<Furnishing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floor_markings: Vec<FloorMarking>,
    pub id: RoomId,
    pub name: String,
    pub kind: RoomZoneKind,
    pub cells: Vec<GridPos>,
    pub cleanliness_permille: u16,
    pub min_cleanliness_permille: u16,
    pub shed_per_tick_permille: u16,
}

/// Read-only view projection of an interior door / airlock (`WorldView.doors`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorView {
    pub id: DoorId,
    pub name: String,
    pub pos: GridPos,
    pub kind: DoorKind,
    pub traversal_ticks: u16,
    pub is_open: bool,
}

/// Read-only view projection of an enclosed room zone (`WorldView.rooms`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub furnishings: Vec<Furnishing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floor_markings: Vec<FloorMarking>,
    pub id: RoomId,
    pub name: String,
    pub kind: RoomZoneKind,
    pub cell_count: u32,
    pub cleanliness_permille: u16,
    pub min_cleanliness_permille: u16,
    pub cells: Vec<GridPos>,
}

impl RoomView {
    #[must_use]
    pub fn furnishing_at(&self, pos: GridPos) -> Option<&Furnishing> {
        self.furnishings
            .iter()
            .find(|f| f.cells().any(|c| c == pos))
    }
}

/// Single authoritative owner of room cleanliness & door open/close state (`S14+`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentState {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<DoorState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomState>,
}

impl EnvironmentState {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.doors.is_empty() && self.rooms.is_empty()
    }

    #[must_use]
    pub fn door_costs(&self) -> Vec<(GridPos, u16)> {
        self.doors
            .iter()
            .map(|d| (d.pos, d.traversal_ticks.max(1)))
            .collect()
    }

    #[must_use]
    pub fn door_at(&self, pos: GridPos) -> Option<&DoorState> {
        self.doors.iter().find(|d| d.pos == pos)
    }

    #[must_use]
    pub fn room_at(&self, pos: GridPos) -> Option<&RoomState> {
        self.rooms.iter().find(|r| {
            r.cells
                .binary_search_by_key(&(pos.y, pos.x), |c| (c.y, c.x))
                .is_ok()
        })
    }

    #[must_use]
    pub fn room_by_id(&self, id: RoomId) -> Option<&RoomState> {
        self.rooms.iter().find(|r| r.id == id)
    }

    pub fn notify_door_activity(&mut self, pos: GridPos, now: SimTick) {
        if let Some(door) = self.doors.iter_mut().find(|d| d.pos == pos) {
            door.open_until_tick = Some(SimTick(now.0.saturating_add(1)));
        }
    }

    pub fn shed_active_rooms(&mut self, active_room_ids: &[RoomId]) {
        let unique: BTreeSet<RoomId> = active_room_ids.iter().copied().collect();
        for rid in unique {
            if let Some(rm) = self.rooms.iter_mut().find(|r| r.id == rid)
                && rm.shed_per_tick_permille > 0
            {
                rm.cleanliness_permille = rm
                    .cleanliness_permille
                    .saturating_sub(rm.shed_per_tick_permille);
            }
        }
    }

    pub fn sanitize_room(&mut self, room_id: RoomId) -> bool {
        if let Some(rm) = self.rooms.iter_mut().find(|r| r.id == room_id) {
            rm.cleanliness_permille = 1000;
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn project_views(&self, now: SimTick) -> (Vec<DoorView>, Vec<RoomView>) {
        let doors = self
            .doors
            .iter()
            .map(|d| DoorView {
                id: d.id,
                name: d.name.clone(),
                pos: d.pos,
                kind: d.kind,
                traversal_ticks: d.traversal_ticks,
                is_open: d.is_open(now),
            })
            .collect();
        let rooms = self
            .rooms
            .iter()
            .map(|r| RoomView {
                id: r.id,
                furnishings: r.furnishings.clone(),
                floor_markings: r.floor_markings.clone(),
                name: r.name.clone(),
                kind: r.kind,
                cell_count: r.cells.len() as u32,
                cleanliness_permille: r.cleanliness_permille,
                min_cleanliness_permille: r.min_cleanliness_permille,
                cells: r.cells.clone(),
            })
            .collect();
        (doors, rooms)
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EnvironmentImpact {
    #[default]
    Neutral,
    ShedsParticles,
    SanitizesRoom(crate::RoomId),
}

impl DoorState {
    pub(crate) fn update_queue(&mut self, waiting: Vec<crate::WorkerId>, now: SimTick) {
        self.queue.retain(|(_, w)| waiting.contains(w));
        for id in waiting {
            if !self.queue.iter().any(|(_, w)| *w == id) {
                self.queue.push((now, id));
            }
        }
        self.queue.sort_unstable();
    }
}
