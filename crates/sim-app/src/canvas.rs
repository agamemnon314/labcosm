use crate::assets::{is_placement_locally_valid, orientation_label_zh};
use crate::lab_props::draw_room_props;
pub use crate::sprites::draw_worker_portrait;
use crate::sprites::{
    CanvasXform, draw_arrow, draw_bevel_wall_tile, draw_dashed_line, draw_dashed_rect,
    draw_nameplate, draw_pill_tag, draw_quadratic_curve, draw_sample_vial_badge,
    draw_sliding_door_tile, draw_station_sprite, hex_rgba,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::ids::{OrderId, SampleId, StationId, ToolId, WorkerId};
use sim_core::policy::ScenarioDiagnostic;
use sim_core::scenario::{StationAvailability, StationKind};
use sim_core::spatial::{GridPos, Orientation, TileKind};
use sim_core::view::{StationView, WorkerView, WorldView};
use std::collections::{BTreeMap, HashMap};

const TILE_PX: f32 = 42.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectedEntity {
    Station(StationId),
    Worker(WorkerId),
    Order(OrderId),
    Sample(SampleId),
    Tool(ToolId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlueprintTool {
    Tile(TileKind, &'static str),
    Station(StationKind, &'static str),
    Demolish,
}

impl BlueprintTool {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Tile(_, l) | Self::Station(_, l) => l,
            Self::Demolish => "拆除设备",
        }
    }
}

#[derive(Clone)]
pub struct CameraState {
    pub pan: Vec2,
    pub zoom: f32,
    pub has_auto_centered: bool,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            pan: egui::vec2(24.0, 24.0),
            zoom: 1.0,
            has_auto_centered: false,
        }
    }
}

impl CameraState {
    pub fn center_map(&mut self, rect: Rect, width: u16, height: u16) {
        let cw = rect.width().max(260.0);
        let ch = rect.height().max(200.0);
        let map_w = (width as f32) * TILE_PX;
        let map_h = (height as f32) * TILE_PX;
        let top_pad = if ch >= 520.0 { 94.0 } else { 12.0 };
        let bottom_pad = if ch >= 520.0 { 48.0 } else { 12.0 };
        let side_pad = 48.0;
        let fit = ((cw - side_pad) / map_w)
            .min((ch - top_pad - bottom_pad) / map_h)
            .min(1.35);
        self.zoom = fit.clamp(0.32, 2.4);
        self.pan.x = ((cw - map_w * self.zoom) * 0.5).round();
        self.pan.y = (top_pad + (ch - top_pad - bottom_pad - map_h * self.zoom) * 0.5).round();
        self.has_auto_centered = true;
    }

    pub fn focus_tile(&mut self, rect: Rect, pos: GridPos) {
        let wx = (pos.x as f32) * TILE_PX + TILE_PX * 0.5;
        let wy = (pos.y as f32) * TILE_PX + TILE_PX * 0.5;
        self.pan.x = (rect.width() * 0.5 - wx * self.zoom).round();
        self.pan.y = (rect.height() * 0.5 - wy * self.zoom).round();
    }

    pub fn zoom_by(&mut self, rect: Rect, factor: f32, anchor: Option<Pos2>) {
        let prev = self.zoom;
        let next = (prev * factor).clamp(0.32, 3.0);
        if (next - prev).abs() < f32::EPSILON {
            return;
        }
        let a = anchor.unwrap_or_else(|| rect.center());
        let local_x = a.x - rect.left();
        let local_y = a.y - rect.top();
        let wx = (local_x - self.pan.x) / prev;
        let wy = (local_y - self.pan.y) / prev;
        self.zoom = next;
        self.pan.x = local_x - wx * next;
        self.pan.y = local_y - wy * next;
    }

    pub fn screen_to_tile(&self, rect: Rect, screen: Pos2, w: u16, h: u16) -> Option<GridPos> {
        let wx = (screen.x - rect.left() - self.pan.x) / self.zoom;
        let wy = (screen.y - rect.top() - self.pan.y) / self.zoom;
        if wx < 0.0 || wy < 0.0 {
            return None;
        }
        let tx = (wx / TILE_PX).floor() as i32;
        let ty = (wy / TILE_PX).floor() as i32;
        if tx < 0 || ty < 0 || tx >= w as i32 || ty >= h as i32 {
            None
        } else {
            Some(GridPos::new(tx as u16, ty as u16))
        }
    }

    fn xform(&self, rect: Rect) -> CanvasXform {
        CanvasXform {
            origin: egui::pos2(rect.left() + self.pan.x, rect.top() + self.pan.y),
            zoom: self.zoom,
        }
    }
}

#[derive(Clone)]
struct HitTarget {
    entity: SelectedEntity,
    world_rect: Rect,
    circle_radius: Option<f32>,
}

pub struct LabCanvas {
    pub camera: CameraState,
    pub alt_overlay: bool,
    pub show_room_stats: bool,
    pub highlighted_kind: Option<StationKind>,
    pub hover_tile: Option<GridPos>,
    pub hover_entity: Option<SelectedEntity>,
    pub active_tool: Option<BlueprintTool>,
    pub orientation: Orientation,
    pub drag_start_tile: Option<GridPos>,
    hit_targets: Vec<HitTarget>,
}

impl Default for LabCanvas {
    fn default() -> Self {
        Self {
            camera: CameraState::default(),
            alt_overlay: true,
            show_room_stats: false,
            highlighted_kind: None,
            hover_tile: None,
            hover_entity: None,
            active_tool: None,
            orientation: Orientation::South,
            drag_start_tile: None,
            hit_targets: Vec::new(),
        }
    }
}

impl LabCanvas {
    pub fn hit_test(&self, rect: Rect, screen: Pos2) -> Option<SelectedEntity> {
        let wx = (screen.x - rect.left() - self.camera.pan.x) / self.camera.zoom;
        let wy = (screen.y - rect.top() - self.camera.pan.y) / self.camera.zoom;
        let wp = egui::pos2(wx, wy);

        for pass in 0..4 {
            for target in self.hit_targets.iter().rev() {
                let matches_pass = matches!(
                    (&target.entity, pass),
                    (SelectedEntity::Sample(_), 0)
                        | (SelectedEntity::Worker(_), 1)
                        | (SelectedEntity::Tool(_), 2)
                        | (SelectedEntity::Station(_), 3)
                );
                if !matches_pass {
                    continue;
                }
                if let Some(r) = target.circle_radius {
                    if target.world_rect.center().distance_sq(wp) <= r * r {
                        return Some(target.entity.clone());
                    }
                } else if target.world_rect.contains(wp) {
                    return Some(target.entity.clone());
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        display_time_ms: u64,
        anim_phase: f32,
        diagnostics: &[ScenarioDiagnostic],
        interactive: bool,
    ) {
        if !self.camera.has_auto_centered {
            self.camera
                .center_map(rect, view.map.width, view.map.height);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0x12, 0x1a, 0x21));

        let xf = self.camera.xform(rect);
        if interactive {
            self.hit_targets.clear();
        }

        self.draw_floor_and_rooms(&painter, xf, view);
        draw_room_props(&painter, xf, view, TILE_PX, anim_phase);
        self.draw_room_labels(&painter, xf, view);
        self.draw_stockpile_zones(&painter, xf, view);
        self.draw_interaction_spots(&painter, xf, view, selected);
        self.draw_walls_and_doors(&painter, xf, view, display_time_ms);
        self.draw_stations(&painter, xf, view, selected, anim_phase, interactive);
        self.draw_station_world_overlays(&painter, xf, view);
        if self.alt_overlay {
            self.draw_alt_telemetry_overlay(&painter, xf, view);
        }
        self.draw_worker_paths(&painter, xf, view, selected, display_time_ms);
        self.draw_workers(
            &painter,
            xf,
            view,
            selected,
            display_time_ms,
            anim_phase,
            interactive,
        );
        self.draw_samples_layer(&painter, xf, view, selected, display_time_ms, interactive);

        if interactive {
            if self.active_tool.is_some() {
                self.draw_architect_ghost(&painter, xf, view);
            } else {
                self.draw_hover_bracket(&painter, xf);
            }
        }
        if !diagnostics.is_empty() {
            self.draw_diagnostics(&painter, xf, diagnostics);
        }
        self.draw_day_night_lighting(&painter, rect, xf, view, display_time_ms);
        if self.show_room_stats {
            self.draw_room_stats_overlay(&painter, xf, view);
        }
    }

    fn room_theme(role: &str) -> (Color32, Color32, &'static str) {
        match role {
            "materials_room" | "storage_room" => (
                Color32::from_rgb(0xb4, 0xbe, 0xc6),
                Color32::from_rgb(0xab, 0xb5, 0xbd),
                "MATERIALS",
            ),
            "cold_storage" => (
                Color32::from_rgb(0xb3, 0xc0, 0xc9),
                Color32::from_rgb(0xaa, 0xb7, 0xc0),
                "COLD STORAGE & PREP",
            ),
            "prep_room" | "prep_lab" | "lab_main" => (
                Color32::from_rgb(0xc0, 0xc7, 0xc0),
                Color32::from_rgb(0xb7, 0xbe, 0xb7),
                "SAMPLE PREP",
            ),
            "chrom_room" => (
                Color32::from_rgb(0xb2, 0xbd, 0xc4),
                Color32::from_rgb(0xa9, 0xb4, 0xbb),
                "CHROMATOGRAPHY",
            ),
            "purification_lab" => (
                Color32::from_rgb(0xb0, 0xbd, 0xc6),
                Color32::from_rgb(0xa7, 0xb4, 0xbd),
                "PURIFICATION & TFF",
            ),
            "corridor" => (
                Color32::from_rgb(0x8e, 0x9c, 0xa7),
                Color32::from_rgb(0x86, 0x94, 0x9f),
                "SHARED WORKFLOW",
            ),
            "archive_room" => (
                Color32::from_rgb(0xc5, 0xbb, 0xa8),
                Color32::from_rgb(0xbc, 0xb2, 0x9f),
                "PEOPLE & ARCHIVE",
            ),
            "analytics_room" => (
                Color32::from_rgb(0xae, 0xbc, 0xc6),
                Color32::from_rgb(0xa5, 0xb3, 0xbd),
                "ANALYTICAL",
            ),
            "analytics_lab" => (
                Color32::from_rgb(0xae, 0xbc, 0xc6),
                Color32::from_rgb(0xa5, 0xb3, 0xbd),
                "QC ANALYTICS",
            ),
            "cleaning_room" => (
                Color32::from_rgb(0xb5, 0xc1, 0xbb),
                Color32::from_rgb(0xac, 0xb8, 0xb2),
                "CIP & WASH",
            ),
            "clean_lab" => (
                Color32::from_rgb(0xb5, 0xc1, 0xbb),
                Color32::from_rgb(0xac, 0xb8, 0xb2),
                "CLEANING",
            ),
            "cafeteria_room" => (
                Color32::from_rgb(0xc7, 0xbb, 0xa6),
                Color32::from_rgb(0xbe, 0xb2, 0x9d),
                "CAFETERIA",
            ),
            "lounge_room" => (
                Color32::from_rgb(0xb9, 0xb4, 0xc4),
                Color32::from_rgb(0xb0, 0xab, 0xc0),
                "BREAK LOUNGE",
            ),
            "restroom" => (
                Color32::from_rgb(0xa8, 0xbf, 0xc2),
                Color32::from_rgb(0x9f, 0xb6, 0xb9),
                "RESTROOM",
            ),
            "lobby_room" => (
                Color32::from_rgb(0xb2, 0xba, 0xc1),
                Color32::from_rgb(0xa9, 0xb1, 0xb8),
                "LOBBY & ATTENDANCE",
            ),
            "contaminated_lab" => (
                Color32::from_rgb(0xc9, 0xb1, 0xab),
                Color32::from_rgb(0xc0, 0xa8, 0xa2),
                "CONTAMINATED MIX",
            ),
            "unassigned_room" => (
                Color32::from_rgb(0xb8, 0xc0, 0xc6),
                Color32::from_rgb(0xaf, 0xb7, 0xbd),
                "EXPANDED ROOM",
            ),
            _ => (
                Color32::from_rgb(0xb4, 0xbe, 0xc6),
                Color32::from_rgb(0xab, 0xb5, 0xbd),
                "",
            ),
        }
    }

    fn draw_floor_and_rooms(&self, painter: &egui::Painter, xf: CanvasXform, view: &WorldView) {
        let w = view.map.width as usize;
        let h = view.map.height as usize;

        // Ambient building drop shadow
        painter.rect_filled(
            xf.rect(6.0, 8.0, (w as f32) * TILE_PX, (h as f32) * TILE_PX),
            0.0,
            hex_rgba(0, 0, 0, 90),
        );

        let mut room_lookup = vec!["default".to_string(); w * h];
        for r in &view.map.rooms {
            let role = r.role_kind.clone().unwrap_or_else(|| r.room_id.clone());
            if !r.cells.is_empty() {
                for p in &r.cells {
                    let px = p.x as usize;
                    let py = p.y as usize;
                    if px < w && py < h {
                        room_lookup[py * w + px] = role.clone();
                    }
                }
            } else {
                for ry in r.y..r.y.saturating_add(r.height) {
                    for rx in r.x..r.x.saturating_add(r.width) {
                        let px = rx as usize;
                        let py = ry as usize;
                        if px < w && py < h {
                            room_lookup[py * w + px] = role.clone();
                        }
                    }
                }
            }
        }

        let mut outdoor_expansion_count = 0usize;
        for y in 0..h {
            for x in 0..w {
                let t = view.map.tiles[y * w + x];
                if t == TileKind::Wall {
                    continue;
                }
                let px = (x as f32) * TILE_PX;
                let py = (y as f32) * TILE_PX;
                let tr = xf.rect(px, py, TILE_PX, TILE_PX);

                if t == TileKind::Outdoor {
                    if x >= 34 && y + 1 < h {
                        outdoor_expansion_count += 1;
                    }
                    let is_walkway = y + 1 == h || x == 34;
                    let fill = if is_walkway {
                        if (x + y) % 2 == 0 {
                            Color32::from_rgb(0x50, 0x5c, 0x65)
                        } else {
                            Color32::from_rgb(0x4b, 0x57, 0x60)
                        }
                    } else if (x + y) % 2 == 0 {
                        Color32::from_rgb(0x34, 0x46, 0x3d)
                    } else {
                        Color32::from_rgb(0x30, 0x41, 0x38)
                    };
                    painter.rect_filled(tr, 0.0, fill);
                    painter.rect_stroke(
                        tr,
                        0.0,
                        Stroke::new(
                            0.8_f32,
                            if is_walkway {
                                hex_rgba(255, 255, 255, 16)
                            } else {
                                hex_rgba(134, 239, 172, 18)
                            },
                        ),
                    );
                    continue;
                }

                let (a, b, _) = Self::room_theme(&room_lookup[y * w + x]);
                painter.rect_filled(tr, 0.0, if (x + y) % 2 == 0 { a } else { b });
                painter.rect_stroke(tr, 0.0, Stroke::new(0.7_f32, hex_rgba(18, 28, 38, 20)));

                // Wall-cast ambient occlusion shadows on north & west floor edges
                if y > 0 && view.map.tiles[(y - 1) * w + x] == TileKind::Wall {
                    painter.rect_filled(
                        xf.rect(px, py, TILE_PX, 7.0),
                        0.0,
                        hex_rgba(15, 23, 32, 36),
                    );
                }
                if x > 0 && view.map.tiles[y * w + (x - 1)] == TileKind::Wall {
                    painter.rect_filled(
                        xf.rect(px, py, 5.0, TILE_PX),
                        0.0,
                        hex_rgba(15, 23, 32, 24),
                    );
                }
            }
        }

        if outdoor_expansion_count >= 16 && w > 35 && h > 3 {
            let ex_rect = xf.rect(
                34.0 * TILE_PX + 8.0,
                TILE_PX + 8.0,
                ((w - 34) as f32) * TILE_PX - 16.0,
                ((h - 3) as f32) * TILE_PX - 16.0,
            );
            draw_dashed_rect(
                painter,
                ex_rect,
                Stroke::new(xf.s(1.6).max(1.0), hex_rgba(134, 239, 172, 64)),
                xf.s(8.0).max(4.0),
                xf.s(6.0).max(3.0),
            );
            if xf.zoom >= 0.42 {
                painter.text(
                    xf.pt(34.0 * TILE_PX + 18.0, 2.0 * TILE_PX),
                    Align2::LEFT_CENTER,
                    "预留扩建区",
                    FontId::proportional((xf.s(12.0)).clamp(8.5, 16.0)),
                    hex_rgba(167, 243, 208, 124),
                );
                painter.text(
                    xf.pt(34.0 * TILE_PX + 18.0, 2.0 * TILE_PX + 13.0),
                    Align2::LEFT_CENTER,
                    "EXPANSION LOT (ARCHITECT)",
                    FontId::monospace((xf.s(9.0)).clamp(6.5, 13.0)),
                    hex_rgba(167, 243, 208, 124),
                );
            }
        }

        // Corridor centerline
        if let Some(corridor) = view
            .map
            .rooms
            .iter()
            .find(|r| r.room_id == "corridor" || r.role_kind.as_deref() == Some("corridor"))
        {
            let cy = ((corridor.y as f32) + (corridor.height as f32) * 0.5) * TILE_PX;
            let cx0 = (corridor.x as f32) * TILE_PX + 12.0;
            let cx1 = ((corridor.x + corridor.width) as f32) * TILE_PX - 12.0;
            draw_dashed_line(
                painter,
                &[xf.pt(cx0, cy), xf.pt(cx1, cy)],
                Stroke::new(xf.s(1.6).max(1.0), hex_rgba(255, 255, 255, 72)),
                xf.s(10.0).max(4.0),
                xf.s(8.0).max(4.0),
            );
            if xf.zoom >= 0.45 {
                painter.text(
                    xf.pt((cx0 + cx1) * 0.5, cy),
                    Align2::CENTER_CENTER,
                    "SHARED WORKFLOW CORRIDOR",
                    FontId::proportional((xf.s(11.0)).clamp(8.0, 14.0)),
                    hex_rgba(255, 255, 255, 58),
                );
            }
        }
    }

    fn draw_room_labels(&self, painter: &egui::Painter, xf: CanvasXform, view: &WorldView) {
        if xf.zoom < 0.42 {
            return;
        }
        for r in &view.map.rooms {
            if r.room_id == "corridor" || r.role_kind.as_deref() == Some("corridor") {
                continue;
            }
            let anchor = r.cells.first().copied().unwrap_or(GridPos::new(r.x, r.y));
            let rx = (anchor.x as f32) * TILE_PX + 8.0;
            let ry = (anchor.y as f32) * TILE_PX + 8.0;
            let role = r.role_kind.as_deref().unwrap_or(r.room_id.as_str());
            let (_, _, role_en) = Self::room_theme(role);
            painter.text(
                xf.pt(rx, ry),
                Align2::LEFT_TOP,
                &r.name_zh,
                FontId::proportional((xf.s(12.0)).clamp(8.5, 16.0)),
                hex_rgba(38, 49, 60, 210),
            );
            if !role_en.is_empty() && xf.zoom >= 0.55 {
                painter.text(
                    xf.pt(rx, ry + 13.0),
                    Align2::LEFT_TOP,
                    role_en,
                    FontId::monospace((xf.s(8.5)).clamp(6.5, 12.0)),
                    hex_rgba(42, 54, 65, 118),
                );
            }
        }
    }

    fn draw_stockpile_zones(&self, painter: &egui::Painter, xf: CanvasXform, view: &WorldView) {
        let prep_mat = view.materials.first();
        for st in &view.stations {
            if !matches!(st.kind, StationKind::Storage | StationKind::Archive)
                || st.footprint.is_empty()
            {
                continue;
            }
            let (min_x, max_x, min_y, max_y) = footprint_bounds(&st.footprint);
            let zx = (min_x as f32 - 0.3) * TILE_PX;
            let zy = (min_y as f32 - 0.3) * TILE_PX;
            let zw = ((max_x - min_x + 1) as f32 + 0.6) * TILE_PX;
            let zh = ((max_y - min_y + 1) as f32 + 0.6) * TILE_PX;

            let border = if st.kind == StationKind::Storage {
                hex_rgba(20, 184, 166, 112)
            } else {
                hex_rgba(234, 179, 8, 112)
            };
            draw_dashed_rect(
                painter,
                xf.rect(zx, zy, zw, zh),
                Stroke::new(xf.s(1.5).max(1.0), border),
                xf.s(6.0).max(3.0),
                xf.s(4.0).max(2.0),
            );

            if xf.zoom >= 0.45 {
                let label = if st.kind == StationKind::Storage {
                    if let Some(m) = prep_mat {
                        format!(
                            "储藏区 · {}/{}",
                            m.shelf_reservable, m.shelf_available_total
                        )
                    } else {
                        "储藏区 · -".to_string()
                    }
                } else {
                    format!(
                        "归档区 · {}/{}",
                        st.archived_count,
                        st.archive_capacity
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "-".to_string())
                    )
                };
                let pill_bg = if st.kind == StationKind::Storage {
                    hex_rgba(15, 118, 110, 200)
                } else {
                    hex_rgba(161, 98, 7, 204)
                };
                let char_w = label
                    .chars()
                    .map(|c| if c.is_ascii() { 5.8 } else { 9.5 })
                    .sum::<f32>()
                    + 10.0;
                let pr = xf.rect(zx + 4.0, zy - 9.0, char_w, 15.0);
                painter.rect_filled(pr, Rounding::same(xf.s(2.0)), pill_bg);
                painter.text(
                    pr.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    FontId::proportional((xf.s(9.5)).clamp(7.5, 13.0)),
                    Color32::from_rgb(0xf8, 0xfa, 0xfc),
                );
            }
        }
    }

    fn draw_interaction_spots(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
    ) {
        for st in &view.stations {
            let cx = (st.entry_pos.x as f32) * TILE_PX + TILE_PX * 0.5;
            let cy = (st.entry_pos.y as f32) * TILE_PX + TILE_PX * 0.5;
            let is_active = st.slot_kind == "manual_loading"
                || st.cleanliness_kind == "cleaning_in_progress"
                || !st.facility_occupants.is_empty()
                || st.reserved_by.is_some();
            let is_sel = selected == Some(&SelectedEntity::Station(st.id.clone()));

            let ring_col = if is_sel {
                hex_rgba(56, 189, 248, 217)
            } else if is_active {
                hex_rgba(250, 204, 21, 140)
            } else {
                hex_rgba(255, 255, 255, 64)
            };
            let pt = xf.pt(cx, cy);
            painter.circle_stroke(
                pt,
                xf.s(10.0),
                Stroke::new(xf.s(if is_sel { 2.0 } else { 1.2 }).max(0.8), ring_col),
            );
            painter.circle_filled(
                pt,
                xf.s(2.2),
                if is_active {
                    hex_rgba(250, 204, 21, 178)
                } else {
                    hex_rgba(255, 255, 255, 82)
                },
            );
        }
    }

    fn draw_walls_and_doors(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        display_time_ms: u64,
    ) {
        let w = view.map.width as usize;
        let h = view.map.height as usize;
        let active_worker_pts: Vec<(f32, f32)> = view
            .workers
            .iter()
            .filter(|wk| wk.attendance.as_deref() != Some("off_site"))
            .map(|wk| self.worker_tile_pos(wk, display_time_ms))
            .collect();

        for y in 0..h {
            for x in 0..w {
                let t = view.map.tiles[y * w + x];
                let px = (x as f32) * TILE_PX;
                let py = (y as f32) * TILE_PX;
                if t == TileKind::Wall {
                    let wall_below = y + 1 < h && view.map.tiles[(y + 1) * w + x] == TileKind::Wall;
                    draw_bevel_wall_tile(painter, xf, px, py, TILE_PX, wall_below);
                } else if t == TileKind::Door {
                    let horizontal_wall =
                        x > 0 && view.map.tiles[y * w + (x - 1)] == TileKind::Wall;
                    let mut min_dist = 999.0_f32;
                    for (wx, wy) in &active_worker_pts {
                        let d = ((wx - (x as f32)).powi(2) + (wy - (y as f32)).powi(2)).sqrt();
                        if d < min_dist {
                            min_dist = d;
                        }
                    }
                    let open_ratio = if min_dist <= 1.65 {
                        ((1.65 - min_dist) / 0.85).min(1.0)
                    } else {
                        0.0
                    };
                    draw_sliding_door_tile(
                        painter,
                        xf,
                        px,
                        py,
                        TILE_PX,
                        horizontal_wall,
                        open_ratio,
                    );
                }
            }
        }
    }

    fn draw_stations(
        &mut self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        anim_phase: f32,
        interactive: bool,
    ) {
        let shelf_ratio = if let Some(mat) = view.materials.first() {
            if mat.total_received > 0 {
                (mat.shelf_available_total as f32) / ((mat.total_received.max(4)) as f32)
            } else {
                0.0
            }
        } else {
            0.0
        };

        for st in &view.stations {
            if st.footprint.is_empty() {
                continue;
            }
            let (min_x, max_x, min_y, max_y) = footprint_bounds(&st.footprint);
            let bx = (min_x as f32) * TILE_PX + 4.0;
            let by = (min_y as f32) * TILE_PX + 4.0;
            let bw = ((max_x - min_x + 1) as f32) * TILE_PX - 8.0;
            let bh = ((max_y - min_y + 1) as f32) * TILE_PX - 8.0;

            let is_sel = selected == Some(&SelectedEntity::Station(st.id.clone()));
            let is_hl = self.highlighted_kind == Some(st.kind);

            draw_station_sprite(
                painter,
                xf,
                st,
                bx,
                by,
                bw,
                bh,
                is_sel,
                is_hl,
                shelf_ratio,
                &view.tools,
                anim_phase,
            );

            if interactive {
                self.hit_targets.push(HitTarget {
                    entity: SelectedEntity::Station(st.id.clone()),
                    world_rect: Rect::from_min_size(egui::pos2(bx, by), egui::vec2(bw, bh)),
                    circle_radius: None,
                });
                if st.kind == StationKind::ToolDock {
                    for t in &view.tools {
                        if t.state_kind == "docked" && t.dock_station_id == st.id {
                            self.hit_targets.push(HitTarget {
                                entity: SelectedEntity::Tool(t.id.clone()),
                                world_rect: Rect::from_min_size(
                                    egui::pos2(bx + bw * 0.72, by + 6.0),
                                    egui::vec2(bw * 0.25, bh - 12.0),
                                ),
                                circle_radius: None,
                            });
                        }
                    }
                }
            }
        }
    }

    fn draw_station_world_overlays(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
    ) {
        for st in &view.stations {
            if !matches!(
                st.kind,
                StationKind::BufferPrep
                    | StationKind::Prep
                    | StationKind::Centrifuge
                    | StationKind::Chromatography
                    | StationKind::Tff
                    | StationKind::Analytics
            ) || st.footprint.is_empty()
            {
                continue;
            }
            let (min_x, max_x, min_y, max_y) = footprint_bounds(&st.footprint);
            let bx = (min_x as f32) * TILE_PX + 4.0;
            let by = (min_y as f32) * TILE_PX + 4.0;
            let bw = ((max_x - min_x + 1) as f32) * TILE_PX - 8.0;
            let bh = ((max_y - min_y + 1) as f32) * TILE_PX - 8.0;

            if let (Some(tot), Some(rem)) = (st.operation_total_ms, st.operation_remaining_ms)
                && tot > 0
            {
                let ratio = (1.0 - (rem as f32 / tot as f32)).clamp(0.0, 1.0);
                let bar_w = bw - 14.0;
                let bar_x = bx + 7.0;
                let bar_y = by + bh - 8.0;
                painter.rect_filled(
                    xf.rect(bar_x, bar_y, bar_w, 5.0),
                    0.0,
                    Color32::from_rgb(0x0f, 0x17, 0x2a),
                );
                let fill_col = match st.operation_kind {
                    Some(sim_core::jobs::OperationKind::Cleaning) => {
                        Color32::from_rgb(0xfd, 0xe0, 0x47)
                    }
                    Some(sim_core::jobs::OperationKind::AutoStage) => {
                        Color32::from_rgb(0x22, 0xc5, 0x5e)
                    }
                    _ => Color32::from_rgb(0x38, 0xbd, 0xf8),
                };
                painter.rect_filled(
                    xf.rect(
                        bar_x + 1.0,
                        bar_y + 1.0,
                        ((bar_w - 2.0) * ratio).max(1.0),
                        3.0,
                    ),
                    0.0,
                    fill_col,
                );
            }

            if xf.zoom >= 0.45 {
                if st.faulted {
                    painter.rect_filled(
                        xf.rect(bx + 7.0, by + bh - 15.0, bw - 14.0, 5.0),
                        0.0,
                        Color32::from_rgb(0x7f, 0x1d, 0x1d),
                    );
                    painter.rect_filled(
                        xf.rect(bx + 8.0, by + bh - 14.0, bw - 16.0, 3.0),
                        0.0,
                        Color32::from_rgb(0xf8, 0x71, 0x71),
                    );
                    draw_pill_tag(
                        painter,
                        xf,
                        bx + bw * 0.5,
                        by - 9.0,
                        "[故障停机]",
                        Color32::from_rgb(0xb9, 0x1c, 0x1c),
                        Color32::from_rgb(0xfe, 0xe2, 0xe2),
                    );
                } else if st.slot_kind == "output_ready" {
                    draw_pill_tag(
                        painter,
                        xf,
                        bx + bw * 0.5,
                        by - 9.0,
                        "[满槽 1/1]",
                        Color32::from_rgb(0xb4, 0x53, 0x09),
                        Color32::from_rgb(0xfe, 0xf3, 0xc7),
                    );
                } else if st.cleanliness_kind == "dirty" {
                    draw_pill_tag(
                        painter,
                        xf,
                        bx + bw * 0.5,
                        by - 9.0,
                        "[待清洁]",
                        Color32::from_rgb(0x78, 0x35, 0x0f),
                        Color32::from_rgb(0xfd, 0xe6, 0x8a),
                    );
                } else if st.cleanliness_kind == "waiting_tool_return" {
                    draw_pill_tag(
                        painter,
                        xf,
                        bx + bw * 0.5,
                        by - 9.0,
                        "归还清洁工具",
                        Color32::from_rgb(0x92, 0x40, 0x0e),
                        Color32::from_rgb(0xfe, 0xf3, 0xc7),
                    );
                }
            }
        }
    }

    fn draw_alt_telemetry_overlay(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
    ) {
        let mut st_center: HashMap<String, (f32, f32)> = HashMap::new();
        for st in &view.stations {
            if st.footprint.is_empty() {
                continue;
            }
            let (min_x, max_x, min_y, max_y) = footprint_bounds(&st.footprint);
            st_center.insert(
                st.id.as_str().to_string(),
                (
                    ((min_x + max_x + 1) as f32) * 0.5 * TILE_PX,
                    ((min_y + max_y + 1) as f32) * 0.5 * TILE_PX,
                ),
            );
        }
        let mut wk_center: HashMap<String, (f32, f32)> = HashMap::new();
        for w in &view.workers {
            wk_center.insert(
                w.id.as_str().to_string(),
                (
                    (w.pos.x as f32) * TILE_PX + TILE_PX * 0.5,
                    (w.pos.y as f32) * TILE_PX + TILE_PX * 0.5,
                ),
            );
        }

        if xf.zoom >= 0.45 {
            for st in &view.stations {
                let tag = match st.kind {
                    StationKind::BufferPrep => Some("配液"),
                    StationKind::Prep => Some("制备"),
                    StationKind::Centrifuge => Some("离心"),
                    StationKind::Chromatography => Some("层析"),
                    StationKind::Tff => Some("超滤"),
                    StationKind::Analytics => Some("分析"),
                    _ => None,
                };
                if let (Some(lbl), Some(fp0)) = (tag, st.footprint.first()) {
                    let tx = (fp0.x as f32) * TILE_PX + 24.0;
                    let ty = (fp0.y as f32) * TILE_PX + 5.0;
                    let tr = xf.rect(tx, ty, 32.0, 13.0);
                    painter.rect_filled(tr, Rounding::same(xf.s(2.0)), hex_rgba(15, 23, 42, 199));
                    painter.text(
                        tr.center(),
                        Align2::CENTER_CENTER,
                        lbl,
                        FontId::proportional((xf.s(8.5)).clamp(7.0, 13.0)),
                        Color32::from_rgb(0xba, 0xe6, 0xfd),
                    );
                }
            }
        }

        // Reservation Bezier arcs
        for res in &view.reservations {
            let Some(ref wid) = res.worker_id else {
                continue;
            };
            if !matches!(
                res.target_kind.as_str(),
                "station_capacity" | "station_clean" | "shared_tool"
            ) {
                continue;
            }
            let Some(&(fx, fy)) = wk_center.get(wid.as_str()) else {
                continue;
            };
            let to = st_center.get(&res.target_id).copied().or_else(|| {
                if res.target_kind == "shared_tool" {
                    view.tools
                        .iter()
                        .find(|t| t.id.as_str() == res.target_id)
                        .and_then(|t| st_center.get(t.dock_station_id.as_str()).copied())
                } else {
                    None
                }
            });
            let Some((tx, ty)) = to else {
                continue;
            };
            let col = if matches!(res.target_kind.as_str(), "station_clean" | "shared_tool") {
                hex_rgba(250, 204, 21, 145)
            } else {
                hex_rgba(56, 189, 248, 145)
            };
            draw_quadratic_curve(
                painter,
                xf.pt(fx, fy),
                xf.pt((fx + tx) * 0.5, (fy + ty) * 0.5 - 22.0),
                xf.pt(tx, ty),
                Stroke::new(xf.s(1.6).max(1.0), col),
            );
        }

        // Downstream backpressure arrows
        for up in &view.stations {
            if up.slot_kind != "output_ready" {
                continue;
            }
            let next_kind = match up.kind {
                StationKind::BufferPrep => Some(StationKind::Prep),
                StationKind::Prep => Some(StationKind::Centrifuge),
                StationKind::Centrifuge => Some(StationKind::Chromatography),
                StationKind::Chromatography => Some(StationKind::Tff),
                StationKind::Tff => Some(StationKind::Analytics),
                _ => None,
            };
            let Some(nk) = next_kind else {
                continue;
            };
            let downs: Vec<&StationView> = view.stations.iter().filter(|s| s.kind == nk).collect();
            if downs.is_empty() {
                continue;
            }
            let all_blocked = downs.iter().all(|d| {
                d.availability != StationAvailability::Active
                    || d.slot_kind != "empty"
                    || d.cleanliness_kind != "clean"
                    || d.faulted
            });
            if !all_blocked {
                continue;
            }
            if let (Some(&(fx, fy)), Some(&(tx, ty))) = (
                st_center.get(up.id.as_str()),
                st_center.get(downs[0].id.as_str()),
            ) {
                draw_arrow(painter, xf, fx, fy, tx, ty, hex_rgba(245, 158, 11, 217));
            }
        }
    }

    fn worker_tile_pos(&self, w: &WorkerView, display_time_ms: u64) -> (f32, f32) {
        if let Some(m) = &w.motion {
            let span = m.arrives_at_ms.0.saturating_sub(m.starts_at_ms.0);
            if span > 0 {
                let t = ((display_time_ms.saturating_sub(m.starts_at_ms.0)) as f32 / (span as f32))
                    .clamp(0.0, 1.0);
                let x = (m.from.x as f32) + ((m.to.x as f32) - (m.from.x as f32)) * t;
                let y = (m.from.y as f32) + ((m.to.y as f32) - (m.from.y as f32)) * t;
                return (x, y);
            }
        }
        (w.pos.x as f32, w.pos.y as f32)
    }

    fn worker_visual_px(&self, w: &WorkerView, display_time_ms: u64) -> (f32, f32) {
        let (gx, gy) = self.worker_tile_pos(w, display_time_ms);
        (gx * TILE_PX + TILE_PX * 0.5, gy * TILE_PX + TILE_PX * 0.5)
    }

    fn worker_facing(
        &self,
        w: &WorkerView,
        station_map: &HashMap<&str, &StationView>,
    ) -> Orientation {
        if let Some(m) = &w.motion {
            let dx = (m.to.x as i32) - (m.from.x as i32);
            let dy = (m.to.y as i32) - (m.from.y as i32);
            if dx.abs() >= dy.abs() && dx != 0 {
                return if dx > 0 {
                    Orientation::East
                } else {
                    Orientation::West
                };
            }
            if dy != 0 {
                return if dy > 0 {
                    Orientation::South
                } else {
                    Orientation::North
                };
            }
        }
        if let Some(ref tid) = w.target_station_id
            && let Some(st) = station_map.get(tid.as_str())
            && !st.footprint.is_empty()
        {
            let (min_x, max_x, min_y, max_y) = footprint_bounds(&st.footprint);
            let cx = ((min_x + max_x) as f32) * 0.5;
            let cy = ((min_y + max_y) as f32) * 0.5;
            let dx = cx - (w.pos.x as f32);
            let dy = cy - (w.pos.y as f32);
            if dy.abs() >= dx.abs() {
                return if dy < 0.0 {
                    Orientation::North
                } else {
                    Orientation::South
                };
            }
            return if dx > 0.0 {
                Orientation::East
            } else {
                Orientation::West
            };
        }
        Orientation::South
    }

    fn draw_worker_paths(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        display_time_ms: u64,
    ) {
        for w in &view.workers {
            let Some(m) = &w.motion else {
                continue;
            };
            if m.path.len() < 2 {
                continue;
            }
            let is_sel = selected == Some(&SelectedEntity::Worker(w.id.clone()));
            if !self.alt_overlay && !is_sel {
                continue;
            }
            let (cur_x, cur_y) = self.worker_visual_px(w, display_time_ms);
            let mut pts = vec![xf.pt(cur_x, cur_y)];
            for pt in m.path.iter().skip(m.path_index) {
                pts.push(xf.pt(
                    (pt.x as f32) * TILE_PX + TILE_PX * 0.5,
                    (pt.y as f32) * TILE_PX + TILE_PX * 0.5,
                ));
            }
            if pts.len() >= 2 {
                draw_dashed_line(
                    painter,
                    &pts,
                    Stroke::new(
                        xf.s(if is_sel { 2.4 } else { 1.5 }).max(1.0),
                        if is_sel {
                            hex_rgba(250, 204, 21, 217)
                        } else {
                            hex_rgba(255, 255, 255, 115)
                        },
                    ),
                    xf.s(5.0).max(2.5),
                    xf.s(4.0).max(2.0),
                );
                if let Some(&goal) = pts.last() {
                    painter.circle_filled(
                        goal,
                        xf.s(3.5),
                        if is_sel {
                            Color32::from_rgb(0xfa, 0xcc, 0x15)
                        } else {
                            Color32::from_rgb(0xe2, 0xe8, 0xf0)
                        },
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_workers(
        &mut self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        display_time_ms: u64,
        anim_phase: f32,
        interactive: bool,
    ) {
        let station_map: HashMap<&str, &StationView> =
            view.stations.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut seen: BTreeMap<(i32, i32), usize> = BTreeMap::new();

        for w in &view.workers {
            let (base_x, base_y) = self.worker_visual_px(w, display_time_ms);
            let cell_key = (
                (base_x / 10.0).round() as i32,
                (base_y / 10.0).round() as i32,
            );
            let dup = *seen.get(&cell_key).unwrap_or(&0);
            seen.insert(cell_key, dup + 1);
            let cx = base_x + if dup.is_multiple_of(2) { 0.0 } else { 12.0 };
            let cy = base_y + if dup > 1 { 10.0 } else { 0.0 };
            let is_sel = selected == Some(&SelectedEntity::Worker(w.id.clone()));
            let bob = if w.motion.is_some() {
                ((display_time_ms as f32) / 90.0).sin() * 1.8
            } else {
                0.0
            };
            let facing = self.worker_facing(w, &station_map);

            crate::sprites::draw_worker_pawn(
                painter, xf, w, cx, cy, facing, is_sel, anim_phase, bob,
            );

            if interactive {
                if w.attendance.as_deref() != Some("off_site") {
                    self.hit_targets.push(HitTarget {
                        entity: SelectedEntity::Worker(w.id.clone()),
                        world_rect: Rect::from_center_size(
                            egui::pos2(cx, cy),
                            egui::vec2(28.0, 32.0),
                        ),
                        circle_radius: Some(16.0),
                    });
                }
                if let Some(ref tid) = w.carried_tool {
                    self.hit_targets.push(HitTarget {
                        entity: SelectedEntity::Tool(tid.clone()),
                        world_rect: Rect::from_min_size(
                            egui::pos2(cx + 7.0, cy - 2.0),
                            egui::vec2(12.0, 14.0),
                        ),
                        circle_radius: None,
                    });
                }
            }
        }
    }

    fn draw_samples_layer(
        &mut self,
        painter: &egui::Painter,
        xf: CanvasXform,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        display_time_ms: u64,
        interactive: bool,
    ) {
        let station_map: HashMap<&str, &StationView> =
            view.stations.iter().map(|s| (s.id.as_str(), s)).collect();
        let worker_map: HashMap<&str, &WorkerView> =
            view.workers.iter().map(|w| (w.id.as_str(), w)).collect();

        let mut stored_buckets: BTreeMap<String, Vec<&sim_core::view::SampleView>> =
            BTreeMap::new();
        let mut archived_buckets: BTreeMap<String, Vec<&sim_core::view::SampleView>> =
            BTreeMap::new();

        for smp in &view.samples {
            let short_tag = smp.id.0.to_string();
            let short_label = format!("S{short_tag}");
            let is_sel = selected == Some(&SelectedEntity::Sample(smp.id));
            match smp.location_kind.as_str() {
                "stored" => {
                    stored_buckets
                        .entry(smp.holder_id.clone())
                        .or_default()
                        .push(smp);
                }
                "archived" => {
                    archived_buckets
                        .entry(smp.holder_id.clone())
                        .or_default()
                        .push(smp);
                }
                "on_station" => {
                    if let Some(st) = station_map.get(smp.holder_id.as_str())
                        && !st.footprint.is_empty()
                    {
                        let (_, max_x, min_y, _) = footprint_bounds(&st.footprint);
                        let sx = ((max_x + 1) as f32) * TILE_PX - 14.0;
                        let sy = (min_y as f32) * TILE_PX + 10.0;
                        draw_sample_vial_badge(painter, xf, sx, sy, &short_label, is_sel, false);
                        if interactive {
                            self.hit_targets.push(HitTarget {
                                entity: SelectedEntity::Sample(smp.id),
                                world_rect: Rect::from_center_size(
                                    egui::pos2(sx, sy),
                                    egui::vec2(24.0, 24.0),
                                ),
                                circle_radius: Some(14.0),
                            });
                        }
                    }
                }
                "carried" => {
                    if let Some(w) = worker_map.get(smp.holder_id.as_str()) {
                        let (wx, wy) = self.worker_visual_px(w, display_time_ms);
                        let sx = wx + 13.0;
                        let sy = wy - 10.0;
                        draw_sample_vial_badge(painter, xf, sx, sy, &short_label, is_sel, false);
                        if interactive {
                            self.hit_targets.push(HitTarget {
                                entity: SelectedEntity::Sample(smp.id),
                                world_rect: Rect::from_center_size(
                                    egui::pos2(sx, sy),
                                    egui::vec2(24.0, 24.0),
                                ),
                                circle_radius: Some(14.0),
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        for (st_id, list) in stored_buckets.into_iter().chain(archived_buckets) {
            let Some(st) = station_map.get(st_id.as_str()) else {
                continue;
            };
            if st.footprint.is_empty() {
                continue;
            }
            let (min_x, _, _, max_y) = footprint_bounds(&st.footprint);
            for (idx, smp) in list.into_iter().take(8).enumerate() {
                let sx = (min_x as f32) * TILE_PX + 10.0 + (idx as f32) * 18.0;
                let sy = ((max_y + 1) as f32) * TILE_PX + 2.0;
                let is_sel = selected == Some(&SelectedEntity::Sample(smp.id));
                let short_label = format!("S{}", smp.id.0);
                draw_sample_vial_badge(painter, xf, sx, sy, &short_label, is_sel, true);
                if interactive {
                    self.hit_targets.push(HitTarget {
                        entity: SelectedEntity::Sample(smp.id),
                        world_rect: Rect::from_center_size(
                            egui::pos2(sx, sy),
                            egui::vec2(18.0, 18.0),
                        ),
                        circle_radius: Some(10.0),
                    });
                }
            }
        }
    }

    fn draw_architect_ghost(&self, painter: &egui::Painter, xf: CanvasXform, view: &WorldView) {
        let (Some(tool), Some(hover)) = (self.active_tool, self.hover_tile) else {
            return;
        };
        match tool {
            BlueprintTool::Tile(..) => {
                let start = self.drag_start_tile.unwrap_or(hover);
                let x0 = start.x.min(hover.x);
                let x1 = start.x.max(hover.x);
                let y0 = start.y.min(hover.y);
                let y1 = start.y.max(hover.y);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let tr = xf.rect(
                            (x as f32) * TILE_PX + 1.0,
                            (y as f32) * TILE_PX + 1.0,
                            TILE_PX - 2.0,
                            TILE_PX - 2.0,
                        );
                        painter.rect_filled(tr, 0.0, hex_rgba(74, 222, 128, 70));
                        painter.rect_stroke(
                            tr,
                            0.0,
                            Stroke::new(1.5_f32, Color32::from_rgb(74, 222, 128)),
                        );
                    }
                }
            }
            BlueprintTool::Station(kind, label) => {
                let (fp, ep) = kind.blueprint_geometry(hover, self.orientation);
                let ok = is_placement_locally_valid(view, kind, hover, self.orientation);
                let stroke = if ok {
                    Color32::from_rgb(74, 222, 128)
                } else {
                    Color32::from_rgb(248, 113, 113)
                };
                let fill = if ok {
                    hex_rgba(74, 222, 128, 70)
                } else {
                    hex_rgba(248, 113, 113, 85)
                };
                for p in fp {
                    let tr = xf.rect(
                        (p.x as f32) * TILE_PX + 2.0,
                        (p.y as f32) * TILE_PX + 2.0,
                        TILE_PX - 4.0,
                        TILE_PX - 4.0,
                    );
                    painter.rect_filled(tr, 1.0, fill);
                    painter.rect_stroke(tr, 1.0, Stroke::new(1.5_f32, stroke));
                }
                let ex = (ep.x as f32) * TILE_PX + TILE_PX * 0.5;
                let ey = (ep.y as f32) * TILE_PX + TILE_PX * 0.5;
                painter.circle_stroke(
                    xf.pt(ex, ey),
                    xf.s(11.0).max(5.0),
                    Stroke::new(2.0_f32, Color32::WHITE),
                );
                draw_nameplate(
                    painter,
                    xf,
                    ex,
                    ey - 18.0,
                    &format!("{label} · {} [R]", orientation_label_zh(self.orientation)),
                    if ok {
                        Color32::from_rgb(0x14, 0x53, 0x2d)
                    } else {
                        Color32::from_rgb(0x7f, 0x1d, 0x1d)
                    },
                );
            }
            BlueprintTool::Demolish => {
                let tr = xf.rect(
                    (hover.x as f32) * TILE_PX + 3.0,
                    (hover.y as f32) * TILE_PX + 3.0,
                    TILE_PX - 6.0,
                    TILE_PX - 6.0,
                );
                painter.rect_stroke(
                    tr,
                    1.0,
                    Stroke::new(2.2_f32, Color32::from_rgb(248, 113, 113)),
                );
            }
        }
    }

    fn draw_hover_bracket(&self, painter: &egui::Painter, xf: CanvasXform) {
        let Some(ent) = &self.hover_entity else {
            return;
        };
        let Some(target) = self.hit_targets.iter().find(|t| &t.entity == ent) else {
            return;
        };
        let (x, y, w, h) = if let Some(r) = target.circle_radius {
            let c = target.world_rect.center();
            (c.x - r, c.y - r, r * 2.0, r * 2.0)
        } else {
            (
                target.world_rect.left(),
                target.world_rect.top(),
                target.world_rect.width(),
                target.world_rect.height(),
            )
        };
        let seg = w.min(h).mul_add(0.28, 0.0).min(8.0);
        let st = Stroke::new(xf.s(1.8).max(1.2), hex_rgba(248, 250, 252, 217));
        // 4 corner brackets
        painter.line_segment([xf.pt(x, y + seg), xf.pt(x, y)], st);
        painter.line_segment([xf.pt(x, y), xf.pt(x + seg, y)], st);
        painter.line_segment([xf.pt(x + w - seg, y), xf.pt(x + w, y)], st);
        painter.line_segment([xf.pt(x + w, y), xf.pt(x + w, y + seg)], st);
        painter.line_segment([xf.pt(x + w, y + h - seg), xf.pt(x + w, y + h)], st);
        painter.line_segment([xf.pt(x + w - seg, y + h), xf.pt(x + w, y + h)], st);
        painter.line_segment([xf.pt(x, y + h - seg), xf.pt(x, y + h)], st);
        painter.line_segment([xf.pt(x, y + h), xf.pt(x + seg, y + h)], st);
    }

    fn draw_diagnostics(
        &self,
        painter: &egui::Painter,
        xf: CanvasXform,
        diagnostics: &[ScenarioDiagnostic],
    ) {
        for d in diagnostics {
            if let Some(p) = d.pos {
                let x = (p.x as f32) * TILE_PX;
                let y = (p.y as f32) * TILE_PX;
                let tr = xf.rect(x + 2.0, y + 2.0, TILE_PX - 4.0, TILE_PX - 4.0);
                painter.rect_filled(tr, 1.0, hex_rgba(239, 68, 68, 56));
                painter.rect_stroke(
                    tr,
                    1.0,
                    Stroke::new(2.2_f32, Color32::from_rgb(0xef, 0x44, 0x44)),
                );
                let st = Stroke::new(2.0_f32, Color32::from_rgb(0xef, 0x44, 0x44));
                painter.line_segment(
                    [
                        xf.pt(x + 8.0, y + 8.0),
                        xf.pt(x + TILE_PX - 8.0, y + TILE_PX - 8.0),
                    ],
                    st,
                );
                painter.line_segment(
                    [
                        xf.pt(x + TILE_PX - 8.0, y + 8.0),
                        xf.pt(x + 8.0, y + TILE_PX - 8.0),
                    ],
                    st,
                );
            }
        }
    }

    fn draw_day_night_lighting(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        xf: CanvasXform,
        view: &WorldView,
        display_time_ms: u64,
    ) {
        let Some(cal) = &view.calendar else {
            return;
        };
        if cal.ambient_light_permille >= 980 {
            return;
        }
        let darkness =
            ((((1000 - cal.ambient_light_permille) as f32) / 1000.0) * 0.45).clamp(0.0, 0.35);
        if darkness <= 0.02 {
            return;
        }
        let active_worker_pts: Vec<(f32, f32)> = view
            .workers
            .iter()
            .filter(|w| w.attendance.as_deref() != Some("off_site"))
            .map(|w| self.worker_tile_pos(w, display_time_ms))
            .collect();

        // Dim outdoor tiles + unlit rooms softly while preserving interior readability
        painter.rect_filled(rect, 0.0, hex_rgba(9, 17, 34, (darkness * 140.0) as u8));
        for room in &view.map.rooms {
            let has_worker = active_worker_pts.iter().any(|(wx, wy)| {
                let tx = wx.floor() as i32;
                let ty = wy.floor() as i32;
                tx >= room.x as i32
                    && tx < (room.x + room.width) as i32
                    && ty >= room.y as i32
                    && ty < (room.y + room.height) as i32
            });
            let has_machine = view.stations.iter().any(|st| {
                st.room_id.as_deref() == Some(room.room_id.as_str())
                    && (matches!(st.slot_kind.as_str(), "auto_running" | "manual_loading")
                        || matches!(
                            st.kind,
                            StationKind::Timeclock | StationKind::Storage | StationKind::Archive
                        ))
            });
            if has_worker || has_machine {
                painter.rect_filled(
                    xf.rect(
                        (room.x as f32) * TILE_PX,
                        (room.y as f32) * TILE_PX,
                        (room.width as f32) * TILE_PX,
                        (room.height as f32) * TILE_PX,
                    ),
                    0.0,
                    hex_rgba(255, 248, 220, 14),
                );
            }
        }
    }

    fn draw_room_stats_overlay(&self, painter: &egui::Painter, xf: CanvasXform, view: &WorldView) {
        for r in &view.map.rooms {
            if r.cleanliness_score.is_none() && r.room_id == "corridor" {
                continue;
            }
            let Some(score) = r.cleanliness_score else {
                continue;
            };
            let cx = ((r.x as f32) + (r.width as f32) * 0.5) * TILE_PX;
            let cy = ((r.y as f32) + 0.7) * TILE_PX;
            let mult_pm = r.work_speed_permille.unwrap_or(1000);
            let mult = (mult_pm as f32) / 1000.0;
            let text = format!("{} · 洁净 {:+} · 工速 ×{:.2}", r.name_zh, score, mult);
            let bg = if mult_pm < 1000 {
                hex_rgba(127, 29, 29, 230)
            } else if mult_pm > 1000 {
                hex_rgba(20, 83, 45, 224)
            } else {
                hex_rgba(30, 41, 59, 217)
            };
            draw_nameplate(painter, xf, cx, cy, &text, bg);
        }
    }
}

fn footprint_bounds(footprint: &[GridPos]) -> (u16, u16, u16, u16) {
    let mut min_x = footprint[0].x;
    let mut max_x = min_x;
    let mut min_y = footprint[0].y;
    let mut max_y = min_y;
    for p in footprint {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    (min_x, max_x, min_y, max_y)
}

pub fn draw_minimap_preview(
    ui: &mut egui::Ui,
    view: &WorldView,
    diagnostics: &[ScenarioDiagnostic],
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut canvas = LabCanvas {
        alt_overlay: false,
        ..Default::default()
    };
    canvas
        .camera
        .center_map(rect, view.map.width, view.map.height);
    canvas.render(ui, rect, view, None, 0, 0.0, diagnostics, false);
}
