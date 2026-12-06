use crate::assets::{is_placement_locally_valid, orientation_label_zh};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::ids::{OrderId, SampleId, StationId, ToolId, WorkerId};
use sim_core::policy::ScenarioDiagnostic;
use sim_core::scenario::StationKind;
use sim_core::spatial::{GridPos, Orientation, TileKind};
use sim_core::view::{StationView, WorkerView, WorldView};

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
        let top_pad = if ch >= 520.0 { 92.0 } else { 12.0 };
        let bottom_pad = if ch >= 520.0 { 54.0 } else { 12.0 };
        let side_pad = 36.0;
        let fit = ((cw - side_pad) / map_w)
            .min((ch - top_pad - bottom_pad) / map_h)
            .min(1.45);
        self.zoom = fit.clamp(0.32, 2.6);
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

    fn world_to_screen(&self, rect: Rect, wx: f32, wy: f32) -> Pos2 {
        egui::pos2(
            rect.left() + self.pan.x + wx * self.zoom,
            rect.top() + self.pan.y + wy * self.zoom,
        )
    }

    fn rect_world_to_screen(&self, rect: Rect, wx: f32, wy: f32, ww: f32, wh: f32) -> Rect {
        Rect::from_min_size(
            self.world_to_screen(rect, wx, wy),
            egui::vec2(ww * self.zoom, wh * self.zoom),
        )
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

        for pass in 0..3 {
            for target in self.hit_targets.iter().rev() {
                let matches_pass = matches!(
                    (&target.entity, pass),
                    (SelectedEntity::Sample(_), 0)
                        | (SelectedEntity::Worker(_), 1)
                        | (SelectedEntity::Station(_), 2)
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
        diagnostics: &[ScenarioDiagnostic],
        interactive: bool,
    ) {
        if !self.camera.has_auto_centered {
            self.camera
                .center_map(rect, view.map.width, view.map.height);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(16, 23, 30));

        if interactive {
            self.hit_targets.clear();
        }

        self.draw_floors_and_rooms(&painter, rect, view);
        self.draw_stockpile_zones(&painter, rect, view);
        self.draw_walls_and_doors(&painter, rect, view, display_time_ms);
        self.draw_stations(&painter, rect, view, selected, interactive);
        if self.alt_overlay {
            self.draw_alt_overlay(&painter, rect, view);
        }
        self.draw_workers(&painter, rect, view, selected, display_time_ms, interactive);
        self.draw_samples(&painter, rect, view, selected, interactive);

        if let Some(tool) = self.active_tool {
            self.draw_architect_ghost(&painter, rect, view, tool);
        }

        if !diagnostics.is_empty() {
            self.draw_diagnostics(&painter, rect, diagnostics);
        }

        if let Some(cal) = &view.calendar
            && cal.ambient_light_permille < 960
        {
            let alpha = (((1000 - cal.ambient_light_permille) as f32 / 1000.0) * 115.0)
                .clamp(0.0, 115.0) as u8;
            painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(8, 15, 32, alpha));
        }

        if self.show_room_stats {
            self.draw_room_stats_overlay(&painter, rect, view);
        }
    }

    fn room_colors(role_or_id: &str) -> (Color32, Color32, &'static str) {
        match role_or_id {
            "cold_storage" | "materials_room" | "storage_room" => (
                Color32::from_rgb(179, 192, 201),
                Color32::from_rgb(170, 183, 192),
                "COLD STORAGE",
            ),
            "prep_lab" | "prep_room" | "lab_main" => (
                Color32::from_rgb(192, 199, 192),
                Color32::from_rgb(183, 190, 183),
                "SAMPLE PREP",
            ),
            "purification_lab" | "chrom_room" => (
                Color32::from_rgb(176, 189, 198),
                Color32::from_rgb(167, 180, 189),
                "PURIFICATION",
            ),
            "analytics_lab" | "analytics_room" => (
                Color32::from_rgb(174, 188, 198),
                Color32::from_rgb(165, 179, 189),
                "QC ANALYTICS",
            ),
            "clean_lab" | "cleaning_room" => (
                Color32::from_rgb(181, 193, 187),
                Color32::from_rgb(172, 184, 178),
                "CIP & WASH",
            ),
            "cafeteria_room" => (
                Color32::from_rgb(199, 187, 166),
                Color32::from_rgb(190, 178, 157),
                "CAFETERIA",
            ),
            "lounge_room" => (
                Color32::from_rgb(185, 180, 196),
                Color32::from_rgb(176, 171, 188),
                "LOUNGE",
            ),
            "restroom" => (
                Color32::from_rgb(168, 191, 194),
                Color32::from_rgb(159, 182, 185),
                "RESTROOM",
            ),
            "lobby_room" => (
                Color32::from_rgb(178, 186, 193),
                Color32::from_rgb(169, 177, 184),
                "ATTENDANCE",
            ),
            "archive_room" => (
                Color32::from_rgb(197, 187, 168),
                Color32::from_rgb(188, 178, 159),
                "ARCHIVE",
            ),
            "corridor" => (
                Color32::from_rgb(142, 156, 167),
                Color32::from_rgb(134, 148, 159),
                "CORRIDOR",
            ),
            "contaminated_lab" => (
                Color32::from_rgb(201, 177, 171),
                Color32::from_rgb(192, 168, 162),
                "CONTAMINATED",
            ),
            _ => (
                Color32::from_rgb(182, 190, 196),
                Color32::from_rgb(173, 181, 187),
                "LAB ROOM",
            ),
        }
    }

    fn draw_floors_and_rooms(&self, painter: &egui::Painter, rect: Rect, view: &WorldView) {
        let w = view.map.width as usize;
        let h = view.map.height as usize;

        let mut room_lookup = vec![String::from("default"); w * h];
        for r in &view.map.rooms {
            let tag = r.role_kind.as_deref().unwrap_or(r.room_id.as_str());
            if !r.cells.is_empty() {
                for c in &r.cells {
                    if (c.x as usize) < w && (c.y as usize) < h {
                        room_lookup[(c.y as usize) * w + (c.x as usize)] = tag.to_string();
                    }
                }
            } else {
                for ry in r.y..r.y + r.height {
                    for rx in r.x..r.x + r.width {
                        if (rx as usize) < w && (ry as usize) < h {
                            room_lookup[(ry as usize) * w + (rx as usize)] = tag.to_string();
                        }
                    }
                }
            }
        }

        let mut outdoor_tiles = 0usize;
        for y in 0..h {
            for x in 0..w {
                let t = view.map.tiles[y * w + x];
                if t == TileKind::Wall {
                    continue;
                }
                let tr = self.camera.rect_world_to_screen(
                    rect,
                    (x as f32) * TILE_PX,
                    (y as f32) * TILE_PX,
                    TILE_PX,
                    TILE_PX,
                );
                if t == TileKind::Outdoor {
                    outdoor_tiles += 1;
                    let c = if (x + y) % 2 == 0 {
                        Color32::from_rgb(28, 42, 34)
                    } else {
                        Color32::from_rgb(24, 37, 30)
                    };
                    painter.rect_filled(tr, 0.0, c);
                    painter.rect_stroke(
                        tr,
                        0.0,
                        Stroke::new(0.5_f32, Color32::from_rgb(38, 56, 46)),
                    );
                } else {
                    let (a, b, _) = Self::room_colors(&room_lookup[y * w + x]);
                    let fill = if t == TileKind::Door {
                        Color32::from_rgb(138, 152, 164)
                    } else if (x + y) % 2 == 0 {
                        a
                    } else {
                        b
                    };
                    painter.rect_filled(tr, 0.0, fill);
                    painter.rect_stroke(
                        tr,
                        0.0,
                        Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(60, 74, 88, 70)),
                    );
                }
            }
        }

        if outdoor_tiles > 0 && w >= 36 && self.camera.zoom >= 0.45 {
            let ex_rect = self.camera.rect_world_to_screen(
                rect,
                34.0 * TILE_PX,
                TILE_PX,
                ((w as f32) - 35.0).max(2.0) * TILE_PX,
                ((h as f32) - 2.0).max(2.0) * TILE_PX,
            );
            painter.rect_stroke(
                ex_rect,
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 178, 132, 90)),
            );
            painter.text(
                ex_rect.min + egui::vec2(10.0, 10.0),
                Align2::LEFT_TOP,
                "预留扩建区",
                FontId::proportional((12.0 * self.camera.zoom).max(9.0)),
                Color32::from_rgba_unmultiplied(150, 210, 165, 160),
            );
        }

        // Room title labels
        if self.camera.zoom >= 0.42 {
            for r in &view.map.rooms {
                if r.room_id == "corridor" {
                    let mid_y = ((r.y as f32) + (r.height as f32) * 0.5) * TILE_PX;
                    let p0 = self
                        .camera
                        .world_to_screen(rect, (r.x as f32) * TILE_PX + 8.0, mid_y);
                    let p1 = self.camera.world_to_screen(
                        rect,
                        ((r.x + r.width) as f32) * TILE_PX - 8.0,
                        mid_y,
                    );
                    painter.line_segment(
                        [p0, p1],
                        Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(245, 250, 255, 120)),
                    );
                } else {
                    let pos = self.camera.world_to_screen(
                        rect,
                        (r.x as f32) * TILE_PX + 6.0,
                        (r.y as f32) * TILE_PX + 4.0,
                    );
                    let (_, _, role_en) =
                        Self::room_colors(r.role_kind.as_deref().unwrap_or(r.room_id.as_str()));
                    painter.text(
                        pos,
                        Align2::LEFT_TOP,
                        &r.name_zh,
                        FontId::proportional((11.5 * self.camera.zoom).clamp(8.5, 14.0)),
                        Color32::from_rgba_unmultiplied(30, 41, 59, 195),
                    );
                    painter.text(
                        pos + egui::vec2(0.0, 12.5 * self.camera.zoom),
                        Align2::LEFT_TOP,
                        role_en,
                        FontId::monospace((8.0 * self.camera.zoom).clamp(6.5, 10.0)),
                        Color32::from_rgba_unmultiplied(51, 65, 85, 130),
                    );
                }
            }
        }
    }

    fn draw_stockpile_zones(&self, painter: &egui::Painter, rect: Rect, view: &WorldView) {
        if self.camera.zoom < 0.45 {
            return;
        }
        for st in &view.stations {
            if (st.kind != StationKind::Storage && st.kind != StationKind::Archive)
                || st.footprint.is_empty()
            {
                continue;
            }
            let min_x = st.footprint.iter().map(|p| p.x).min().unwrap_or(0) as f32;
            let min_y = st.footprint.iter().map(|p| p.y).min().unwrap_or(0) as f32;
            let max_x = st.footprint.iter().map(|p| p.x).max().unwrap_or(0) as f32;
            let max_y = st.footprint.iter().map(|p| p.y).max().unwrap_or(0) as f32;
            let zone = self.camera.rect_world_to_screen(
                rect,
                min_x * TILE_PX - 4.0,
                min_y * TILE_PX - 4.0,
                (max_x - min_x + 1.0) * TILE_PX + 8.0,
                (max_y - min_y + 1.0) * TILE_PX + 8.0,
            );
            let border = if st.kind == StationKind::Storage {
                Color32::from_rgba_unmultiplied(74, 222, 128, 175)
            } else {
                Color32::from_rgba_unmultiplied(245, 158, 11, 175)
            };
            painter.rect_stroke(zone, 2.0, Stroke::new(1.2_f32, border));
        }
    }

    fn draw_walls_and_doors(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        view: &WorldView,
        display_time_ms: u64,
    ) {
        let w = view.map.width as usize;
        let h = view.map.height as usize;
        let worker_pts: Vec<(f32, f32)> = view
            .workers
            .iter()
            .filter(|wk| wk.attendance.as_deref() != Some("off_site"))
            .map(|wk| self.worker_tile_pos(wk, display_time_ms))
            .collect();

        for y in 0..h {
            for x in 0..w {
                let t = view.map.tiles[y * w + x];
                let tr = self.camera.rect_world_to_screen(
                    rect,
                    (x as f32) * TILE_PX,
                    (y as f32) * TILE_PX,
                    TILE_PX,
                    TILE_PX,
                );
                if t == TileKind::Wall {
                    painter.rect_filled(tr, 0.0, Color32::from_rgb(76, 88, 102));
                    let top = Rect::from_min_size(
                        tr.min + egui::vec2(2.0, 2.0),
                        egui::vec2((tr.width() - 4.0).max(2.0), (tr.height() * 0.62).max(2.0)),
                    );
                    painter.rect_filled(top, 0.0, Color32::from_rgb(106, 120, 134));
                    painter.rect_stroke(
                        tr,
                        0.0,
                        Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 72)),
                    );
                } else if t == TileKind::Door {
                    let nearby = worker_pts.iter().any(|(wx, wy)| {
                        (wx - x as f32).abs() <= 1.2 && (wy - y as f32).abs() <= 1.2
                    });
                    let open_gap = if nearby { 0.34 } else { 0.05 };
                    let leaf_w = tr.width() * (0.46 - open_gap);
                    let left_leaf = Rect::from_min_size(
                        egui::pos2(tr.left() + 2.0, tr.top() + tr.height() * 0.28),
                        egui::vec2(leaf_w.max(2.0), (tr.height() * 0.44).max(2.0)),
                    );
                    let right_leaf = Rect::from_min_size(
                        egui::pos2(
                            tr.right() - 2.0 - leaf_w.max(2.0),
                            tr.top() + tr.height() * 0.28,
                        ),
                        egui::vec2(leaf_w.max(2.0), (tr.height() * 0.44).max(2.0)),
                    );
                    painter.rect_filled(left_leaf, 1.0, Color32::from_rgb(56, 189, 248));
                    painter.rect_filled(right_leaf, 1.0, Color32::from_rgb(56, 189, 248));
                    painter.rect_stroke(
                        left_leaf,
                        1.0,
                        Stroke::new(1.0_f32, Color32::from_rgb(12, 74, 110)),
                    );
                    painter.rect_stroke(
                        right_leaf,
                        1.0,
                        Stroke::new(1.0_f32, Color32::from_rgb(12, 74, 110)),
                    );
                }
            }
        }
    }

    fn draw_stations(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        interactive: bool,
    ) {
        for st in &view.stations {
            if st.footprint.is_empty() {
                continue;
            }
            let min_x = st.footprint.iter().map(|p| p.x).min().unwrap_or(0) as f32;
            let min_y = st.footprint.iter().map(|p| p.y).min().unwrap_or(0) as f32;
            let max_x = st.footprint.iter().map(|p| p.x).max().unwrap_or(0) as f32;
            let max_y = st.footprint.iter().map(|p| p.y).max().unwrap_or(0) as f32;

            let wx = min_x * TILE_PX + 3.0;
            let wy = min_y * TILE_PX + 3.0;
            let ww = (max_x - min_x + 1.0) * TILE_PX - 6.0;
            let wh = (max_y - min_y + 1.0) * TILE_PX - 6.0;

            if interactive {
                self.hit_targets.push(HitTarget {
                    entity: SelectedEntity::Station(st.id.clone()),
                    world_rect: Rect::from_min_size(egui::pos2(wx, wy), egui::vec2(ww, wh)),
                    circle_radius: None,
                });
            }

            let sr = self.camera.rect_world_to_screen(rect, wx, wy, ww, wh);
            let is_sel = selected == Some(&SelectedEntity::Station(st.id.clone()));
            let is_hl = self.highlighted_kind == Some(st.kind);

            self.draw_station_art(painter, sr, st, is_sel, is_hl);

            // Interaction entry spot circle
            let ep = self.camera.world_to_screen(
                rect,
                (st.entry_pos.x as f32) * TILE_PX + TILE_PX * 0.5,
                (st.entry_pos.y as f32) * TILE_PX + TILE_PX * 0.5,
            );
            painter.circle_filled(
                ep,
                (4.0 * self.camera.zoom).max(2.0),
                if st.faulted {
                    Color32::from_rgb(239, 68, 68)
                } else {
                    Color32::from_rgba_unmultiplied(244, 200, 105, 190)
                },
            );

            // Progress bar
            if let (Some(rem), Some(tot)) = (st.operation_remaining_ms, st.operation_total_ms)
                && tot > 0
            {
                let pct = (1.0 - (rem as f32) / (tot as f32)).clamp(0.0, 1.0);
                let pb = Rect::from_min_size(
                    egui::pos2(sr.left() + 4.0, sr.bottom() - 6.0),
                    egui::vec2((sr.width() - 8.0).max(4.0), 4.0),
                );
                painter.rect_filled(pb, 1.0, Color32::from_rgb(15, 23, 42));
                painter.rect_filled(
                    Rect::from_min_size(pb.min, egui::vec2(pb.width() * pct, pb.height())),
                    1.0,
                    Color32::from_rgb(56, 189, 248),
                );
            }

            // Nameplate
            if self.camera.zoom >= 0.42 {
                let plate = Rect::from_center_size(
                    egui::pos2(sr.center().x, sr.bottom() + 9.0 * self.camera.zoom),
                    egui::vec2(
                        ((st.name_zh.chars().count() as f32) * 9.5 + 12.0).max(46.0)
                            * self.camera.zoom.clamp(0.72, 1.1),
                        14.0 * self.camera.zoom.clamp(0.75, 1.05),
                    ),
                );
                painter.rect_filled(plate, 2.0, Color32::from_rgba_unmultiplied(15, 20, 26, 215));
                painter.text(
                    plate.center(),
                    Align2::CENTER_CENTER,
                    &st.name_zh,
                    FontId::proportional((9.5 * self.camera.zoom).clamp(7.5, 11.5)),
                    Color32::from_rgb(226, 232, 240),
                );
            }
        }
    }

    fn draw_station_art(
        &self,
        painter: &egui::Painter,
        sr: Rect,
        st: &StationView,
        is_sel: bool,
        is_hl: bool,
    ) {
        let status_col = if st.faulted {
            Color32::from_rgb(239, 68, 68)
        } else if st.availability != sim_core::scenario::StationAvailability::Active {
            Color32::from_rgb(148, 163, 184)
        } else if st.slot_kind == "output_ready" {
            Color32::from_rgb(245, 158, 11)
        } else if st.cleanliness_kind != "clean" {
            Color32::from_rgb(234, 179, 8)
        } else if st.slot_kind == "manual_loading" || st.slot_kind == "auto_running" {
            Color32::from_rgb(56, 189, 248)
        } else {
            Color32::from_rgb(74, 222, 128)
        };

        let body_col = match st.kind {
            StationKind::Storage => Color32::from_rgb(55, 65, 81),
            StationKind::Archive => Color32::from_rgb(49, 62, 79),
            StationKind::ToolDock => Color32::from_rgb(71, 85, 105),
            StationKind::Cafeteria => Color32::from_rgb(120, 90, 62),
            StationKind::Lounge => Color32::from_rgb(88, 72, 110),
            StationKind::Restroom => Color32::from_rgb(80, 108, 116),
            StationKind::Timeclock | StationKind::CampusGate => Color32::from_rgb(42, 62, 82),
            _ => Color32::from_rgb(226, 232, 240),
        };

        // Drop shadow + body
        painter.rect_filled(
            sr.translate(egui::vec2(2.0, 3.0)),
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(0, 0, 0, 85),
        );
        painter.rect_filled(sr, Rounding::same(3.0), body_col);

        let border_col = if is_sel {
            Color32::from_rgb(250, 204, 21)
        } else if is_hl {
            Color32::from_rgb(56, 189, 248)
        } else if st.faulted {
            Color32::from_rgb(239, 68, 68)
        } else {
            Color32::from_rgb(51, 65, 85)
        };
        painter.rect_stroke(
            sr,
            Rounding::same(3.0),
            Stroke::new(if is_sel || is_hl { 2.4_f32 } else { 1.3_f32 }, border_col),
        );

        // Equipment-specific inner vector illustration
        let inner = sr.shrink(sr.width().min(sr.height()) * 0.12);
        match st.kind {
            StationKind::Storage => {
                let cols = [
                    Color32::from_rgb(239, 68, 68),
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(74, 222, 128),
                    Color32::from_rgb(56, 189, 248),
                    Color32::from_rgb(167, 139, 250),
                    Color32::from_rgb(244, 114, 182),
                ];
                let bw = (inner.width() - 8.0) / 3.0;
                let bh = (inner.height() - 5.0) / 2.0;
                if bw > 4.0 && bh > 4.0 {
                    for (i, &col) in cols.iter().enumerate() {
                        let r = i / 3;
                        let c = i % 3;
                        let bin = Rect::from_min_size(
                            egui::pos2(
                                inner.left() + (c as f32) * (bw + 4.0),
                                inner.top() + (r as f32) * (bh + 5.0),
                            ),
                            egui::vec2(bw, bh),
                        );
                        painter.rect_filled(bin, 1.0, col);
                    }
                }
            }
            StationKind::Centrifuge => {
                let c = inner.center();
                let rad = (inner.width().min(inner.height()) * 0.42).max(4.0);
                painter.circle_filled(c, rad, Color32::from_rgb(30, 41, 59));
                painter.circle_stroke(
                    c,
                    rad * 0.72,
                    Stroke::new(1.5_f32, Color32::from_rgb(56, 189, 248)),
                );
                painter.circle_filled(c, rad * 0.25, Color32::from_rgb(226, 232, 240));
            }
            StationKind::Chromatography => {
                let cw = (inner.width() * 0.14).max(3.0);
                for i in 0..3 {
                    let col_r = Rect::from_min_size(
                        egui::pos2(
                            inner.left() + 4.0 + (i as f32) * (cw + 4.0),
                            inner.top() + 3.0,
                        ),
                        egui::vec2(cw, (inner.height() - 6.0).max(4.0)),
                    );
                    painter.rect_filled(col_r, 1.0, Color32::from_rgb(56, 189, 248));
                }
                let mon = Rect::from_min_size(
                    egui::pos2(inner.center().x + 2.0, inner.top() + 4.0),
                    egui::vec2(
                        (inner.width() * 0.42).max(6.0),
                        (inner.height() * 0.6).max(6.0),
                    ),
                );
                painter.rect_filled(mon, 1.0, Color32::from_rgb(15, 23, 42));
            }
            StationKind::Analytics => {
                let mon = Rect::from_min_size(
                    inner.min + egui::vec2(3.0, 3.0),
                    egui::vec2(
                        (inner.width() * 0.56).max(6.0),
                        (inner.height() * 0.65).max(6.0),
                    ),
                );
                painter.rect_filled(mon, 1.0, Color32::from_rgb(15, 23, 42));
                if mon.width() > 14.0 {
                    let mid = mon.center().y;
                    painter.line_segment(
                        [
                            egui::pos2(mon.left() + 3.0, mid),
                            egui::pos2(mon.center().x, mon.top() + 5.0),
                        ],
                        Stroke::new(1.4_f32, Color32::from_rgb(74, 222, 128)),
                    );
                    painter.line_segment(
                        [
                            egui::pos2(mon.center().x, mon.top() + 5.0),
                            egui::pos2(mon.right() - 3.0, mid),
                        ],
                        Stroke::new(1.4_f32, Color32::from_rgb(74, 222, 128)),
                    );
                }
            }
            StationKind::Cafeteria => {
                let cols = [
                    Color32::from_rgb(248, 113, 113),
                    Color32::from_rgb(250, 204, 21),
                    Color32::from_rgb(74, 222, 128),
                ];
                let pw = (inner.width() - 8.0) / 3.0;
                if pw > 4.0 {
                    for (i, col) in cols.iter().enumerate() {
                        let c = egui::pos2(
                            inner.left() + pw * 0.5 + (i as f32) * (pw + 4.0),
                            inner.center().y,
                        );
                        painter.circle_filled(c, (pw * 0.35).max(2.0), *col);
                    }
                }
            }
            StationKind::ToolDock => {
                let half = ((inner.width() - 8.0) * 0.5).max(4.0);
                let b1 = Rect::from_min_size(
                    inner.min + egui::vec2(2.0, 2.0),
                    egui::vec2(half, (inner.height() - 4.0).max(4.0)),
                );
                let b2 = Rect::from_min_size(
                    egui::pos2(inner.left() + half + 6.0, inner.top() + 2.0),
                    egui::vec2(half, (inner.height() - 4.0).max(4.0)),
                );
                painter.rect_filled(b1, 2.0, Color32::from_rgb(30, 41, 59));
                painter.rect_filled(b2, 2.0, Color32::from_rgb(30, 41, 59));
            }
            _ => {
                painter.rect_filled(inner, 2.0, Color32::from_rgba_unmultiplied(15, 23, 42, 65));
            }
        }

        // Status corner badge
        let dot_pos = egui::pos2(sr.left() + 7.0, sr.top() + 7.0);
        painter.circle_filled(dot_pos, (3.8 * self.camera.zoom).max(2.2), status_col);
    }

    fn draw_alt_overlay(&self, painter: &egui::Painter, rect: Rect, view: &WorldView) {
        for r in &view.reservations {
            if let Some(wid) = &r.worker_id
                && let (Some(w), Some(st)) = (
                    view.workers.iter().find(|x| &x.id == wid),
                    view.stations.iter().find(|s| s.id.as_str() == r.target_id),
                )
            {
                let p0 = self.camera.world_to_screen(
                    rect,
                    (w.pos.x as f32 + 0.5) * TILE_PX,
                    (w.pos.y as f32 + 0.5) * TILE_PX,
                );
                let p1 = self.camera.world_to_screen(
                    rect,
                    (st.entry_pos.x as f32 + 0.5) * TILE_PX,
                    (st.entry_pos.y as f32 + 0.5) * TILE_PX,
                );
                painter.line_segment(
                    [p0, p1],
                    Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 165)),
                );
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

    fn draw_workers(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        display_time_ms: u64,
        interactive: bool,
    ) {
        for (idx, w) in view.workers.iter().enumerate() {
            if w.attendance.as_deref() == Some("off_site") {
                continue;
            }
            let (tx, ty) = self.worker_tile_pos(w, display_time_ms);
            let same_tile_off = ((idx % 3) as f32 - 1.0) * 3.0;
            let wx = tx * TILE_PX + TILE_PX * 0.5 + same_tile_off;
            let wy = ty * TILE_PX + TILE_PX * 0.5;

            if interactive {
                self.hit_targets.push(HitTarget {
                    entity: SelectedEntity::Worker(w.id.clone()),
                    world_rect: Rect::from_center_size(egui::pos2(wx, wy), egui::vec2(28.0, 28.0)),
                    circle_radius: Some(15.0),
                });
            }

            let sp = self.camera.world_to_screen(rect, wx, wy);
            let r = (12.0 * self.camera.zoom).max(5.0);
            let is_sel = selected == Some(&SelectedEntity::Worker(w.id.clone()));

            // Selection ring
            if is_sel {
                painter.circle_stroke(
                    sp,
                    r + 4.0,
                    Stroke::new(2.2_f32, Color32::from_rgb(250, 204, 21)),
                );
            }

            // Lab coat body + head
            painter.circle_filled(
                sp + egui::vec2(0.0, r * 0.25),
                r * 0.78,
                if !w.active {
                    Color32::from_rgb(148, 163, 184)
                } else {
                    Color32::from_rgb(241, 245, 249)
                },
            );
            painter.circle_stroke(
                sp + egui::vec2(0.0, r * 0.25),
                r * 0.78,
                Stroke::new(1.2_f32, Color32::from_rgb(30, 41, 59)),
            );
            painter.circle_filled(
                sp - egui::vec2(0.0, r * 0.28),
                r * 0.52,
                Color32::from_rgb(253, 218, 185),
            );
            painter.circle_stroke(
                sp - egui::vec2(0.0, r * 0.28),
                r * 0.52,
                Stroke::new(1.0_f32, Color32::from_rgb(51, 65, 85)),
            );

            if w.is_slacking {
                painter.circle_filled(
                    sp + egui::vec2(r * 0.85, -r * 0.85),
                    (5.0 * self.camera.zoom).max(3.0),
                    Color32::from_rgb(245, 158, 11),
                );
            }

            if self.camera.zoom >= 0.45 {
                let plate = Rect::from_center_size(
                    sp + egui::vec2(0.0, r + 9.0 * self.camera.zoom),
                    egui::vec2(
                        38.0 * self.camera.zoom.clamp(0.75, 1.15),
                        13.0 * self.camera.zoom.clamp(0.75, 1.05),
                    ),
                );
                painter.rect_filled(plate, 2.0, Color32::from_rgba_unmultiplied(15, 20, 26, 220));
                painter.text(
                    plate.center(),
                    Align2::CENTER_CENTER,
                    &w.name_zh,
                    FontId::proportional((9.5 * self.camera.zoom).clamp(7.5, 11.5)),
                    Color32::from_rgb(248, 250, 252),
                );
            }
        }
    }

    fn draw_samples(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        view: &WorldView,
        selected: Option<&SelectedEntity>,
        interactive: bool,
    ) {
        for smp in &view.samples {
            if smp.location_kind != "on_station" {
                continue;
            }
            if let Some(st) = view
                .stations
                .iter()
                .find(|s| s.id.as_str() == smp.holder_id)
            {
                let wx = (st.entry_pos.x as f32) * TILE_PX + TILE_PX * 0.72;
                let wy = (st.entry_pos.y as f32) * TILE_PX + TILE_PX * 0.28;
                if interactive {
                    self.hit_targets.push(HitTarget {
                        entity: SelectedEntity::Sample(smp.id),
                        world_rect: Rect::from_center_size(
                            egui::pos2(wx, wy),
                            egui::vec2(18.0, 18.0),
                        ),
                        circle_radius: Some(10.0),
                    });
                }
                let sp = self.camera.world_to_screen(rect, wx, wy);
                let is_sel = selected == Some(&SelectedEntity::Sample(smp.id));
                let r = (6.0 * self.camera.zoom).max(3.5);
                painter.circle_filled(sp, r, Color32::from_rgb(56, 189, 248));
                painter.circle_stroke(
                    sp,
                    r,
                    Stroke::new(
                        if is_sel { 2.0_f32 } else { 1.0_f32 },
                        if is_sel {
                            Color32::from_rgb(250, 204, 21)
                        } else {
                            Color32::from_rgb(12, 74, 110)
                        },
                    ),
                );
            }
        }
    }

    fn draw_architect_ghost(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        view: &WorldView,
        tool: BlueprintTool,
    ) {
        let Some(hover) = self.hover_tile else {
            return;
        };
        match tool {
            BlueprintTool::Tile(_, _) => {
                let start = self.drag_start_tile.unwrap_or(hover);
                let x0 = start.x.min(hover.x);
                let x1 = start.x.max(hover.x);
                let y0 = start.y.min(hover.y);
                let y1 = start.y.max(hover.y);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let tr = self.camera.rect_world_to_screen(
                            rect,
                            (x as f32) * TILE_PX + 1.0,
                            (y as f32) * TILE_PX + 1.0,
                            TILE_PX - 2.0,
                            TILE_PX - 2.0,
                        );
                        painter.rect_filled(
                            tr,
                            0.0,
                            Color32::from_rgba_unmultiplied(74, 222, 128, 70),
                        );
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
                    Color32::from_rgba_unmultiplied(74, 222, 128, 70)
                } else {
                    Color32::from_rgba_unmultiplied(248, 113, 113, 85)
                };
                for p in fp {
                    let tr = self.camera.rect_world_to_screen(
                        rect,
                        (p.x as f32) * TILE_PX + 2.0,
                        (p.y as f32) * TILE_PX + 2.0,
                        TILE_PX - 4.0,
                        TILE_PX - 4.0,
                    );
                    painter.rect_filled(tr, 1.0, fill);
                    painter.rect_stroke(tr, 1.0, Stroke::new(1.5_f32, stroke));
                }
                let es = self.camera.world_to_screen(
                    rect,
                    (ep.x as f32) * TILE_PX + TILE_PX * 0.5,
                    (ep.y as f32) * TILE_PX + TILE_PX * 0.5,
                );
                painter.circle_stroke(
                    es,
                    (10.0 * self.camera.zoom).max(5.0),
                    Stroke::new(2.0_f32, Color32::WHITE),
                );
                painter.text(
                    es - egui::vec2(0.0, 16.0),
                    Align2::CENTER_BOTTOM,
                    format!("{label} · {}", orientation_label_zh(self.orientation)),
                    FontId::proportional(11.0),
                    stroke,
                );
            }
            BlueprintTool::Demolish => {
                let tr = self.camera.rect_world_to_screen(
                    rect,
                    (hover.x as f32) * TILE_PX + 2.0,
                    (hover.y as f32) * TILE_PX + 2.0,
                    TILE_PX - 4.0,
                    TILE_PX - 4.0,
                );
                painter.rect_stroke(
                    tr,
                    1.0,
                    Stroke::new(2.2_f32, Color32::from_rgb(248, 113, 113)),
                );
            }
        }
    }

    fn draw_diagnostics(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        diagnostics: &[ScenarioDiagnostic],
    ) {
        for d in diagnostics {
            if let Some(p) = d.pos {
                let tr = self.camera.rect_world_to_screen(
                    rect,
                    (p.x as f32) * TILE_PX + 2.0,
                    (p.y as f32) * TILE_PX + 2.0,
                    TILE_PX - 4.0,
                    TILE_PX - 4.0,
                );
                painter.rect_filled(tr, 1.0, Color32::from_rgba_unmultiplied(239, 68, 68, 60));
                painter.rect_stroke(
                    tr,
                    1.0,
                    Stroke::new(2.2_f32, Color32::from_rgb(239, 68, 68)),
                );
            }
        }
    }

    fn draw_room_stats_overlay(&self, painter: &egui::Painter, rect: Rect, view: &WorldView) {
        for r in &view.map.rooms {
            if r.room_id == "corridor" {
                continue;
            }
            let center = self.camera.world_to_screen(
                rect,
                ((r.x as f32) + (r.width as f32) * 0.5) * TILE_PX,
                (r.y as f32) * TILE_PX + 28.0,
            );
            let score = r.cleanliness_score.unwrap_or(0);
            let mult = (r.work_speed_permille.unwrap_or(1000) as f32) / 1000.0;
            let text = format!("{} · 洁净 {:+} · 工速 ×{:.2}", r.name_zh, score, mult);
            let pill = Rect::from_center_size(
                center,
                egui::vec2((text.chars().count() as f32) * 8.5 + 14.0, 18.0),
            );
            painter.rect_filled(pill, 2.0, Color32::from_rgba_unmultiplied(15, 23, 42, 225));
            painter.rect_stroke(
                pill,
                2.0,
                Stroke::new(
                    1.0_f32,
                    if mult >= 1.04 {
                        Color32::from_rgb(74, 222, 128)
                    } else if mult < 1.0 {
                        Color32::from_rgb(248, 113, 113)
                    } else {
                        Color32::from_rgb(148, 163, 184)
                    },
                ),
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                &text,
                FontId::proportional(10.5),
                Color32::from_rgb(226, 232, 240),
            );
        }
    }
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
    canvas.render(ui, rect, view, None, 0, diagnostics, false);
}

pub fn draw_worker_portrait(
    painter: &egui::Painter,
    rect: Rect,
    name: &str,
    active: bool,
    slacking: bool,
) {
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, 1.0, Color32::from_rgb(17, 23, 30));
    let mut hash: usize = 0;
    for b in name.as_bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(*b as usize);
    }
    let hair_cols = [
        Color32::from_rgb(38, 32, 28),
        Color32::from_rgb(64, 48, 36),
        Color32::from_rgb(55, 65, 81),
        Color32::from_rgb(92, 56, 38),
    ];
    let c = rect.center();
    let rad = rect.width().min(rect.height()) * 0.27;
    // Lab coat shoulders (clipped strictly inside rect)
    p.circle_filled(
        egui::pos2(c.x, rect.bottom() + rad * 0.35),
        rad * 1.35,
        if active {
            Color32::from_rgb(226, 232, 240)
        } else {
            Color32::from_rgb(100, 116, 139)
        },
    );
    // Head
    p.circle_filled(
        c - egui::vec2(0.0, rect.height() * 0.08),
        rad,
        Color32::from_rgb(253, 218, 185),
    );
    // Hair cap
    p.rect_filled(
        Rect::from_center_size(
            c - egui::vec2(0.0, rect.height() * 0.24),
            egui::vec2(rad * 1.9, rad * 0.8),
        ),
        3.0,
        hair_cols[hash % hair_cols.len()],
    );
    if slacking {
        p.text(
            egui::pos2(rect.right() - 3.0, rect.top() + 2.0),
            Align2::RIGHT_TOP,
            "摸",
            FontId::proportional(10.0),
            Color32::from_rgb(251, 191, 36),
        );
    }
}
