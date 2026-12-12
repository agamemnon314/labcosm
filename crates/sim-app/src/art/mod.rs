use crate::app::selection::SelectedTarget;
pub(crate) mod cleanliness;
mod containers;
mod environment;
mod flow_overlay;
mod furnishings;
pub(crate) mod hit_test;
mod overlay;
mod palette;
mod pawn;
mod pawn_ergo;
pub(crate) use pawn::Portraits;
mod stations;
mod storage;
mod utility_equipment;
mod walls;

use self::flow_overlay::{dag_selected_station, draw_spatial_flow_overlay};
use self::overlay::draw_motes;
use self::palette::{BONE, BRASS, INK, LIT, RIM, TEAL, palette_for};
use self::pawn::draw_researcher_pawn;
use self::stations::draw_station;
use self::storage::{
    draw_interaction_mat, draw_path_chevron, draw_reagent_cabinet, draw_storage_slot,
    draw_typed_reagent_cabinet,
};
use self::walls::{WallMask, draw_linked_walls};
use crate::camera::CameraProjection;
use crate::hud::TasksUiState;
use crate::theme::AMBER_BRIGHT;
use crate::tween::{VisualStateTracker, cell_center};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
pub(crate) use environment::zone_accent;
pub use overlay::draw_selection_brackets;
use sim_core::{GridPos, WorkerView, WorldView};

/// One map projection for the editor, live world and diagnostic annotations.
#[allow(clippy::too_many_arguments)]
pub fn draw_world(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    hover_cell: Option<GridPos>,
    selected: Option<&SelectedTarget>,
    tasks_ui: &TasksUiState,
    now_secs: f64,
    subtick_alpha: f32,
) {
    let cell = proj.cell_px;
    let wall_mask = WallMask::from_view(view);
    let dag_hi_station = dag_selected_station(view, tasks_ui);
    environment::draw_floor(painter, proj, view, &wall_mask);
    environment::draw_room_zones_underlay(painter, proj, view);
    draw_linked_walls(painter, proj, &wall_mask);
    if let Some(c) = hover_cell {
        painter.rect_stroke(proj.cell_rect(c.x, c.y).shrink(1.), 2., (1., AMBER_BRIGHT));
    }
    environment::draw_interior_doors(painter, proj, view, &wall_mask, now_secs);
    draw_furniture_and_pipeline(painter, view, proj, selected);
    if proj.diagnostics || dag_hi_station.is_some() {
        draw_spatial_flow_overlay(painter, view, proj, selected, tasks_ui, now_secs);
    }
    if proj.diagnostics || selected.is_some() {
        draw_worker_paths(painter, view, visuals, proj, cell, now_secs, selected);
    }

    for station in &view.stations {
        draw_station(
            painter,
            proj,
            view,
            station,
            dag_hi_station == Some(station.id),
            subtick_alpha,
        );
    }

    draw_workers_layer(painter, view, visuals, proj, cell, now_secs);
    if proj.diagnostics {
        draw_motes(painter, visuals, proj, now_secs);
    }
    if let Some(target) = selected {
        draw_selected_brackets(painter, view, visuals, proj, target, cell, now_secs);
    }
}

fn draw_furniture_and_pipeline(
    painter: &egui::Painter,
    view: &WorldView,
    proj: &CameraProjection,
    selected: Option<&SelectedTarget>,
) {
    for room in &view.rooms {
        for item in &room.furnishings {
            let rect = proj.footprint_rect(item.pos, item.size);
            if painter.clip_rect().intersects(rect) {
                furnishings::draw(painter, rect, item.kind);
            }
        }
    }
    let furnished = view.rooms.iter().any(|r| !r.furnishings.is_empty());
    for st in &view.stations {
        if (!proj.diagnostics || (furnished && !st.is_busy))
            && selected != Some(&SelectedTarget::Station(st.id))
        {
            continue;
        }
        for spot in st.all_interaction_spots() {
            let nearest_fp = st
                .footprint_cells()
                .min_by_key(|c| c.x.abs_diff(spot.x) + c.y.abs_diff(spot.y))
                .unwrap_or(st.footprint_pos);
            draw_interaction_mat(painter, proj.cell_rect(spot.x, spot.y), nearest_fp, spot);
        }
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
}

fn draw_worker_paths(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    cell: f32,
    now_secs: f64,
    selected: Option<&SelectedTarget>,
) {
    let ids = selected.map(SelectedTarget::worker_ids).unwrap_or_default();
    for w_view in &view.workers {
        if !proj.diagnostics && !ids.contains(&w_view.id) {
            continue;
        }
        if w_view.moving && !w_view.path_remaining.is_empty() {
            let color = palette_for(w_view).accent_glow;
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

fn worker_anchor(
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    worker: &WorkerView,
) -> Pos2 {
    let pos = visuals
        .pawn(worker.id)
        .map_or_else(|| cell_center(worker.pos), |p| p.tweened_pos);
    proj.world_to_screen(pos)
}

pub(crate) fn worker_bounds(
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    worker: &WorkerView,
) -> Rect {
    let center = worker_anchor(visuals, proj, worker);
    Rect::from_center_size(
        center - Vec2::Y * proj.cell_px * 0.16,
        Vec2::new(0.82, 1.28) * proj.cell_px,
    )
}

fn draw_workers_layer(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    cell: f32,
    now_secs: f64,
) {
    let mut order: Vec<_> = view
        .workers
        .iter()
        .map(|w| (worker_anchor(visuals, proj, w), w))
        .collect();
    order.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    for (pos, w) in order {
        if !painter.clip_rect().expand(cell).contains(pos) {
            continue;
        }
        draw_researcher_pawn(painter, pos, proj, view, w, visuals.pawn(w.id), now_secs);
    }
}

fn draw_selected_brackets(
    painter: &egui::Painter,
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    selected: &SelectedTarget,
    cell: f32,
    now_secs: f64,
) {
    let sel_jump = visuals.selection_jump(now_secs);
    match selected {
        SelectedTarget::Station(sid) => {
            if let Some(st) = view.stations.iter().find(|s| s.id == *sid) {
                let st_rect = proj.footprint_rect(st.footprint_pos, st.footprint_size);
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
            if let Some(w_view) = view.workers.iter().find(|w| w.id == *wid) {
                let sel_rect = worker_bounds(visuals, proj, w_view);
                draw_selection_brackets(painter, sel_rect, AMBER_BRIGHT, sel_jump, now_secs);
            }
        }
        _ => {}
    }
}

fn part(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.lerp_inside(egui::vec2(x, y)), r.size() * egui::vec2(w, h))
}

fn plate(p: &egui::Painter, r: Rect, tint: egui::Color32) {
    let u = r.height().min(r.width());
    p.rect_filled(r, u * 0.08, tint);
    p.rect_stroke(r, u * 0.08, ((u * 0.032).clamp(0.7, 1.8), INK));
    if u > 12. {
        p.line_segment(
            [
                r.lerp_inside(egui::vec2(0.09, 0.07)),
                r.lerp_inside(egui::vec2(0.91, 0.07)),
            ],
            (0.9, egui::Color32::from_white_alpha(98)),
        );
    }
}
