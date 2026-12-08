use crate::camera::CameraProjection;
use crate::tween::{SelectedTarget, VisualStateTracker, cell_center};
use eframe::egui::Pos2;
use sim_core::{GridPos, WorldView};

#[must_use]
pub fn hit_test_entity(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    click_pos: Pos2,
) -> Option<SelectedTarget> {
    let radius = proj.cell_px * 0.38_f32;
    for w_view in &view.workers {
        let pos_cells = visuals
            .pawn(w_view.id)
            .map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
        if proj.world_to_screen(pos_cells).distance(click_pos) <= radius {
            return Some(SelectedTarget::Worker(w_view.id));
        }
    }
    for st in &view.stations {
        let station_rect = proj.cell_rect(st.footprint_pos.x, st.footprint_pos.y);
        if station_rect.contains(click_pos) {
            return Some(SelectedTarget::Station(st.id));
        }
    }
    None
}

#[must_use]
pub fn hover_cell_summary(view: &WorldView, cell: GridPos) -> String {
    let mut parts = vec![format!("({}, {}) 无菌洁净地砖", cell.x, cell.y)];
    if view.obstacles.contains(&cell) {
        parts[0] = format!("({}, {}) 洁净隔断墙体 (不可通行)", cell.x, cell.y);
    }
    for st in &view.stations {
        if cell == st.footprint_pos {
            parts.push(format!("{} [不可通行]", st.name));
        } else if cell == st.interaction_pos {
            parts.push(format!("{} 操作位", st.name));
        }
    }
    for slot in &view.storage_slots {
        if cell == slot.pos {
            parts.push(format!("{} ({})", slot.name, slot.id));
        } else if cell == slot.interaction_pos {
            parts.push(format!("{} 取放位", slot.name));
        }
    }
    if let Some(r) = &view.reagent
        && (cell == r.stock_pos || cell == r.interaction_pos)
    {
        parts.push(format!("{} ({}/{})", r.name, r.in_stock, r.total_received));
    }
    for w in &view.workers {
        if w.pos == cell {
            let state = if w.moving {
                "行走中"
            } else if w.busy {
                "操作中"
            } else {
                "空闲"
            };
            parts.push(format!("{} {} ({state})", w.id, w.name));
        }
    }
    parts.join(" · ")
}
