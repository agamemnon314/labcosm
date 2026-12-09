use super::{PhysicalScenarioDef, ScenarioError};
use crate::GridPos;
use crate::environment::{EnvTopologyError, build_environment};
use crate::spatial::IMPASSABLE_COST;
use std::collections::HashSet;

impl PhysicalScenarioDef {
    pub(super) fn validate_environment(
        &self,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<(), ScenarioError> {
        if self.doors.is_empty() && self.room_zones.is_empty() {
            return Ok(());
        }
        let mut door_ids = HashSet::new();
        let mut door_cells = HashSet::new();
        for d in &self.doors {
            if !door_ids.insert(d.id) {
                return Err(ScenarioError::DuplicateDoorId { door_id: d.id });
            }
            if !self.room.contains(d.pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "door",
                    pos: d.pos,
                    room: self.room,
                });
            }
            self.validate_airlock(d)?;
            let ticks = d.effective_traversal_ticks();
            if ticks == 0 || ticks == IMPASSABLE_COST {
                return Err(ScenarioError::InvalidDoorTraversalTicks {
                    door_id: d.id,
                    ticks,
                });
            }
            let overlaps_furniture = self.obstacles.contains(&d.pos)
                || station_footprints.contains(&d.pos)
                || self.storage_slots.iter().any(|s| s.pos == d.pos)
                || self.reagents.iter().any(|r| r.stock_pos == d.pos)
                || self.reagent.as_ref().is_some_and(|r| r.stock_pos == d.pos)
                || !door_cells.insert(d.pos);
            if overlaps_furniture {
                return Err(ScenarioError::DoorOverlap {
                    door_id: d.id,
                    pos: d.pos,
                });
            }
        }

        let mut room_ids = HashSet::new();
        for z in &self.room_zones {
            if !room_ids.insert(z.id) {
                return Err(ScenarioError::DuplicateRoomId { room_id: z.id });
            }
            if !self.room.contains(z.seed_pos)
                || self.obstacles.contains(&z.seed_pos)
                || door_cells.contains(&z.seed_pos)
            {
                return Err(ScenarioError::InvalidRoomSeed {
                    room_id: z.id,
                    pos: z.seed_pos,
                });
            }
            if z.initial_cleanliness_permille > 1000 {
                return Err(ScenarioError::InvalidCleanlinessPermille {
                    room_id: z.id,
                    value: z.initial_cleanliness_permille,
                });
            }
            if let Some(min_val) = z.min_cleanliness_permille
                && min_val > 1000
            {
                return Err(ScenarioError::InvalidCleanlinessPermille {
                    room_id: z.id,
                    value: min_val,
                });
            }
        }

        let env = build_environment(self.room, &self.obstacles, &self.doors, &self.room_zones)
            .map_err(|err| match err {
                EnvTopologyError::DuplicateSeedInSameRoom { first, second, pos } => {
                    ScenarioError::DuplicateRoomZoneSeed { first, second, pos }
                }
            })?;
        for room in &env.rooms {
            for mark in &room.floor_markings {
                let within = mark.size.is_valid()
                    && self.room.contains(mark.pos)
                    && i64::from(mark.pos.x) + i64::from(mark.size.width)
                        <= i64::from(self.room.width)
                    && i64::from(mark.pos.y) + i64::from(mark.size.height)
                        <= i64::from(self.room.height);
                if !within
                    || room.kind == crate::RoomZoneKind::Unmapped
                    || crate::expand_footprint_cells(mark.pos, mark.size).any(|p| {
                        room.cells
                            .binary_search_by_key(&(p.y, p.x), |c| (c.y, c.x))
                            .is_err()
                    })
                {
                    return Err(ScenarioError::OutOfBounds {
                        label: "floor marking",
                        pos: mark.pos,
                        room: self.room,
                    });
                }
            }
        }
        self.validate_furnishings(&env, station_footprints)
    }

    fn validate_furnishings(
        &self,
        env: &crate::EnvironmentState,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<(), ScenarioError> {
        if env
            .rooms
            .iter()
            .all(|r| r.furnishings.is_empty() && r.kind != crate::RoomZoneKind::Unmapped)
        {
            return Ok(());
        }
        let mut used = station_footprints.clone();
        for st in std::iter::once(&self.station).chain(&self.extra_stations) {
            used.insert(st.interaction_pos);
            used.extend(st.extra_interaction_pos.iter().copied());
        }
        used.extend(
            std::iter::once(&self.worker)
                .chain(&self.extra_workers)
                .map(|w| w.pos),
        );
        for slot in &self.storage_slots {
            used.extend([slot.pos, slot.interaction_pos]);
        }
        for r in &self.reagents {
            used.extend([r.stock_pos, r.interaction_pos]);
        }
        if let Some(r) = &self.reagent {
            used.extend([r.stock_pos, r.interaction_pos]);
        }
        for room in &env.rooms {
            if room.kind == crate::RoomZoneKind::Unmapped
                && let Some(&pos) = room.cells.iter().find(|p| used.contains(p))
            {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "outside mapped floor",
                    pos,
                });
            }
            for f in &room.furnishings {
                let right = i64::from(f.pos.x) + i64::from(f.size.width);
                let bottom = i64::from(f.pos.y) + i64::from(f.size.height);
                if !f.size.is_valid()
                    || !self.room.contains(f.pos)
                    || right > i64::from(self.room.width)
                    || bottom > i64::from(self.room.height)
                    || room.kind == crate::RoomZoneKind::Unmapped
                {
                    return Err(ScenarioError::OutOfBounds {
                        label: "furnishing",
                        pos: f.pos,
                        room: self.room,
                    });
                }
                for pos in f.cells() {
                    if room
                        .cells
                        .binary_search_by_key(&(pos.y, pos.x), |c| (c.y, c.x))
                        .is_err()
                        || !used.insert(pos)
                    {
                        return Err(ScenarioError::EntityOnObstacle {
                            label: "furnishing",
                            pos,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

impl PhysicalScenarioDef {
    fn validate_airlock(&self, d: &crate::DoorDef) -> Result<(), ScenarioError> {
        if let Some(lock) = d.interlock {
            let invalid = d.kind != crate::DoorKind::Airlock
                || d.max_occupants != 1
                || lock.side_a == lock.side_b
                || [lock.side_a, lock.side_b].iter().any(|p| {
                    !self.room.contains(*p)
                        || p.x.abs_diff(d.pos.x) + p.y.abs_diff(d.pos.y) != 1
                        || self.obstacles.contains(p)
                })
                || [(lock.side_a, lock.bay_a), (lock.side_b, lock.bay_b)]
                    .into_iter()
                    .any(|(side, bay)| {
                        bay.is_some_and(|p| {
                            !self.room.contains(p)
                                || p == d.pos
                                || p == lock.side_a
                                || p == lock.side_b
                                || p.x.abs_diff(side.x) + p.y.abs_diff(side.y) != 1
                                || self.obstacles.contains(&p)
                        })
                    })
                || lock.supply.is_some_and(|id| {
                    !std::iter::once(&self.station)
                        .chain(&self.extra_stations)
                        .any(|s| s.id == id)
                });
            if invalid {
                return Err(ScenarioError::InvalidAirlock { door_id: d.id });
            }
        }
        if d.kind == crate::DoorKind::Airlock
            && (d.max_occupants == 0
                || std::iter::once(&self.worker)
                    .chain(self.extra_workers.iter())
                    .any(|w| w.pos == d.pos)
                || std::iter::once(&self.station)
                    .chain(&self.extra_stations)
                    .any(|s| {
                        s.interaction_pos == d.pos || s.extra_interaction_pos.contains(&d.pos)
                    })
                || self
                    .storage_slots
                    .iter()
                    .any(|s| s.interaction_pos == d.pos)
                || self.reagents.iter().any(|r| r.interaction_pos == d.pos)
                || self
                    .reagent
                    .as_ref()
                    .is_some_and(|r| r.interaction_pos == d.pos))
        {
            return Err(ScenarioError::InvalidAirlock { door_id: d.id });
        }
        Ok(())
    }
}
