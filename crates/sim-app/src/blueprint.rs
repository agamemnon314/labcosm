use crate::assets::{
    availability_label_zh, build_preview_world_view, detect_station_orientation, next_orientation,
    orientation_label_zh,
};
use crate::canvas::{BlueprintTool, LabCanvas, SelectedEntity};
use crate::theme::{
    AMBER_BRIGHT, DANGER_RED, DANGER_RED_BG, OK_GREEN, OK_GREEN_BG, TEXT_MUTED, danger_button,
    primary_button, rw_card_frame, rw_chip, rw_titlebar, rw_window_frame, seg_button,
};
use eframe::egui::{self, Align2, Area, Id, Order};
use sim_core::ids::{StationId, ToolId};
use sim_core::policy::ScenarioValidationReport;
use sim_core::scenario::{Scenario, StationAvailability, StationDef, StationKind, ToolDef};
use sim_core::spatial::{GridPos, TileKind};
use sim_core::view::WorldView;

pub enum BlueprintAction {
    None,
    Cancel,
    SaveAndReturn(Scenario),
    LaunchDirect(Scenario),
    Notify(String, bool),
}

const GROUP_LABELS: &[&str] = &[
    "选择与调整",
    "墙体与地面",
    "核心工艺台",
    "仓储与洗消",
    "考勤与生活",
    "拆除设备",
];

fn group_tools(group: usize) -> Vec<BlueprintTool> {
    match group {
        1 => vec![
            BlueprintTool::Tile(TileKind::Floor, "洁净地板"),
            BlueprintTool::Tile(TileKind::Wall, "隔断墙体"),
            BlueprintTool::Tile(TileKind::Door, "自动感应门"),
            BlueprintTool::Tile(TileKind::Outdoor, "室外扩建区"),
        ],
        2 => vec![
            BlueprintTool::Station(StationKind::BufferPrep, "配液安全柜"),
            BlueprintTool::Station(StationKind::Prep, "样品制备台"),
            BlueprintTool::Station(StationKind::Centrifuge, "高速离心机"),
            BlueprintTool::Station(StationKind::Chromatography, "层析纯化"),
            BlueprintTool::Station(StationKind::Tff, "超滤系统"),
            BlueprintTool::Station(StationKind::Analytics, "UPLC 分析仪"),
        ],
        3 => vec![
            BlueprintTool::Station(StationKind::Storage, "冷链物料库"),
            BlueprintTool::Station(StationKind::Archive, "超低温留样柜"),
            BlueprintTool::Station(StationKind::ToolDock, "CIP 洗消站"),
        ],
        4 => vec![
            BlueprintTool::Station(StationKind::CampusGate, "园区门禁"),
            BlueprintTool::Station(StationKind::Timeclock, "考勤打卡机"),
            BlueprintTool::Station(StationKind::Cafeteria, "员工餐厅"),
            BlueprintTool::Station(StationKind::Lounge, "咖啡休息角"),
            BlueprintTool::Station(StationKind::Restroom, "独立卫生间"),
        ],
        5 => vec![BlueprintTool::Demolish],
        _ => Vec::new(),
    }
}

pub struct BlueprintEditorState {
    pub active: bool,
    pub draft: Option<Scenario>,
    pub preview_view: Option<WorldView>,
    pub report: ScenarioValidationReport,
    pub selected: Option<SelectedEntity>,
    pub active_group: usize,
    pub moving_worker_idx: Option<usize>,
}

impl Default for BlueprintEditorState {
    fn default() -> Self {
        Self {
            active: false,
            draft: None,
            preview_view: None,
            report: ScenarioValidationReport {
                valid: true,
                scenario_hash: None,
                diagnostics: Vec::new(),
            },
            selected: None,
            active_group: 0,
            moving_worker_idx: None,
        }
    }
}

impl BlueprintEditorState {
    pub fn open(
        &mut self,
        source: &Scenario,
        focus_worker_idx: Option<usize>,
        canvas: &mut LabCanvas,
    ) {
        self.draft = Some(source.clone());
        self.active = true;
        self.active_group = 0;
        canvas.active_tool = None;
        canvas.drag_start_tile = None;
        canvas.camera.has_auto_centered = false;
        self.moving_worker_idx = focus_worker_idx;
        if let Some(wi) = focus_worker_idx
            && let Some(w) = source.workers.get(wi)
        {
            self.selected = Some(SelectedEntity::Worker(w.id.clone()));
        } else {
            self.selected = None;
        }
        self.recompute();
    }

    pub fn close(&mut self, canvas: &mut LabCanvas) {
        self.active = false;
        self.moving_worker_idx = None;
        canvas.active_tool = None;
        canvas.drag_start_tile = None;
    }

    pub fn recompute(&mut self) {
        if let Some(d) = &self.draft {
            self.report = d.validate_report();
            self.preview_view = Some(build_preview_world_view(d));
        }
    }

    pub fn handle_escape(&mut self, canvas: &mut LabCanvas) -> bool {
        if !self.active {
            return false;
        }
        if self.moving_worker_idx.is_some() {
            self.moving_worker_idx = None;
            return true;
        }
        if canvas.active_tool.is_some() {
            canvas.active_tool = None;
            canvas.drag_start_tile = None;
            self.active_group = 0;
            return true;
        }
        if self.selected.is_some() {
            self.selected = None;
            return true;
        }
        true
    }

    pub fn apply_tile_or_station_action(
        &mut self,
        canvas: &mut LabCanvas,
        tile: Option<GridPos>,
        hit: Option<SelectedEntity>,
    ) -> Option<(String, bool)> {
        let d = self.draft.as_mut()?;

        if let Some(wi) = self.moving_worker_idx {
            if let Some(p) = tile {
                let idx = (p.y as usize) * (d.map.width as usize) + (p.x as usize);
                let t = d.map.tiles.get(idx).copied();
                if t != Some(TileKind::Floor) && t != Some(TileKind::Door) {
                    return Some(("人员初始站位必须落在洁净地板或门格位上。".to_string(), true));
                }
                if let Some(w) = d.workers.get_mut(wi) {
                    w.start_pos = p;
                    let name = w.name_zh.clone();
                    self.selected = Some(SelectedEntity::Worker(w.id.clone()));
                    self.moving_worker_idx = None;
                    self.recompute();
                    return Some((
                        format!("已将「{name}」初始位置调整至 ({}, {})", p.x, p.y),
                        false,
                    ));
                }
            }
            return None;
        }

        if let Some(tool) = canvas.active_tool {
            let p = tile?;
            match tool {
                BlueprintTool::Tile(tk, _) => {
                    let start = canvas.drag_start_tile.take().unwrap_or(p);
                    let w = d.map.width;
                    let h = d.map.height;
                    if tk == TileKind::Wall || tk == TileKind::Door {
                        let dx = p.x.abs_diff(start.x);
                        let dy = p.y.abs_diff(start.y);
                        if dx >= dy {
                            for x in start.x.min(p.x)..=start.x.max(p.x).min(w - 1) {
                                d.map.tiles[(start.y as usize) * (w as usize) + (x as usize)] = tk;
                            }
                        } else {
                            for y in start.y.min(p.y)..=start.y.max(p.y).min(h - 1) {
                                d.map.tiles[(y as usize) * (w as usize) + (start.x as usize)] = tk;
                            }
                        }
                    } else {
                        for y in start.y.min(p.y)..=start.y.max(p.y).min(h - 1) {
                            for x in start.x.min(p.x)..=start.x.max(p.x).min(w - 1) {
                                d.map.tiles[(y as usize) * (w as usize) + (x as usize)] = tk;
                            }
                        }
                    }
                    self.recompute();
                    return None;
                }
                BlueprintTool::Station(kind, label) => {
                    if let Some(pv) = &self.preview_view
                        && !crate::assets::is_placement_locally_valid(
                            pv,
                            kind,
                            p,
                            canvas.orientation,
                        )
                    {
                        return Some((
                            "此处空间不足或与墙体/设备冲突，请移动或按 R 旋转。".to_string(),
                            true,
                        ));
                    }
                    let (footprint, entry_pos) = kind.blueprint_geometry(p, canvas.orientation);
                    let mut seq = d.stations.len() + 1;
                    let id = loop {
                        let raw = format!("st-bp-{seq}");
                        if !d.stations.iter().any(|s| s.id.as_str() == raw) {
                            break StationId::new(raw).expect("valid station id");
                        }
                        seq += 1;
                    };
                    d.stations.push(StationDef {
                        id: id.clone(),
                        name_zh: format!("{label} {seq}"),
                        kind,
                        footprint,
                        entry_pos,
                        initial_availability: StationAvailability::Active,
                        clean_ms: kind.default_clean_ms(),
                        archive_capacity: if kind == StationKind::Archive {
                            Some(64)
                        } else {
                            None
                        },
                        facility_capacity: kind.default_facility_capacity(),
                    });
                    if kind == StationKind::ToolDock {
                        let tseq = d.tools.len() + 1;
                        if let Ok(tid) = ToolId::new(format!("tool-{tseq}")) {
                            d.tools.push(ToolDef {
                                id: tid,
                                name_zh: format!("CIP 清洁套件 {tseq}"),
                                dock_station_id: id.clone(),
                                initially_accepting: true,
                            });
                        }
                    }
                    self.selected = Some(SelectedEntity::Station(id));
                    self.recompute();
                    return None;
                }
                BlueprintTool::Demolish => {
                    if let Some(pos) = d.stations.iter().position(|s| s.footprint.contains(&p)) {
                        let removed = d.stations.remove(pos);
                        if removed.kind == StationKind::ToolDock {
                            d.tools.retain(|t| t.dock_station_id != removed.id);
                        }
                        self.selected = None;
                        self.recompute();
                        return Some((format!("已拆除「{}」", removed.name_zh), false));
                    }
                    return Some(("请点击需要拆除的设备格位。".to_string(), true));
                }
            }
        }

        self.selected = hit;
        None
    }

    pub fn draw_hud(
        &mut self,
        ctx: &egui::Context,
        canvas: &mut LabCanvas,
        canvas_rect: egui::Rect,
    ) -> BlueprintAction {
        let mut action = BlueprintAction::None;
        let mut need_recompute = false;

        let Some(d) = self.draft.as_mut() else {
            return BlueprintAction::Cancel;
        };

        // Top Blueprint Bar
        Area::new(Id::new("bp_top_bar"))
            .anchor(Align2::CENTER_TOP, egui::vec2(0.0, 8.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                let frame = rw_window_frame().inner_margin(egui::Margin::symmetric(10.0, 6.0));
                frame.show(ui, |ui| {
                    ui.set_min_width((canvas_rect.width() - 24.0).max(640.0));
                    ui.horizontal(|ui| {
                        rw_chip(
                            ui,
                            "蓝图测绘模式",
                            AMBER_BRIGHT,
                            Color32::from_rgb(56, 38, 12),
                            AMBER_BRIGHT,
                        );
                        ui.strong(&d.name_zh);
                        ui.label(
                            egui::RichText::new(format!("{}×{}", d.map.width, d.map.height))
                                .color(TEXT_MUTED),
                        );
                        if ui.button("+6列扩建").clicked() {
                            let new_w = (d.map.width + 6).min(56);
                            let old_w = d.map.width;
                            let h = d.map.height;
                            let mut next = vec![TileKind::Outdoor; (new_w as usize) * (h as usize)];
                            for y in 0..h as usize {
                                for x in 0..old_w as usize {
                                    next[y * (new_w as usize) + x] =
                                        d.map.tiles[y * (old_w as usize) + x];
                                }
                            }
                            d.map.width = new_w;
                            d.map.tiles = next;
                            need_recompute = true;
                            canvas
                                .camera
                                .center_map(canvas_rect, d.map.width, d.map.height);
                        }
                        if seg_button(ui, "洁净", canvas.show_room_stats).clicked() {
                            canvas.show_room_stats = !canvas.show_room_stats;
                        }
                        if ui.button("居中").clicked() {
                            canvas
                                .camera
                                .center_map(canvas_rect, d.map.width, d.map.height);
                        }

                        ui.add_space(10.0);
                        if self.report.valid {
                            rw_chip(ui, "结构与工艺校验通过", OK_GREEN, OK_GREEN_BG, OK_GREEN);
                        } else if let Some(first_err) = self.report.diagnostics.first() {
                            let btn = egui::Button::new(
                                egui::RichText::new(format!(
                                    "校验问题({}): {}",
                                    self.report.diagnostics.len(),
                                    first_err.message_zh
                                ))
                                .size(11.5)
                                .color(DANGER_RED),
                            )
                            .fill(DANGER_RED_BG)
                            .stroke(egui::Stroke::new(1.0_f32, DANGER_RED));
                            if ui.add(btn).clicked()
                                && let Some(pos) = first_err.pos
                            {
                                canvas.camera.focus_tile(canvas_rect, pos);
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(self.report.valid, |ui| {
                                if primary_button(ui, "直接开局").clicked() {
                                    action = BlueprintAction::LaunchDirect(d.clone());
                                }
                            });
                            if ui.button("保存并返回立项").clicked() {
                                action = BlueprintAction::SaveAndReturn(d.clone());
                            }
                            if ui.button("放弃修改").clicked() {
                                action = BlueprintAction::Cancel;
                            }
                        });
                    });
                });
            });

        if self.moving_worker_idx.is_some() {
            Area::new(Id::new("bp_move_hint"))
                .anchor(Align2::CENTER_TOP, egui::vec2(0.0, 50.0))
                .order(Order::Middle)
                .show(ctx, |ui| {
                    rw_card_frame().show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                "正在重设人员出生位置：请点击画布中任意洁净地板格（Esc 取消）",
                            )
                            .color(AMBER_BRIGHT),
                        );
                    });
                });
        }

        // Bottom-left selected station/worker configuration card
        if let Some(sel) = self.selected.clone() {
            Area::new(Id::new("bp_selected_inspector"))
                .anchor(Align2::LEFT_BOTTOM, egui::vec2(10.0, -88.0))
                .order(Order::Middle)
                .show(ctx, |ui| {
                    rw_window_frame().show(ui, |ui| {
                        ui.set_width(340.0);
                        match sel {
                            SelectedEntity::Station(ref sid) => {
                                if let Some(pos) = d.stations.iter().position(|s| &s.id == sid) {
                                    let st_kind = d.stations[pos].kind;
                                    rw_titlebar(ui, &format!("设备配置 · {}", st_kind.label_zh()), None);
                                    egui::Frame::none()
                                        .inner_margin(egui::Margin::same(10.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label("显示名称:");
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(
                                                            &mut d.stations[pos].name_zh,
                                                        )
                                                        .desired_width(210.0),
                                                    )
                                                    .changed()
                                                {
                                                    need_recompute = true;
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("初始状态:");
                                                for av in [
                                                    StationAvailability::Active,
                                                    StationAvailability::Standby,
                                                    StationAvailability::Draining,
                                                ] {
                                                    if seg_button(
                                                        ui,
                                                        availability_label_zh(av),
                                                        d.stations[pos].initial_availability == av,
                                                    )
                                                    .clicked()
                                                    {
                                                        d.stations[pos].initial_availability = av;
                                                        need_recompute = true;
                                                    }
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("洗消时长:");
                                                for sec in [0u64, 15, 20, 25] {
                                                    let cur_sec =
                                                        (d.stations[pos].clean_ms + 500) / 1000;
                                                    let lbl = if sec == 0 {
                                                        "免洗".to_string()
                                                    } else {
                                                        format!("{sec}秒")
                                                    };
                                                    if seg_button(ui, &lbl, cur_sec == sec).clicked()
                                                    {
                                                        d.stations[pos].clean_ms = sec * 1000;
                                                        need_recompute = true;
                                                    }
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                if ui.button("顺时针旋转").clicked() {
                                                    let next_o =
                                                        next_orientation(detect_station_orientation(
                                                            &d.stations[pos],
                                                        ));
                                                    let min_x = d.stations[pos]
                                                        .footprint
                                                        .iter()
                                                        .map(|p| p.x)
                                                        .min()
                                                        .unwrap_or(0);
                                                    let min_y = d.stations[pos]
                                                        .footprint
                                                        .iter()
                                                        .map(|p| p.y)
                                                        .min()
                                                        .unwrap_or(0);
                                                    let (fp, ep) = st_kind.blueprint_geometry(
                                                        GridPos::new(min_x, min_y),
                                                        next_o,
                                                    );
                                                    let w = d.map.width;
                                                    let h = d.map.height;
                                                    let ok = fp.iter().all(|p| {
                                                        p.x < w
                                                            && p.y < h
                                                            && d.map.tiles[(p.y as usize)
                                                                * (w as usize)
                                                                + (p.x as usize)]
                                                                == TileKind::Floor
                                                    }) && ep.x < w
                                                        && ep.y < h
                                                        && d.map.tiles[(ep.y as usize)
                                                            * (w as usize)
                                                            + (ep.x as usize)]
                                                            != TileKind::Wall;
                                                    if ok {
                                                        d.stations[pos].footprint = fp;
                                                        d.stations[pos].entry_pos = ep;
                                                        need_recompute = true;
                                                    } else {
                                                        action = BlueprintAction::Notify(
                                                            "周围空间不足或存在墙体，无法原地旋转。".to_string(),
                                                            true,
                                                        );
                                                    }
                                                }
                                                if danger_button(ui, "拆除该设备").clicked() {
                                                    let removed = d.stations.remove(pos);
                                                    if removed.kind == StationKind::ToolDock {
                                                        d.tools.retain(|t| {
                                                            t.dock_station_id != removed.id
                                                        });
                                                    }
                                                    self.selected = None;
                                                    need_recompute = true;
                                                }
                                            });
                                        });
                                }
                            }
                            SelectedEntity::Worker(ref wid) => {
                                if let Some(pos) = d.workers.iter().position(|w| &w.id == wid) {
                                    let wname = d.workers[pos].name_zh.clone();
                                    rw_titlebar(ui, &format!("科研人员 · {wname}"), None);
                                    egui::Frame::none()
                                        .inner_margin(egui::Margin::same(10.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label("姓名:");
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(
                                                            &mut d.workers[pos].name_zh,
                                                        )
                                                        .desired_width(180.0),
                                                    )
                                                    .changed()
                                                {
                                                    need_recompute = true;
                                                }
                                            });
                                            ui.label(format!(
                                                "初始站位: ({}, {})",
                                                d.workers[pos].start_pos.x,
                                                d.workers[pos].start_pos.y
                                            ));
                                            if primary_button(ui, "点击地图重设出生位置").clicked() {
                                                self.moving_worker_idx = Some(pos);
                                                canvas.active_tool = None;
                                                self.active_group = 0;
                                            }
                                        });
                                }
                            }
                            _ => {}
                        }
                    });
                });
        }

        // Bottom Architect Tool Dock
        Area::new(Id::new("bp_bottom_dock"))
            .anchor(Align2::LEFT_BOTTOM, egui::vec2(10.0, -8.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    let tools = group_tools(self.active_group);
                    if !tools.is_empty() {
                        rw_window_frame()
                            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for t in tools {
                                        let active = canvas.active_tool == Some(t);
                                        if seg_button(ui, t.label(), active).clicked() {
                                            canvas.active_tool = Some(t);
                                            canvas.drag_start_tile = None;
                                            self.moving_worker_idx = None;
                                        }
                                    }
                                    if matches!(self.active_group, 2..=4)
                                        && ui
                                            .button(format!(
                                                "R 旋转 · {}",
                                                orientation_label_zh(canvas.orientation)
                                            ))
                                            .clicked()
                                    {
                                        canvas.orientation = next_orientation(canvas.orientation);
                                    }
                                });
                            });
                    }

                    rw_window_frame()
                        .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                        .show(ui, |ui| {
                            ui.set_min_width((canvas_rect.width() - 24.0).max(640.0));
                            ui.horizontal(|ui| {
                                for (g_idx, label) in GROUP_LABELS.iter().enumerate() {
                                    if seg_button(ui, label, self.active_group == g_idx).clicked() {
                                        self.active_group = g_idx;
                                        self.moving_worker_idx = None;
                                        let ts = group_tools(g_idx);
                                        canvas.active_tool = ts.into_iter().next();
                                        canvas.drag_start_tile = None;
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(
                                                "左键拖拽施工 · R 旋转 · 右键恢复选择",
                                            )
                                            .size(11.0)
                                            .color(TEXT_MUTED),
                                        );
                                    },
                                );
                            });
                        });
                });
            });

        if need_recompute {
            self.recompute();
        }
        action
    }
}

use eframe::egui::Color32;
