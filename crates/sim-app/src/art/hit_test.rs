use super::worker_bounds;
use crate::app::selection::SelectedTarget;
use crate::camera::CameraProjection;
use crate::tween::VisualStateTracker;
use eframe::egui::Pos2;
use sim_core::{GridPos, WorldView};

pub(crate) fn map_targets(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    pointer: Pos2,
    cell: GridPos,
) -> Vec<SelectedTarget> {
    let mut targets = Vec::new();
    for w in &view.workers {
        if worker_bounds(visuals, proj, w).contains(pointer) {
            targets.push(SelectedTarget::Worker(w.id));
        }
    }
    for st in &view.stations {
        if proj
            .footprint_rect(st.footprint_pos, st.footprint_size)
            .contains(pointer)
        {
            targets.push(SelectedTarget::Station(st.id));
        }
    }
    for slot in view.storage_slots.iter().filter(|s| s.pos == cell) {
        let r = proj.cell_rect(cell.x, cell.y);
        let item = super::containers::case_rect(r.center(), proj.cell_px);
        if let Some(id) = slot.occupant
            && item.contains(pointer)
        {
            targets.push(SelectedTarget::Sample(id));
        }
        targets.push(SelectedTarget::Slot(slot.id));
    }
    if let Some(d) = view.doors.iter().find(|d| d.pos == cell) {
        targets.push(SelectedTarget::Door(d.id));
    }
    targets
}
