mod gizmo_icons;
mod hit_test;
mod overlay;
mod palette;
mod pawn;
mod portrait;
mod station;
mod storage;
mod walls;

pub use gizmo_icons::{GizmoIcon, draw_gizmo_icon};
pub use hit_test::{hit_test_entity, hover_cell_summary};
pub use overlay::draw_selection_brackets;
pub use portrait::{draw_researcher_portrait, draw_station_portrait};

use self::overlay::draw_motes;
use self::palette::palette_for;
use self::pawn::draw_researcher_pawn;
use self::station::draw_diagnostic_station;
use self::storage::{
    draw_interaction_mat_and_stool, draw_path_chevron, draw_reagent_cabinet, draw_storage_slot,
    draw_typed_reagent_cabinet,
};
use self::walls::{WallMask, draw_airlock_door, draw_linked_walls, draw_wall_shadows};
use crate::camera::CameraProjection;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, INFO_BLUE};
use crate::tween::{Rot4, SelectedTarget, VisualStateTracker, cell_center};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{GridPos, WorkerView, WorldView};

/// Renders the entire 2.5D laboratory floor, linked walls, equipment, directional researchers,
/// floating `GenDraw::FillableBar` overlays, `Fleck` motes, and selection brackets.
#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    hover_cell: Option<GridPos>,
    selected: SelectedTarget,
    now_secs: f64,
    subtick_alpha: f32,
) {
    let w = view.room.width as i32;
    let h = view.room.height as i32;
    let cell = proj.cell_px;
    let wall_mask = WallMask::from_view(view);

    draw_floor_and_shadows(painter, view, proj, &wall_mask, hover_cell, w, h, cell);
    draw_linked_walls(painter, proj, &wall_mask, w, h);
    draw_airlock_door(painter, proj.cell_rect(1, h), now_secs);
    draw_furniture_and_pipeline(painter, view, proj);
    draw_worker_paths(painter, view, visuals, proj, cell, now_secs);

    for station in &view.stations {
        let station_cell_rect = proj.cell_rect(station.footprint_pos.x, station.footprint_pos.y);
        draw_diagnostic_station(
            painter,
            station_cell_rect,
            view,
            station,
            now_secs,
            subtick_alpha,
        );
    }

    draw_workers_layer(painter, view, visuals, proj, cell, now_secs);
    draw_motes(painter, visuals, proj, now_secs);
    draw_selected_brackets(painter, view, visuals, proj, selected, cell, now_secs);
}

#[allow(clippy::too_many_arguments)]
fn draw_floor_and_shadows(
    painter: &egui::Painter,
    view: &WorldView,
    proj: &CameraProjection,
    wall_mask: &WallMask,
    hover_cell: Option<GridPos>,
    w: i32,
    h: i32,
    cell: f32,
) {
    let outer_rect = Rect::from_min_max(proj.cell_rect(-1, -1).min, proj.cell_rect(w, h).max);
    painter.rect_filled(
        outer_rect.expand(4.0_f32),
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 160),
    );

    let station_px = proj.world_to_screen(cell_center(view.station.footprint_pos));
    for y in 0..h {
        for x in 0..w {
            draw_floor_tile(painter, proj.cell_rect(x, y), x, y, cell, station_px);
        }
    }

    draw_wall_shadows(painter, proj, wall_mask, w, h, cell);

    if let Some(hc) = hover_cell {
        let hr = proj.cell_rect(hc.x, hc.y).shrink(2.0_f32);
        painter.rect_filled(
            hr,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
        painter.rect_stroke(
            hr,
            Rounding::same(3.0),
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(246, 206, 114, 150)),
        );
    }
}

fn draw_floor_tile(
    painter: &egui::Painter,
    r: Rect,
    x: i32,
    y: i32,
    cell: f32,
    station_px: egui::Pos2,
) {
    let checker = (x + y) % 2 == 0;
    let dist = ((r.center() - station_px).length() / (cell * 4.8_f32)).clamp(0.0_f32, 1.0_f32);
    let light_boost = ((1.0_f32 - dist) * 14.0_f32) as i16;
    let base = if checker {
        (174, 184, 194)
    } else {
        (165, 175, 186)
    };
    let fill = Color32::from_rgb(
        (base.0 + light_boost).clamp(0, 255) as u8,
        (base.1 + light_boost).clamp(0, 255) as u8,
        (base.2 + light_boost).clamp(0, 255) as u8,
    );
    painter.rect_filled(r, 0.0, fill);
    painter.line_segment(
        [r.left_top(), r.right_top()],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(235, 242, 248, 65)),
    );
    painter.line_segment(
        [r.left_top(), r.left_bottom()],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(235, 242, 248, 52)),
    );
    painter.line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 104, 118, 95)),
    );
    painter.line_segment(
        [r.right_top(), r.right_bottom()],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 104, 118, 95)),
    );
    if cell >= 52.0_f32 {
        let stud = Color32::from_rgba_unmultiplied(112, 126, 140, 110);
        painter.circle_filled(r.left_top() + Vec2::splat(4.0_f32), 1.0_f32, stud);
        painter.circle_filled(r.right_bottom() - Vec2::splat(4.0_f32), 1.0_f32, stud);
    }
    if cell >= 56.0_f32 {
        painter.text(
            r.left_top() + Vec2::new(4.0_f32, 3.0_f32),
            egui::Align2::LEFT_TOP,
            format!("{x},{y}"),
            FontId::monospace(9.0),
            Color32::from_rgba_unmultiplied(64, 78, 92, 85),
        );
    }
}

fn draw_furniture_and_pipeline(painter: &egui::Painter, view: &WorldView, proj: &CameraProjection) {
    for st in &view.stations {
        draw_interaction_mat_and_stool(
            painter,
            proj.cell_rect(st.interaction_pos.x, st.interaction_pos.y),
            st.footprint_pos,
            st.interaction_pos,
        );
    }
    for slot in &view.storage_slots {
        draw_storage_slot(painter, proj, view, slot);
    }
    if !view.reagent_catalog.is_empty() {
        for reag in &view.reagent_catalog {
            draw_typed_reagent_cabinet(painter, proj, reag);
        }
    } else if let Some(reagent) = &view.reagent {
        draw_reagent_cabinet(painter, proj, reagent);
    }
    if view.stations.len() >= 2 {
        let a_px = proj.world_to_screen(cell_center(view.stations[0].footprint_pos));
        let b_px = proj.world_to_screen(cell_center(view.stations[1].footprint_pos));
        let mid = a_px + (b_px - a_px) * 0.5_f32;
        painter.line_segment(
            [
                a_px + (b_px - a_px) * 0.25_f32,
                b_px - (b_px - a_px) * 0.25_f32,
            ],
            Stroke::new(2.0_f32, INFO_BLUE.gamma_multiply(0.32_f32)),
        );
        draw_path_chevron(
            painter,
            mid - (b_px - a_px).normalized() * 8.0_f32,
            mid + (b_px - a_px).normalized() * 8.0_f32,
            AUTO_CYAN.gamma_multiply(0.65_f32),
        );
    }
}

fn draw_worker_paths(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    cell: f32,
    now_secs: f64,
) {
    for w_view in &view.workers {
        if w_view.moving && !w_view.path_remaining.is_empty() {
            let color = palette_for(w_view.id).accent_glow;
            let start = visuals
                .pawn(w_view.id)
                .map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
            let mut prev_px = proj.world_to_screen(start);
            for step in &w_view.path_remaining {
                let next_px = proj.world_to_screen(cell_center(*step));
                painter.line_segment(
                    [prev_px, next_px],
                    Stroke::new(6.0_f32, color.gamma_multiply(0.22_f32)),
                );
                painter.line_segment([prev_px, next_px], Stroke::new(2.5_f32, color));
                draw_path_chevron(painter, prev_px, next_px, color);
                prev_px = next_px;
            }
            let pulse = ((now_secs * 4.5).sin() as f32 * 0.5_f32 + 0.5_f32) * 3.0_f32;
            painter.circle_stroke(
                prev_px,
                cell * 0.16_f32 + pulse,
                Stroke::new(1.8_f32, color.gamma_multiply(0.85_f32)),
            );
            painter.circle_filled(prev_px, 3.8_f32, color);
        }
    }
}

pub(super) fn worker_screen_center(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    w_view: &WorkerView,
) -> Pos2 {
    let pv = visuals.pawn(w_view.id);
    let tweened = pv.map_or_else(|| cell_center(w_view.pos), |p| p.tweened_pos);
    let mut base = proj.world_to_screen(tweened);
    if !w_view.moving {
        let mut peers: Vec<_> = view
            .workers
            .iter()
            .filter(|o| !o.moving && o.pos == w_view.pos)
            .map(|o| o.id)
            .collect();
        peers.sort();
        if peers.len() > 1
            && let Some(slot) = peers.iter().position(|id| *id == w_view.id)
        {
            let shift_idx = slot as f32 - (peers.len() - 1) as f32 * 0.5_f32;
            base.x += shift_idx * proj.cell_px * 0.64_f32;
            base.y += if slot % 2 == 0 {
                proj.cell_px * 0.05_f32
            } else {
                proj.cell_px * 0.16_f32
            };
        }
    }
    base
}

fn draw_workers_layer(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    cell: f32,
    now_secs: f64,
) {
    for w_view in &view.workers {
        let pv = visuals.pawn(w_view.id);
        let facing = pv.map_or(Rot4::South, |p| p.facing);
        let walk_phase = pv.map_or(0.0_f32, |p| p.walk_phase);
        let work_phase = pv.map_or(0.0_f32, |p| p.work_phase);
        let is_waiting = view.wait_queue.iter().any(|r| r.worker_id == w_view.id);

        let screen_center = worker_screen_center(view, visuals, proj, w_view);
        draw_researcher_pawn(
            painter,
            screen_center,
            cell,
            w_view,
            facing,
            walk_phase,
            work_phase,
            is_waiting,
            now_secs,
        );
    }
}

fn draw_selected_brackets(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    selected: SelectedTarget,
    cell: f32,
    now_secs: f64,
) {
    let sel_jump = visuals.selection_jump(now_secs);
    match selected {
        SelectedTarget::Station(sid) => {
            if let Some(st) = view
                .stations
                .iter()
                .find(|s| s.id == sid)
                .or(Some(&view.station))
            {
                let st_rect = proj.cell_rect(st.footprint_pos.x, st.footprint_pos.y);
                draw_selection_brackets(
                    painter,
                    st_rect.shrink(cell * 0.04_f32),
                    AMBER_BRIGHT,
                    sel_jump,
                    now_secs,
                );
            }
        }
        SelectedTarget::Worker(wid) => {
            if let Some(w_view) = view.workers.iter().find(|w| w.id == wid) {
                let center_px = worker_screen_center(view, visuals, proj, w_view);
                let sel_rect = Rect::from_center_size(center_px, Vec2::splat(cell * 0.78_f32));
                draw_selection_brackets(painter, sel_rect, AMBER_BRIGHT, sel_jump, now_secs);
            }
        }
    }
}
