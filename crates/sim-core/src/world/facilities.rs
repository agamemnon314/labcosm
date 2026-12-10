use super::World;
use crate::{DoorId, GridPos, RoomId, StationId, StationState, StorageCondition, StorageSlotId};
use serde::{Deserialize, Serialize};
fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomCapability {
    pub room: RoomId,
    pub station: StationId,
    pub storage: Vec<StorageSlotId>,
    pub doors: Vec<DoorId>,
    pub supplied: bool,
    pub supply_interrupted: bool,
    pub fault: bool,
    pub under_repair: bool,
    pub reserve_left: u16,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub reserve_max: u16,
    pub effective: StorageCondition,
}
fn supplied(st: &StationState) -> bool {
    !st.supply_interrupted && !st.service_state.fault && st.service_state.job.is_none()
}
impl World {
    pub fn room_capabilities(&self) -> Vec<RoomCapability> {
        let mut out = Vec::new();
        for st in &self.stations {
            let Some(d) = st.equipment.room_protection else {
                continue;
            };
            let Some(room) = self.environment.room_at(st.footprint_pos) else {
                continue;
            };
            let mut storage: Vec<_> = self
                .storage_slots
                .iter()
                .filter(|s| room.cells.contains(&s.pos))
                .map(|s| s.id)
                .collect();
            storage.sort();
            let mut doors: Vec<_> = self
                .environment
                .doors
                .iter()
                .filter(|d| {
                    room.cells
                        .iter()
                        .any(|c| c.x.abs_diff(d.pos.x) + c.y.abs_diff(d.pos.y) == 1)
                })
                .map(|d| d.id)
                .collect();
            doors.sort();
            let live = supplied(st);
            out.push(RoomCapability {
                room: room.id,
                station: st.id,
                effective: if live || st.reserve_left > 0 {
                    d.condition
                } else {
                    StorageCondition::Ambient
                },
                storage,
                doors,
                supplied: live,
                supply_interrupted: st.supply_interrupted,
                fault: st.service_state.fault,
                under_repair: st.service_state.job.is_some(),
                reserve_left: st.reserve_left,
                reserve_max: d.reserve_ticks,
            });
        }
        out.sort_by_key(|c| (c.room, c.station));
        out
    }
    pub(in crate::world) fn effective_room_condition(&self, pos: GridPos) -> StorageCondition {
        let Some(room) = self.environment.room_at(pos) else {
            return StorageCondition::Ambient;
        };
        let mut condition = room.kind.ambient_condition();
        let mut modeled = false;
        for st in &self.stations {
            let Some(d) = st.equipment.room_protection else {
                continue;
            };
            if !room.cells.contains(&st.footprint_pos) {
                continue;
            }
            if !modeled {
                condition = StorageCondition::Ambient;
                modeled = true
            }
            if supplied(st) || st.reserve_left > 0 {
                condition = condition.stricter(d.condition);
            }
        }
        condition
    }
    pub(in crate::world) fn step_room_reserves(&mut self) {
        for st in &mut self.stations {
            if let Some(d) = st.equipment.room_protection {
                st.reserve_left = if supplied(st) {
                    d.reserve_ticks
                } else {
                    st.reserve_left.saturating_sub(1)
                };
            }
        }
    }
}

impl World {
    pub(in crate::world) fn material_protection(
        &self,
        s: &crate::SampleState,
    ) -> (crate::ProtectionSource, StorageCondition) {
        use crate::{ProtectionSource as P, SampleLocation as L};
        let ambient = (P::Ambient, StorageCondition::Ambient);
        let room_at = |pos| {
            let cond = self.effective_room_condition(pos);
            if cond.is_default() {
                ambient
            } else {
                (P::Room, cond)
            }
        };
        let local = match s.location {
            L::InsideStation { station_id } => self.station_idx(station_id).map(|i| {
                let st = &self.stations[i];
                if st.can_run()
                    && let Some(cond) = st.equipment.chamber_condition
                {
                    (P::Chamber, cond)
                } else {
                    room_at(st.footprint_pos)
                }
            }),
            L::StorageSlot { slot_id } => self.slot_idx(slot_id).map(|i| {
                let slot = &self.storage_slots[i];
                let room = room_at(slot.pos);
                if slot.room_supplied {
                    return room;
                }

                let modeled = self.environment.room_at(slot.pos).is_some_and(|r| {
                    self.stations.iter().any(|st| {
                        st.equipment.room_protection.is_some()
                            && r.cells.contains(&st.footprint_pos)
                    })
                });
                if !modeled && room.1.thermal_rank() > slot.storage_condition.thermal_rank() {
                    room
                } else if !slot.storage_condition.is_default() {
                    (P::Slot, slot.storage_condition)
                } else {
                    ambient
                }
            }),
            L::CarriedBy { worker_id } => self
                .worker_idx(worker_id)
                .map(|i| room_at(self.workers[i].pos)),
            L::StationOutput { station_id } => self
                .station_idx(station_id)
                .map(|i| room_at(self.stations[i].footprint_pos)),
        }
        .unwrap_or(ambient);
        if let Some(cond) = s.container_protection
            && cond.thermal_rank() >= local.1.thermal_rank()
        {
            (P::Container, cond)
        } else {
            local
        }
    }
}
