use super::worker_screen_center;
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
        let radius = if proj.diagnostics { 0.36 } else { 0.44 };
        if worker_screen_center(view, visuals, proj, w).distance(pointer) <= proj.cell_px * radius {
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
        let item = eframe::egui::Rect::from_center_size(
            r.center(),
            eframe::egui::vec2(0.44, 0.40) * proj.cell_px,
        );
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
