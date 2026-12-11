use crate::tween::SelectedTarget as Portrait;
use sim_core::{
    DoorId, GridPos, RoomId, SampleId, SampleLocation, StationId, StorageSlotId, WorkerId,
    WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SelectedTarget {
    Worker(WorkerId),
    Station(StationId),
    Slot(StorageSlotId),
    Sample(SampleId),
    Door(DoorId),
    Room(RoomId),
    Cell(GridPos),
    Workers(Vec<WorkerId>),
}

impl From<Portrait> for SelectedTarget {
    fn from(target: Portrait) -> Self {
        match target {
            Portrait::Worker(id) => Self::Worker(id),
            Portrait::Station(id) => Self::Station(id),
        }
    }
}

impl SelectedTarget {
    pub fn portrait(&self) -> Option<Portrait> {
        match self {
            Self::Worker(id) => Some(Portrait::Worker(*id)),
            Self::Station(id) => Some(Portrait::Station(*id)),
            _ => None,
        }
    }

    pub fn worker(&self) -> Option<WorkerId> {
        if let Self::Worker(id) = self {
            Some(*id)
        } else {
            None
        }
    }

    pub fn name(&self, v: &WorldView) -> Option<String> {
        match self {
            Self::Worker(id) => v
                .workers
                .iter()
                .find(|w| w.id == *id)
                .map(|w| w.name.clone()),
            Self::Station(id) => v
                .stations
                .iter()
                .find(|s| s.id == *id)
                .map(|s| s.name.clone()),
            Self::Sample(id) => v
                .samples
                .iter()
                .find(|s| s.id == *id)
                .map(|s| s.name.clone()),
            Self::Slot(id) => v
                .storage_slots
                .iter()
                .find(|s| s.id == *id)
                .map(|s| s.name.clone()),
            Self::Room(id) => v.rooms.iter().find(|r| r.id == *id).map(|r| r.name.clone()),
            Self::Door(id) => v.doors.iter().find(|d| d.id == *id).map(|d| d.name.clone()),
            Self::Cell(p) => v
                .room
                .contains(*p)
                .then(|| format!("地格 ({}, {})", p.x, p.y)),
            Self::Workers(ids) => ids
                .iter()
                .all(|id| v.workers.iter().any(|w| w.id == *id))
                .then(|| format!("已选 {} 人", ids.len())),
        }
    }

    pub fn position(&self, v: &WorldView, interaction: bool) -> Option<GridPos> {
        match self {
            Self::Worker(id) => v.workers.iter().find(|w| w.id == *id).map(|w| w.pos),
            Self::Station(id) => v.stations.iter().find(|s| s.id == *id).map(|s| {
                if interaction {
                    s.interaction_pos
                } else {
                    s.footprint_pos
                }
            }),
            Self::Slot(id) => v.storage_slots.iter().find(|s| s.id == *id).map(|s| {
                if interaction {
                    s.interaction_pos
                } else {
                    s.pos
                }
            }),
            Self::Sample(id) => {
                let s = v.samples.iter().find(|s| s.id == *id)?;
                Self::from_location(s.location).position(v, interaction)
            }
            Self::Door(id) => v.doors.iter().find(|d| d.id == *id).map(|d| d.pos),
            Self::Room(id) => v.rooms.iter().find(|r| r.id == *id)?.cells.first().copied(),
            Self::Cell(p) => Some(*p),
            Self::Workers(_) => None,
        }
    }

    pub fn from_location(location: SampleLocation) -> Self {
        match location {
            SampleLocation::StorageSlot { slot_id } => Self::Slot(slot_id),
            SampleLocation::CarriedBy { worker_id } => Self::Worker(worker_id),
            SampleLocation::InsideStation { station_id }
            | SampleLocation::StationOutput { station_id } => Self::Station(station_id),
        }
    }

    pub fn workers(mut ids: Vec<WorkerId>) -> Option<Self> {
        ids.sort_unstable();
        ids.dedup();
        match ids.as_slice() {
            [] => None,
            [id] => Some(Self::Worker(*id)),
            _ => Some(Self::Workers(ids)),
        }
    }

    pub fn worker_ids(&self) -> Vec<WorkerId> {
        match self {
            Self::Worker(id) => vec![*id],
            Self::Workers(ids) => ids.clone(),
            _ => Vec::new(),
        }
    }
}

impl SelectedTarget {
    pub(super) fn draw_map_selection(
        &self,
        painter: &eframe::egui::Painter,
        view: &WorldView,
        visuals: &crate::tween::VisualStateTracker,
        proj: &crate::camera::CameraProjection,
    ) {
        if let SelectedTarget::Workers(ids) = self {
            for w in view.workers.iter().filter(|w| ids.contains(&w.id)) {
                painter.circle_stroke(
                    crate::art::worker_screen_center(view, visuals, proj, w),
                    proj.cell_px * 0.37,
                    (2., crate::theme::INFO_BLUE),
                );
            }
        } else if let Some(p) = self.position(view, false) {
            painter.rect_stroke(proj.cell_rect(p.x, p.y), 3., (2., crate::theme::INFO_BLUE));
        }
    }
}
