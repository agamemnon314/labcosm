use crate::platform::can_quit_app;
use crate::theme::{
    self, AMBER, AMBER_BRIGHT, AMBER_DARK_BG, DANGER_RED, DANGER_RED_BG, INFO_BLUE, OK_GREEN,
    OK_GREEN_BG, SLATE_BG, SLATE_BORDER, SLATE_HEADER, SLATE_INPUT, SLATE_PANEL, TEXT_MUTED,
    TEXT_PRIMARY, WARN_YELLOW, WARN_YELLOW_BG,
};
use eframe::egui::{self, Color32, Key, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    Command, CommandOutcome, ScenarioDef, SimTick, TaskId, TaskKind, TaskStatus, WorkerId, World,
    WorldView,
};

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

const S1_DEFAULT_SCENARIO_JSON: &str = include_str!("../../../scenarios/s1_manual_check.json");
const S2_DETOUR_SCENARIO_JSON: &str = include_str!("../../../scenarios/s2_detour_obstacle.json");
const S3_QUEUE_SCENARIO_JSON: &str = include_str!("../../../scenarios/s3_sequential_queue.json");
const S4_CANCEL_SCENARIO_JSON: &str = include_str!("../../../scenarios/s4_cancel_and_replace.json");
const S5_WALK_CONTENTION_JSON: &str =
    include_str!("../../../scenarios/s5_two_workers_walk_contention.json");
const S6_AUTONOMOUS_SCENARIO_JSON: &str =
    include_str!("../../../scenarios/s6_autonomous_check.json");

const AUTO_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
const W2_ORANGE: Color32 = Color32::from_rgb(251, 146, 60);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum SelectedTarget {
    Station,
    Worker(WorkerId),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum ScenarioPreset {
    S6Autonomous,
    S5Contention,
    S4CancelReplace,
    S3Queue,
    S2Detour,
    S1Regression,
}

impl ScenarioPreset {
    const ALL: [Self; 6] = [
        Self::S6Autonomous,
        Self::S5Contention,
        Self::S4CancelReplace,
        Self::S3Queue,
        Self::S2Detour,
        Self::S1Regression,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::S6Autonomous => "S6 自动自检",
            Self::S5Contention => "S5 双人争抢设备",
            Self::S4CancelReplace => "S4 途中取消重开",
            Self::S3Queue => "S3 连续排队检查",
            Self::S2Detour => "S2 绕障走向设备",
            Self::S1Regression => "S1 原地检查",
        }
    }

    fn load_scenario(self) -> ScenarioDef {
        match self {
            Self::S6Autonomous => serde_json::from_str(S6_AUTONOMOUS_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s6_default()),
            Self::S5Contention => serde_json::from_str(S5_WALK_CONTENTION_JSON)
                .unwrap_or_else(|_| ScenarioDef::s5_walk_contention_default()),
            Self::S4CancelReplace => serde_json::from_str(S4_CANCEL_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s4_default()),
            Self::S3Queue => serde_json::from_str(S3_QUEUE_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s3_default()),
            Self::S2Detour => serde_json::from_str(S2_DETOUR_SCENARIO_JSON)
                .unwrap_or_else(|_| ScenarioDef::s2_detour_default()),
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
            app.select_preset(ScenarioPreset::S6Autonomous);
            let _ = app.world.apply_command(Command::EnqueueManualCheck {
                station_id: app.scenario.station.id,
                duration_ticks: None,
            });
            let _ = app.world.advance_to(SimTick(5));
            app.world.set_paused(true);
            app.notice = Some((
                "人机分离运行中（t=5：W1 已释放空闲，设备独立自动推进 3/6，T2 待办排队中）"
                    .to_owned(),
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
        let preset = ScenarioPreset::S6Autonomous;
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
        self.selected = SelectedTarget::Station;
        self.notice = Some((format!("已载入预设：{}", self.scenario.title), false));
    }

    fn run_command(&mut self, cmd: Command, unpause_on_accept: bool) {
        match self.world.apply_command(cmd) {
            CommandOutcome::Accepted {
                job_id,
                start_tick,
                expected_end_tick,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                self.notice = Some((
                    format!(
                        "已启动作业 {job_id}（t={start_tick} 开始，预计 t={expected_end_tick} 完成）"
                    ),
                    false,
                ));
            }
            CommandOutcome::TaskEnqueued {
                task_id,
                started_job_id,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                let msg = match started_job_id {
                    Some(jid) => format!("已新增待办 {task_id} 并立即开跑 {jid}"),
                    None => format!("已新增待办 {task_id}（排队等待设备/人员空闲）"),
                };
                self.notice = Some((msg, false));
            }
            CommandOutcome::RequestSubmitted {
                request_id,
                granted_job_id,
            } => {
                let msg = match granted_job_id {
                    Some(jid) => format!("申请 {request_id} 已核准并启动 {jid}"),
                    None => format!("申请 {request_id} 已进入等待队列"),
                };
                self.notice = Some((msg, false));
            }
            CommandOutcome::WaitRequestCancelled { request_id } => {
                self.notice = Some((format!("已撤销等待请求 {request_id}"), false));
            }
            CommandOutcome::Cancelled {
                task_id,
                job_id,
                cancelled_tick,
            } => {
                let target = task_id
                    .map(|t| t.to_string())
                    .or_else(|| job_id.map(|j| j.to_string()))
                    .unwrap_or_else(|| "任务".to_owned());
                self.notice = Some((
                    format!("已于 t={cancelled_tick} 取消 {target} 并统一清场释放"),
                    false,
                ));
            }
            CommandOutcome::Rejected { reason } => {
                self.notice = Some((format!("命令被拒绝：{reason}"), true));
            }
        }
    }

    fn cancel_most_relevant(&mut self, view: &WorldView) {
        if let Some(t) = view.tasks.iter().find(|t| {
            matches!(
                t.status,
                TaskStatus::InProgress { .. } | TaskStatus::AutonomousRunning { .. }
            )
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false);
            return;
        }
        if let Some(t) = view
            .tasks
            .iter()
            .find(|t| matches!(t.status, TaskStatus::Pending))
        {
            self.run_command(Command::CancelTask { task_id: t.id }, false);
            return;
        }
        if let Some(jid) = view.workers.iter().find_map(|w| w.active_job_id) {
            self.run_command(Command::CancelJob { job_id: jid }, false);
            return;
        }
        self.notice = Some(("当前无进行中或待办中的可取消任务".to_owned(), true));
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
                let out_path = smoke.out_dir.join("s6_native_exe.png");
                if save_png(&out_path, &img).is_ok() {
                    smoke.saved = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
        }

        let view = self.world.view();

        // Top Header + Transport Toolbar + Scenario Presets
        egui::TopBottomPanel::top("s6_topbar")
            .frame(
                egui::Frame::none()
                    .fill(SLATE_HEADER)
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::rw_chip(ui, "S6 微世界", AMBER_BRIGHT, AMBER_DARK_BG, AMBER);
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
                    if view.cancelled_count > 0 {
                        theme::rw_chip(
                            ui,
                            &format!("已取消: {}", view.cancelled_count),
                            WARN_YELLOW,
                            WARN_YELLOW_BG,
                            WARN_YELLOW,
                        );
                    }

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
                    if theme::primary_button(ui, "+人工检查").clicked() {
                        self.run_command(
                            Command::EnqueueManualCheck {
                                station_id: view.station.id,
                                duration_ticks: None,
                            },
                            true,
                        );
                    }
                    if theme::seg_button(ui, "+自动自检 (2+6t)", false).clicked() {
                        self.run_command(
                            Command::EnqueueAutonomousSelfCheck {
                                station_id: view.station.id,
                                setup_ticks: None,
                                auto_ticks: None,
                                assigned_worker: None,
                            },
                            true,
                        );
                    }
                    if ui.button("取消当前任务").clicked() {
                        self.cancel_most_relevant(&view);
                    }
                    ui.separator();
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

        // Right Inspector + Task/Wait Queues + Logs
        egui::SidePanel::right("s6_inspector")
            .resizable(true)
            .default_width(390.0)
            .min_width(320.0)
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

        painter.text(
            Pos2::new(board_rect.left(), board_rect.top() - 18.0),
            egui::Align2::LEFT_BOTTOM,
            format!(
                "固定实验间 {}×{} · 1 tick = 1s · 半开区间与人机独立时间线",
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

        // Planned paths for any moving workers
        for w in &view.workers {
            if w.moving && !w.path_remaining.is_empty() {
                let path_color = if w.id.0 > 1 { W2_ORANGE } else { INFO_BLUE };
                let mut prev = cell_rect(w.pos.x, w.pos.y).center();
                for step in &w.path_remaining {
                    let next = cell_rect(step.x, step.y).center();
                    painter.line_segment([prev, next], Stroke::new(3.0_f32, path_color));
                    painter.circle_filled(next, 4.0_f32, path_color);
                    prev = next;
                }
            }
        }

        // Station footprint box (Impassable)
        let station_rect = cell_rect(view.station.footprint_pos.x, view.station.footprint_pos.y)
            .shrink(cell * 0.10);
        let station_auto = view.station.autonomous.as_ref();
        let station_reserved = view.station.occupied_by.is_some();
        let station_fill = if station_auto.is_some() {
            Color32::from_rgb(30, 58, 86)
        } else if station_reserved {
            Color32::from_rgb(56, 72, 92)
        } else {
            Color32::from_rgb(66, 78, 90)
        };
        let station_border = if self.selected == SelectedTarget::Station {
            AMBER_BRIGHT
        } else if station_auto.is_some() {
            AUTO_CYAN
        } else if station_reserved {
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

        let inner = station_rect.shrink(cell * 0.14);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(inner.min.x, inner.min.y + 12.0),
                Vec2::new(inner.width(), (inner.height() - 14.0).max(10.0) * 0.45),
            ),
            Rounding::same(3.0),
            if station_auto.is_some() {
                Color32::from_rgb(14, 165, 233)
            } else if station_reserved {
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

        // Station progress / status overlay
        if let Some(auto) = station_auto {
            let ratio = if auto.total_auto_ticks > 0 {
                (auto.ticks_spent as f32 / auto.total_auto_ticks as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let bar_bg = Rect::from_min_size(
                Pos2::new(station_rect.left() + 6.0, station_rect.bottom() - 14.0),
                Vec2::new(station_rect.width() - 12.0, 8.0),
            );
            painter.rect_filled(bar_bg, Rounding::same(2.0), Color32::from_rgb(15, 23, 42));
            let bar_fg = Rect::from_min_size(
                bar_bg.min,
                Vec2::new((bar_bg.width() * ratio).max(2.0), bar_bg.height()),
            );
            painter.rect_filled(bar_fg, Rounding::same(2.0), AUTO_CYAN);
            painter.text(
                Pos2::new(station_rect.center().x, bar_bg.top() - 2.0),
                egui::Align2::CENTER_BOTTOM,
                format!("自动 {}/{}", auto.ticks_spent, auto.total_auto_ticks),
                egui::FontId::proportional(10.5),
                AUTO_CYAN,
            );
        } else if let Some(occ) = view.station.occupied_by {
            let holder = view.workers.iter().find(|w| w.id == occ.worker_id);
            if holder.is_some_and(|w| w.moving) {
                painter.text(
                    Pos2::new(station_rect.center().x, station_rect.bottom() - 6.0),
                    egui::Align2::CENTER_BOTTOM,
                    "已预约",
                    egui::FontId::proportional(10.5),
                    WARN_YELLOW,
                );
            } else if let Some(w) = holder
                && w.busy
                && w.total_duration > 0
            {
                let ratio = (w.ticks_spent as f32 / w.total_duration as f32).clamp(0.0, 1.0);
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
                    format!("人工 {}/{}", w.ticks_spent, w.total_duration),
                    egui::FontId::proportional(10.5),
                    AMBER_BRIGHT,
                );
            }
        }

        // Worker pawn tokens (with sub-cell offset if multiple workers occupy the same grid cell)
        let mut clicked_worker: Option<WorkerId> = None;
        let click_pos = if response.clicked() {
            response.interact_pointer_pos()
        } else {
            None
        };

        for (idx, w) in view.workers.iter().enumerate() {
            let same_cell_count = view.workers.iter().filter(|o| o.pos == w.pos).count();
            let same_cell_rank = view
                .workers
                .iter()
                .take(idx)
                .filter(|o| o.pos == w.pos)
                .count();
            let x_shift = if same_cell_count > 1 {
                (same_cell_rank as f32 - (same_cell_count as f32 - 1.0) * 0.5) * (cell * 0.34)
            } else {
                0.0
            };
            let base_center = cell_rect(w.pos.x, w.pos.y).center();
            let worker_center = Pos2::new(base_center.x + x_shift, base_center.y);
            let worker_radius = if same_cell_count > 1 {
                cell * 0.19
            } else {
                cell * 0.24
            };
            let fill = if w.moving {
                if w.id.0 > 1 { W2_ORANGE } else { INFO_BLUE }
            } else if w.busy {
                Color32::from_rgb(22, 163, 74)
            } else if w.id.0 > 1 {
                Color32::from_rgb(254, 215, 170)
            } else {
                Color32::from_rgb(241, 245, 249)
            };
            painter.circle_filled(worker_center, worker_radius, fill);
            painter.circle_stroke(
                worker_center,
                worker_radius,
                Stroke::new(
                    2.5_f32,
                    if self.selected == SelectedTarget::Worker(w.id) {
                        AMBER_BRIGHT
                    } else {
                        Color32::from_rgb(30, 41, 59)
                    },
                ),
            );
            painter.text(
                Pos2::new(worker_center.x, worker_center.y - worker_radius - 3.0),
                egui::Align2::CENTER_BOTTOM,
                format!("{} {}", w.id, w.name),
                egui::FontId::proportional(10.5),
                Color32::from_rgb(15, 23, 42),
            );

            if let Some(cp) = click_pos
                && worker_center.distance(cp) <= worker_radius + 8.0
            {
                clicked_worker = Some(w.id);
            }
        }

        if let Some(wid) = clicked_worker {
            self.selected = SelectedTarget::Worker(wid);
        } else if let Some(cp) = click_pos
            && station_rect.contains(cp)
        {
            self.selected = SelectedTarget::Station;
        }
    }

    fn render_inspector_panel(&mut self, ui: &mut egui::Ui, view: &WorldView) {
        theme::rw_card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("实体检查器")
                        .strong()
                        .size(13.0)
                        .color(AMBER_BRIGHT),
                );
                ui.separator();
                if theme::seg_button(ui, "设备", self.selected == SelectedTarget::Station).clicked()
                {
                    self.selected = SelectedTarget::Station;
                }
                for w in &view.workers {
                    if theme::seg_button(
                        ui,
                        &format!("{}", w.id),
                        self.selected == SelectedTarget::Worker(w.id),
                    )
                    .clicked()
                    {
                        self.selected = SelectedTarget::Worker(w.id);
                    }
                }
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
                        "占地: ({}, {})  |  操作位: ({}, {})",
                        view.station.footprint_pos.x,
                        view.station.footprint_pos.y,
                        view.station.interaction_pos.x,
                        view.station.interaction_pos.y
                    ));
                    ui.label(format!(
                        "人工默认: {}t  |  自检: {}t + {}t",
                        view.station.default_check_duration_ticks,
                        view.station.default_auto_setup_ticks,
                        view.station.default_auto_run_ticks
                    ));
                    if let Some(auto) = &view.station.autonomous {
                        ui.colored_label(
                            AUTO_CYAN,
                            format!(
                                "设备状态: 独立自动运行 {}（{}/{} ticks，余 {}，人员已释放）",
                                auto.task_id,
                                auto.ticks_spent,
                                auto.total_auto_ticks,
                                auto.ticks_remaining
                            ),
                        );
                    } else if let Some(occ) = view.station.occupied_by {
                        let moving = view
                            .workers
                            .iter()
                            .find(|w| w.id == occ.worker_id)
                            .is_some_and(|w| w.moving);
                        let mode = if moving {
                            "在途预约"
                        } else {
                            "人工在位"
                        };
                        ui.colored_label(
                            WARN_YELLOW,
                            format!(
                                "设备占用 ({mode}): 1/1 · {} / {}",
                                occ.worker_id, occ.job_id
                            ),
                        );
                    } else {
                        ui.colored_label(OK_GREEN, "设备占用: 0/1 · 空闲可接单");
                    }
                }
                SelectedTarget::Worker(wid) => {
                    if let Some(w) = view.workers.iter().find(|w| w.id == wid) {
                        ui.label(
                            egui::RichText::new(format!("{} ({})", w.name, w.id))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(format!("当前位置: ({}, {})", w.pos.x, w.pos.y));
                        if let Some(job_id) = w.active_job_id {
                            if w.moving {
                                ui.colored_label(
                                    INFO_BLUE,
                                    format!(
                                        "状态: 行走中 ({job_id}) · 剩余 {} 步（随后 {} ticks）",
                                        w.path_remaining.len(),
                                        w.ticks_remaining
                                    ),
                                );
                            } else {
                                ui.colored_label(
                                    OK_GREEN,
                                    format!(
                                        "状态: 执行 {job_id} ({}/{} ticks, 剩余 {} ticks)",
                                        w.ticks_spent, w.total_duration, w.ticks_remaining
                                    ),
                                );
                            }
                        } else {
                            ui.colored_label(TEXT_MUTED, "状态: 空闲（无当前 Job）");
                        }
                    }
                }
            }
        });

        ui.add_space(6.0);
        let mut cancel_task_req: Option<TaskId> = None;
        theme::rw_card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "任务与等待队列（任务 {} · 等候 {}）",
                    view.tasks.len(),
                    view.wait_queue.len()
                ))
                .strong()
                .size(13.0)
                .color(AMBER_BRIGHT),
            );
            ui.separator();
            if view.tasks.is_empty() {
                ui.label(egui::RichText::new("任务队列为空").color(TEXT_MUTED));
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("tasks_scroll")
                    .max_height(130.0)
                    .show(ui, |ui| {
                        for t in &view.tasks {
                            let kind_label = match t.kind {
                                TaskKind::ManualCheck { duration_ticks } => {
                                    format!("人工 {duration_ticks}t")
                                }
                                TaskKind::AutonomousSelfCheck {
                                    setup_ticks,
                                    auto_ticks,
                                } => format!("自检 {setup_ticks}+{auto_ticks}t"),
                            };
                            let (status_label, color, can_cancel) = match t.status {
                                TaskStatus::Pending => ("待办", TEXT_MUTED, true),
                                TaskStatus::InProgress { worker_id, .. } => {
                                    if worker_id.0 > 1 {
                                        ("W2执行中", W2_ORANGE, true)
                                    } else {
                                        ("人工中", OK_GREEN, true)
                                    }
                                }
                                TaskStatus::AutonomousRunning { .. } => {
                                    ("自动运行中", AUTO_CYAN, true)
                                }
                                TaskStatus::Completed { completed_tick, .. } => {
                                    let _ = completed_tick;
                                    ("已完成", INFO_BLUE, false)
                                }
                                TaskStatus::Cancelled { .. } => ("已取消", DANGER_RED, false),
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} | {kind_label}", t.id))
                                        .monospace()
                                        .size(11.0),
                                );
                                ui.colored_label(color, status_label);
                                if can_cancel && ui.small_button("取消").clicked() {
                                    cancel_task_req = Some(t.id);
                                }
                            });
                        }
                    });
            }
            if !view.wait_queue.is_empty() {
                ui.separator();
                for req in &view.wait_queue {
                    ui.colored_label(
                        WARN_YELLOW,
                        format!("等待: {} · {} 申请 {}", req.id, req.worker_id, req.task_id),
                    );
                }
            }
        });
        if let Some(tid) = cancel_task_req {
            self.run_command(Command::CancelTask { task_id: tid }, false);
        }

        ui.add_space(6.0);
        theme::rw_card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "完成 ({}) / 取消 ({})",
                    view.completions.len(),
                    view.cancellations.len()
                ))
                .strong()
                .size(13.0)
                .color(AMBER_BRIGHT),
            );
            ui.separator();
            if view.completions.is_empty() && view.cancellations.is_empty() {
                ui.label(egui::RichText::new("尚无结束记录").color(TEXT_MUTED));
            } else {
                for rec in view.completions.iter().rev().take(4) {
                    let auto_part = if rec.auto_ticks > 0 {
                        format!("+自{}", rec.auto_ticks)
                    } else {
                        String::new()
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "✓ {} ({}) | 步{}+人{}{auto_part} | t=[{}, {})",
                            rec.job_id,
                            rec.worker_id,
                            rec.walk_ticks,
                            rec.duration_ticks,
                            rec.start_tick,
                            rec.completed_tick
                        ))
                        .monospace()
                        .size(11.0),
                    );
                }
                for cre in view.cancellations.iter().rev().take(2) {
                    let id_str = cre
                        .task_id
                        .map(|t| t.to_string())
                        .or_else(|| cre.job_id.map(|j| j.to_string()))
                        .unwrap_or_else(|| "-".to_owned());
                    ui.colored_label(
                        WARN_YELLOW,
                        format!("✕ {id_str} 于 t={} 取消", cre.cancelled_tick),
                    );
                }
            }
        });

        ui.add_space(6.0);
        theme::rw_card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("内核状态日志")
                    .strong()
                    .size(13.0)
                    .color(AMBER_BRIGHT),
            );
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("logs_scroll")
                .max_height(190.0)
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
                                    .size(11.0)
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
