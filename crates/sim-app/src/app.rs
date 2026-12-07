use crate::platform::can_quit_app;
use crate::theme::{
    self, AMBER, AMBER_BRIGHT, AMBER_DARK_BG, DANGER_RED, DANGER_RED_BG, INFO_BLUE, OK_GREEN,
    OK_GREEN_BG, SLATE_BG, SLATE_BORDER, SLATE_HEADER, SLATE_INPUT, SLATE_PANEL, TEXT_MUTED,
    TEXT_PRIMARY, WARN_YELLOW, WARN_YELLOW_BG,
};
use eframe::egui::{self, Color32, Key, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    Command, CommandOutcome, ScenarioDef, SimTick, StationId, WorkerId, World, WorldView,
};

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

const S1_DEFAULT_SCENARIO_JSON: &str = include_str!("../../../scenarios/s1_manual_check.json");
const S2_WALK_SCENARIO_JSON: &str = include_str!("../../../scenarios/s2_walk_to_station.json");
const S2_DETOUR_SCENARIO_JSON: &str = include_str!("../../../scenarios/s2_detour_obstacle.json");
const S2_UNREACHABLE_SCENARIO_JSON: &str = include_str!("../../../scenarios/s2_unreachable.json");

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum SelectedTarget {
    Worker,
    Station,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum ScenarioPreset {
    S2Walk,
    S2Detour,
    S2Unreachable,
    S1Regression,
}

impl ScenarioPreset {
    const ALL: [Self; 4] = [
        Self::S2Walk,
        Self::S2Detour,
        Self::S2Unreachable,
        Self::S1Regression,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::S2Walk => "S2 直线走向设备",
            Self::S2Detour => "S2 绕障走向设备",
            Self::S2Unreachable => "S2 操作位不可达",
            Self::S1Regression => "S1 原地检查",
        }
    }

    fn load_scenario(self) -> ScenarioDef {
        match self {
            Self::S2Walk => serde_json::from_str(S2_WALK_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s2_default()),
            Self::S2Detour => serde_json::from_str(S2_DETOUR_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s2_detour_default()),
            Self::S2Unreachable => serde_json::from_str(S2_UNREACHABLE_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s2_unreachable_default()),
            Self::S1Regression => serde_json::from_str(S1_DEFAULT_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s1_default()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct SmokeRunner {
    out_dir: PathBuf,
    frames: u32,
    requested: bool,
    saved: bool,
}

pub struct PdLabApp {
    preset: ScenarioPreset,
    scenario: ScenarioDef,
    world: World,
    speed_multiplier: u32,
    selected: SelectedTarget,
    last_time_secs: Option<f64>,
    notice: Option<(String, bool)>,
    #[cfg(not(target_arch = "wasm32"))]
    smoke: Option<SmokeRunner>,
}

impl PdLabApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        smoke_dir: Option<PathBuf>,
        font_bytes: Option<Vec<u8>>,
    ) -> Self {
        let mut app = Self::new_common(cc, font_bytes);
        if let Some(dir) = smoke_dir {
            app.select_preset(ScenarioPreset::S2Detour);
            let _ = app.world.apply_command(Command::StartManualCheck {
                worker_id: app.scenario.worker.id,
                station_id: app.scenario.station.id,
                duration_ticks: None,
            });
            let _ = app.world.advance_to(SimTick(2));
            app.world.set_paused(true);
            app.notice = Some((
                "绕障步行中（t=2，预计 t=5 抵达操作位，t=10 完成检查）".to_owned(),
                false,
            ));
            app.smoke = Some(SmokeRunner {
                out_dir: dir,
                frames: 0,
                requested: false,
                saved: false,
            });
        }
        app
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_web(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        Self::new_common(cc, font_bytes)
    }

    fn new_common(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        let preset = ScenarioPreset::S2Walk;
        let scenario = preset.load_scenario();
        let world = World::new(scenario.clone()).expect("valid default scenario");
        Self {
            preset,
            scenario,
            world,
            speed_multiplier: 1,
            selected: SelectedTarget::Station,
            last_time_secs: None,
            notice: None,
            #[cfg(not(target_arch = "wasm32"))]
            smoke: None,
        }
    }

    fn select_preset(&mut self, preset: ScenarioPreset) {
        let scenario = preset.load_scenario();
        let world = World::new(scenario.clone()).expect("valid built-in preset scenario");
        self.preset = preset;
        self.scenario = scenario;
        self.world = world;
        self.notice = Some((format!("已载入预设：{}", self.scenario.title), false));
    }

    fn start_manual_check(&mut self, worker_id: WorkerId, station_id: StationId) {
        match self.world.apply_command(Command::StartManualCheck {
            worker_id,
            station_id,
            duration_ticks: None,
        }) {
            CommandOutcome::Accepted {
                job_id,
                start_tick,
                expected_end_tick,
            } => {
                self.world.set_paused(false);
                self.notice = Some((
                    format!(
                        "已启动检查 {job_id}（t={start_tick} 开始，预计 t={expected_end_tick} 完成）"
                    ),
                    false,
                ));
            }
            CommandOutcome::Rejected { reason } => {
                self.notice = Some((format!("命令被拒绝：{reason}"), true));
            }
            _ => {}
        }
    }

    fn reset_world(&mut self) {
        self.world = World::new(self.scenario.clone()).expect("valid scenario");
        self.notice = Some(("场景已重置到 t=0 初始状态（已暂停）".to_owned(), false));
    }
}

impl eframe::App for PdLabApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now_secs = ctx.input(|i| i.time);
        let dt_secs = match self.last_time_secs {
            Some(prev) => (now_secs - prev).clamp(0.0, 0.25),
            None => 0.0,
        };
        self.last_time_secs = Some(now_secs);

        if ctx.input(|i| i.key_pressed(Key::Space)) {
            let next_paused = !self.world.is_paused();
            self.world.set_paused(next_paused);
        }

        if !self.world.is_paused() {
            self.world.advance_real_time(dt_secs, self.speed_multiplier);
            ctx.request_repaint();
        }

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(smoke) = self.smoke.as_mut() {
            smoke.frames += 1;
            if smoke.frames >= 4 && !smoke.requested {
                smoke.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            let image = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = image
                && !smoke.saved
            {
                let out_path = smoke.out_dir.join("s2_native_exe.png");
                if save_png(&out_path, &img).is_ok() {
                    smoke.saved = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
        }

        let view = self.world.view();

        // Top Header + Transport Toolbar + Scenario Presets
        egui::TopBottomPanel::top("s2_topbar")
            .frame(
                egui::Frame::none()
                    .fill(SLATE_HEADER)
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::rw_chip(ui, "S2 微世界", AMBER_BRIGHT, AMBER_DARK_BG, AMBER);
                    ui.label(
                        egui::RichText::new(&view.scenario_title)
                            .strong()
                            .size(14.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.separator();

                    ui.label(
                        egui::RichText::new(format!("模拟时钟 t = {} tick", view.now_tick))
                            .strong()
                            .monospace()
                            .size(13.5)
                            .color(AMBER_BRIGHT),
                    );

                    if view.paused {
                        theme::rw_chip(ui, "已暂停", WARN_YELLOW, WARN_YELLOW_BG, WARN_YELLOW);
                    } else {
                        theme::rw_chip(
                            ui,
                            &format!("运行中 {}x", self.speed_multiplier),
                            OK_GREEN,
                            OK_GREEN_BG,
                            OK_GREEN,
                        );
                    }

                    theme::rw_chip(
                        ui,
                        &format!("已完成检查: {}", view.completed_count),
                        INFO_BLUE,
                        SLATE_INPUT,
                        SLATE_BORDER_LIGHT_FALLBACK,
                    );

                    if can_quit_app() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("退出桌面").clicked() {
                                #[cfg(not(target_arch = "wasm32"))]
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_button(ui, "开始检查 (Start)").clicked() {
                        self.start_manual_check(view.worker.id, view.station.id);
                    }
                    let play_label = if view.paused {
                        "继续 (Play)"
                    } else {
                        "暂停 (Pause)"
                    };
                    if theme::seg_button(ui, play_label, !view.paused).clicked() {
                        self.world.set_paused(!view.paused);
                    }
                    if ui.button("单步 +1 Tick").clicked() {
                        self.world.set_paused(true);
                        self.world.step_tick();
                    }
                    if ui.button("推进 +5 Ticks").clicked() {
                        self.world.set_paused(true);
                        let target = SimTick(view.now_tick.0.saturating_add(5));
                        let _ = self.world.advance_to(target);
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("倍速:").color(TEXT_MUTED));
                    for mult in [1u32, 2, 5] {
                        if theme::seg_button(ui, &format!("{mult}x"), self.speed_multiplier == mult)
                            .clicked()
                        {
                            self.speed_multiplier = mult;
                        }
                    }
                    ui.separator();
                    if ui.button("重置场景 (Reset)").clicked() {
                        self.reset_world();
                    }
                });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("实验预设:").color(TEXT_MUTED));
                    for preset in ScenarioPreset::ALL {
                        if theme::seg_button(ui, preset.label(), self.preset == preset).clicked() {
                            self.select_preset(preset);
                        }
                    }
                });

                if let Some((msg, is_err)) = &self.notice {
                    ui.add_space(4.0);
                    let (fg, bg, border) = if *is_err {
                        (DANGER_RED, DANGER_RED_BG, DANGER_RED)
                    } else {
                        (OK_GREEN, OK_GREEN_BG, OK_GREEN)
                    };
                    theme::rw_chip(ui, msg, fg, bg, border);
                }
            });

        // Right Inspector + Authoritative Core Logs
        egui::SidePanel::right("s2_inspector")
            .resizable(true)
            .default_width(370.0)
            .min_width(300.0)
            .frame(
                egui::Frame::none()
                    .fill(SLATE_PANEL)
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                self.render_inspector_panel(ui, &view);
            });

        // Center 8x6 Micro-World Canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SLATE_BG))
            .show(ctx, |ui| {
                self.render_room_canvas(ui, &view);
            });
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

const SLATE_BORDER_LIGHT_FALLBACK: Color32 = Color32::from_rgb(82, 95, 110);

impl PdLabApp {
    fn render_room_canvas(&mut self, ui: &mut egui::Ui, view: &WorldView) {
        let avail = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(avail, egui::Sense::click());
        let painter = ui.painter_at(avail);

        painter.rect_filled(avail, 0.0, SLATE_BG);

        let cols = view.room.width as f32;
        let rows = view.room.height as f32;
        let pad = 42.0_f32;
        let cell = ((avail.width() - pad * 2.0) / cols)
            .min((avail.height() - pad * 2.0 - 28.0) / rows)
            .clamp(36.0, 96.0);

        let board_w = cols * cell;
        let board_h = rows * cell;
        let origin = Pos2::new(
            avail.center().x - board_w * 0.5,
            avail.center().y - board_h * 0.5 + 8.0,
        );
        let board_rect = Rect::from_min_size(origin, Vec2::new(board_w, board_h));

        // Room title above grid
        painter.text(
            Pos2::new(board_rect.left(), board_rect.top() - 18.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "固定实验间 {}×{} · 1 tick = 1s · 步行+检查 [0, W) + [W, W+D)",
                view.room.width, view.room.height
            ),
            egui::FontId::proportional(13.0),
            TEXT_MUTED,
        );

        let cell_rect = |gx: i32, gy: i32| -> Rect {
            Rect::from_min_size(
                Pos2::new(origin.x + gx as f32 * cell, origin.y + gy as f32 * cell),
                Vec2::splat(cell),
            )
        };

        // Floor tiles
        for y in 0..view.room.height {
            for x in 0..view.room.width {
                let r = cell_rect(x as i32, y as i32);
                let checker = (x + y) % 2 == 0;
                let fill = if checker {
                    Color32::from_rgb(203, 211, 219)
                } else {
                    Color32::from_rgb(193, 202, 211)
                };
                painter.rect_filled(r, 0.0, fill);
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 78, 92, 42)),
                );
                painter.text(
                    Pos2::new(r.left() + 4.0, r.top() + 3.0),
                    egui::Align2::LEFT_TOP,
                    format!("{x},{y}"),
                    egui::FontId::monospace(9.5),
                    Color32::from_rgba_unmultiplied(60, 74, 88, 130),
                );
            }
        }

        // Wall / obstacle cells (Impassable)
        for obs in &view.obstacles {
            let obs_rect = cell_rect(obs.x, obs.y).shrink(2.0);
            painter.rect_filled(obs_rect, Rounding::same(3.0), Color32::from_rgb(51, 65, 85));
            painter.rect_stroke(
                obs_rect,
                Rounding::same(3.0),
                Stroke::new(2.0_f32, Color32::from_rgb(30, 41, 59)),
            );
            painter.text(
                obs_rect.center(),
                egui::Align2::CENTER_CENTER,
                "墙体",
                egui::FontId::proportional(11.0),
                Color32::from_rgb(203, 213, 225),
            );
        }

        // Room perimeter walls
        painter.rect_stroke(
            board_rect.expand(2.0),
            2.0,
            Stroke::new(4.0_f32, Color32::from_rgb(71, 85, 105)),
        );

        // Interaction cell marker
        let inter_rect = cell_rect(
            view.station.interaction_pos.x,
            view.station.interaction_pos.y,
        );
        painter.rect_stroke(
            inter_rect.shrink(4.0),
            Rounding::same(4.0),
            Stroke::new(2.0_f32, INFO_BLUE),
        );
        painter.text(
            Pos2::new(inter_rect.center().x, inter_rect.bottom() - 4.0),
            egui::Align2::CENTER_BOTTOM,
            "操作位",
            egui::FontId::proportional(10.5),
            Color32::from_rgb(30, 64, 175),
        );

        // Planned path overlay while worker is walking
        if view.worker.moving && !view.worker.path_remaining.is_empty() {
            let mut prev = cell_rect(view.worker.pos.x, view.worker.pos.y).center();
            for step in &view.worker.path_remaining {
                let next = cell_rect(step.x, step.y).center();
                painter.line_segment([prev, next], Stroke::new(3.0_f32, INFO_BLUE));
                painter.circle_filled(next, 4.0_f32, INFO_BLUE);
                prev = next;
            }
        }

        // Station footprint box (Impassable)
        let station_rect = cell_rect(view.station.footprint_pos.x, view.station.footprint_pos.y)
            .shrink(cell * 0.10);
        let station_busy = view.station.occupied_by.is_some();
        let station_fill = if station_busy {
            Color32::from_rgb(56, 72, 92)
        } else {
            Color32::from_rgb(66, 78, 90)
        };
        let station_border = if self.selected == SelectedTarget::Station {
            AMBER_BRIGHT
        } else if station_busy {
            INFO_BLUE
        } else {
            Color32::from_rgb(148, 163, 184)
        };
        painter.rect_filled(station_rect, Rounding::same(6.0), station_fill);
        painter.rect_stroke(
            station_rect,
            Rounding::same(6.0),
            Stroke::new(2.5_f32, station_border),
        );

        // Equipment inner panel detail
        let inner = station_rect.shrink(cell * 0.14);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x, inner.min.y + 12.0),
                Vec2::new(inner.width(), (inner.height() - 14.0).max(10.0) * 0.45),
            ),
            Rounding::same(3.0),
            if station_busy {
                Color32::from_rgb(14, 116, 144)
            } else {
                Color32::from_rgb(30, 41, 59)
            },
        );
        painter.text(
            Pos2::new(station_rect.center().x, station_rect.top() + 4.0),
            egui::Align2::CENTER_TOP,
            &view.station.name,
            egui::FontId::proportional(11.0),
            TEXT_PRIMARY,
        );

        // Progress or reserved badge sourced directly from WorldView
        if view.station.occupied_by.is_some() && view.worker.moving {
            painter.text(
                Pos2::new(station_rect.center().x, station_rect.bottom() - 6.0),
                egui::Align2::CENTER_BOTTOM,
                "已预约",
                egui::FontId::proportional(10.5),
                WARN_YELLOW,
            );
        } else if view.worker.busy && !view.worker.moving && view.worker.total_duration > 0 {
            let ratio = (view.worker.ticks_spent as f32 / view.worker.total_duration as f32)
                .clamp(0.0, 1.0);
            let bar_bg = Rect::from_min_size(
                Pos2::new(station_rect.left() + 6.0, station_rect.bottom() - 14.0),
                Vec2::new(station_rect.width() - 12.0, 8.0),
            );
            painter.rect_filled(bar_bg, Rounding::same(2.0), Color32::from_rgb(15, 23, 42));
            let bar_fg = Rect::from_min_size(
                bar_bg.min,
                Vec2::new((bar_bg.width() * ratio).max(2.0), bar_bg.height()),
            );
            painter.rect_filled(bar_fg, Rounding::same(2.0), OK_GREEN);
            painter.text(
                Pos2::new(station_rect.center().x, bar_bg.top() - 2.0),
                egui::Align2::CENTER_BOTTOM,
                format!("{}/{}", view.worker.ticks_spent, view.worker.total_duration),
                egui::FontId::monospace(10.5),
                AMBER_BRIGHT,
            );
        }

        // Worker pawn token at worker.pos
        let worker_cell = cell_rect(view.worker.pos.x, view.worker.pos.y);
        let worker_center = worker_cell.center();
        let worker_radius = cell * 0.24;
        painter.circle_filled(
            worker_center,
            worker_radius,
            if view.worker.moving {
                INFO_BLUE
            } else if view.worker.busy {
                Color32::from_rgb(22, 163, 74)
            } else {
                Color32::from_rgb(241, 245, 249)
            },
        );
        painter.circle_stroke(
            worker_center,
            worker_radius,
            Stroke::new(
                2.5_f32,
                if self.selected == SelectedTarget::Worker {
                    AMBER_BRIGHT
                } else {
                    Color32::from_rgb(30, 41, 59)
                },
            ),
        );
        painter.text(
            Pos2::new(worker_center.x, worker_center.y - worker_radius - 4.0),
            egui::Align2::CENTER_BOTTOM,
            &view.worker.name,
            egui::FontId::proportional(11.5),
            Color32::from_rgb(15, 23, 42),
        );

        // Handle canvas click selection
        if response.clicked()
            && let Some(click_pos) = response.interact_pointer_pos()
        {
            if worker_center.distance(click_pos) <= worker_radius + 8.0 {
                self.selected = SelectedTarget::Worker;
            } else if station_rect.contains(click_pos) {
                self.selected = SelectedTarget::Station;
            }
        }
    }

    fn render_inspector_panel(&mut self, ui: &mut egui::Ui, view: &WorldView) {
        theme::rw_card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("实体状态检查器")
                        .strong()
                        .size(13.0)
                        .color(AMBER_BRIGHT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::seg_button(ui, "设备", self.selected == SelectedTarget::Station)
                        .clicked()
                    {
                        self.selected = SelectedTarget::Station;
                    }
                    if theme::seg_button(ui, "人员", self.selected == SelectedTarget::Worker)
                        .clicked()
                    {
                        self.selected = SelectedTarget::Worker;
                    }
                });
            });
            ui.separator();

            match self.selected {
                SelectedTarget::Station => {
                    ui.label(
                        egui::RichText::new(format!("{} ({})", view.station.name, view.station.id))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(format!(
                        "占地格(不可穿): ({}, {})  |  操作位: ({}, {})",
                        view.station.footprint_pos.x,
                        view.station.footprint_pos.y,
                        view.station.interaction_pos.x,
                        view.station.interaction_pos.y
                    ));
                    ui.label(format!(
                        "配置检查时长: {} ticks  |  房间障碍数: {}",
                        view.station.default_check_duration_ticks,
                        view.obstacles.len()
                    ));
                    match view.station.occupied_by {
                        Some(occ) => {
                            let mode = if view.worker.moving {
                                "在途预约"
                            } else {
                                "在位作业"
                            };
                            ui.colored_label(
                                WARN_YELLOW,
                                format!("容量占用 ({mode}): 1/1 · {} / {}", occ.worker_id, occ.job_id),
                            );
                        }
                        None => {
                            ui.colored_label(OK_GREEN, "容量占用: 0/1 · 空闲可接单");
                        }
                    }
                }
                SelectedTarget::Worker => {
                    ui.label(
                        egui::RichText::new(format!("{} ({})", view.worker.name, view.worker.id))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(format!(
                        "当前位置: ({}, {})",
                        view.worker.pos.x, view.worker.pos.y
                    ));
                    if let Some(job_id) = view.worker.active_job_id {
                        if view.worker.moving {
                            ui.colored_label(
                                INFO_BLUE,
                                format!(
                                    "状态: 行走前往操作位 ({job_id}) · 剩余 {} 步（随后检查 {} ticks）",
                                    view.worker.path_remaining.len(),
                                    view.worker.ticks_remaining
                                ),
                            );
                        } else {
                            ui.colored_label(
                                OK_GREEN,
                                format!(
                                    "状态: 正在执行 {job_id} ({}/{} ticks, 剩余 {} ticks)",
                                    view.worker.ticks_spent,
                                    view.worker.total_duration,
                                    view.worker.ticks_remaining
                                ),
                            );
                        }
                    } else {
                        ui.colored_label(TEXT_MUTED, "状态: 空闲（无当前 Job）");
                    }
                }
            }
        });

        ui.add_space(8.0);
        theme::rw_card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new(format!("完成记录 ({})", view.completions.len()))
                    .strong()
                    .size(13.0)
                    .color(AMBER_BRIGHT),
            );
            ui.separator();
            if view.completions.is_empty() {
                ui.label(egui::RichText::new("尚无已完成的检查任务").color(TEXT_MUTED));
            } else {
                for rec in view.completions.iter().rev().take(6) {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} | 步行 {} + 检查 {} | t=[{}, {})",
                            rec.job_id,
                            rec.walk_ticks,
                            rec.duration_ticks,
                            rec.start_tick,
                            rec.completed_tick
                        ))
                        .monospace()
                        .size(11.5),
                    );
                }
            }
        });

        ui.add_space(8.0);
        theme::rw_card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("内核状态日志")
                    .strong()
                    .size(13.0)
                    .color(AMBER_BRIGHT),
            );
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for entry in view.logs.iter().rev() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("[t={}]", entry.tick))
                                    .monospace()
                                    .size(11.0)
                                    .color(AMBER),
                            );
                            ui.label(
                                egui::RichText::new(&entry.message)
                                    .size(11.5)
                                    .color(TEXT_PRIMARY),
                            );
                        });
                    }
                });
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save_png(path: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, image.width() as u32, image.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
    for px in &image.pixels {
        bytes.extend_from_slice(&px.to_array());
    }
    writer.write_image_data(&bytes).map_err(|e| e.to_string())
}
