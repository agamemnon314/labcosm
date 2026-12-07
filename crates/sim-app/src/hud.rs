use crate::assets::{
    ALL_WORK_CATS, BUILTIN_SCENARIOS, create_random_worker, format_assignment_label_zh,
    format_duration_human_zh, format_sim_clock, orientation_label_zh, priority_label_zh,
    work_selection_label_zh,
};
use crate::canvas::{BlueprintTool, LabCanvas, SelectedEntity, draw_worker_portrait};
use crate::platform::can_quit_app;
use crate::replay::AgentReplayController;
use crate::sprites::{MiniIconKind, draw_mini_icon};
use crate::theme::{
    AMBER, AMBER_BRIGHT, AMBER_DARK_BG, DANGER_RED, DANGER_RED_BG, INFO_BLUE, OK_GREEN,
    OK_GREEN_BG, SLATE_BORDER, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW, WARN_YELLOW_BG,
    danger_button, primary_button, rw_card_frame, rw_chip, rw_titlebar, rw_window_frame,
    seg_button,
};
use eframe::egui::{self, Align2, Area, Color32, Id, Order, Stroke};
use sim_core::commands::Command;
use sim_core::dispatch::{MAX_QUEUED_JOBS, WorkSelectionMode};
use sim_core::ids::WorkerId;
use sim_core::jobs::OrderPriority;
use sim_core::policy::{
    AutoRestockRule, BacklogStandbyRule, DirtyCleaningBoostRule, StandingPolicySet,
};
use sim_core::scenario::{Scenario, StationAvailability, StationKind, TimeAssignment};
use sim_core::snapshot::{BranchComparisonReport, Snapshot};
use sim_core::spatial::{GridPos, TileKind};
use sim_core::tasks::{TaskId, TaskStatus};
use sim_core::think_tree::{JobGiverKind, ThinkOption};
use sim_core::view::WorldView;

fn decision_label(option: &ThinkOption) -> &'static str {
    match option {
        ThinkOption::PunchIn => "打卡上班",
        ThinkOption::PunchOut => "下班离园",
        ThinkOption::Personal(activity) => activity.label_zh(),
        ThinkOption::LabWork => "接手可执行的实验或清洁工作",
    }
}

fn task_label(view: &WorldView, id: &TaskId) -> String {
    view.tasks
        .iter()
        .find(|task| &task.id == id)
        .map(|task| task.label_zh.clone())
        .unwrap_or_else(|| match id {
            TaskId::AdvanceOrder {
                order_id,
                stage_index,
            } => format!("订单 {order_id} · 第 {} 步", stage_index + 1),
            TaskId::CleanStation { station_id, .. } => {
                let name = view
                    .stations
                    .iter()
                    .find(|station| &station.id == station_id)
                    .map(|station| station.name_zh.as_str())
                    .unwrap_or(station_id.as_str());
                format!("清洁 {name}")
            }
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DrawerKind {
    Policies,
    Architect,
    Workers,
    Tasks,
    Schedule,
    Orders,
    Flow,
    Ops,
    Log,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Overview,
    Needs,
    Reservations,
    Metrics,
}

#[derive(Clone)]
pub struct SavedSnapshotEntry {
    pub label: String,
    pub now_ms: u64,
    pub state_hash: String,
    pub snapshot: Snapshot,
}

pub enum HudAction {
    None,
    Command(Command),
    SetSpeed(u8),
    StepNextEvent,
    Select(Option<SelectedEntity>),
    FocusTile(GridPos),
    CenterMap,
    PickArchitectTool(Option<BlueprintTool>),
    RotateArchitect,
    SaveSnapshot(String),
    RestoreSnapshot(Box<Snapshot>),
    ImportSnapshotFile,
    ExportSnapshotFile,
    ExportCommandLogFile,
    RunBranchCompare {
        snap_idx: usize,
        horizon_ms: u64,
        preset_b: usize,
    },
    LoadBuiltinScenario(&'static str),
    OpenWizard,
    OpenBlueprint,
    ExportGodToWizard,
    StartAgentDemoReplay,
    ImportAgentReplayFile,
    StopAgentReplay,
    QuitApp,
}

pub struct HudState {
    pub active_drawer: Option<DrawerKind>,
    pub inspector_tab: InspectorTab,
    pub game_menu_open: bool,
    pub legend_open: bool,
    pub speed_multiplier: u8,
    pub banner_text: Option<(String, bool, f64)>,
    pub active_schedule_brush: TimeAssignment,
    pub schedule_clipboard: Option<Vec<TimeAssignment>>,
    pub new_order_code: String,
    pub new_order_recipe_idx: usize,
    pub new_order_prio: OrderPriority,
    pub room_label_input: String,
    pub snap_label_input: String,
    pub cmp_snap_idx: usize,
    pub cmp_preset_b: usize,
    pub cmp_horizon_min: i32,
    pub last_comparison: Option<BranchComparisonReport>,
    pub policy_draft: Option<StandingPolicySet>,
    pub policy_scenario_id: String,
    pub inspector_hidden_manual: bool,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            active_drawer: None,
            inspector_tab: InspectorTab::Overview,
            game_menu_open: false,
            legend_open: false,
            speed_multiplier: 0,
            banner_text: None,
            active_schedule_brush: TimeAssignment::Work,
            schedule_clipboard: None,
            new_order_code: String::new(),
            new_order_recipe_idx: 0,
            new_order_prio: OrderPriority::Normal,
            room_label_input: String::new(),
            snap_label_input: String::new(),
            cmp_snap_idx: 0,
            cmp_preset_b: 0,
            cmp_horizon_min: 60,
            last_comparison: None,
            policy_draft: None,
            policy_scenario_id: String::new(),
            inspector_hidden_manual: false,
        }
    }
}

impl HudState {
    pub fn show_banner(&mut self, msg: impl Into<String>, is_err: bool, now_sec: f64) {
        self.banner_text = Some((msg.into(), is_err, now_sec + 4.5));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        scenario: &Scenario,
        canvas: &mut LabCanvas,
        selected: Option<&SelectedEntity>,
        snapshots: &[SavedSnapshotEntry],
        replay: &AgentReplayController,
        current_scenario_id: &str,
    ) -> HudAction {
        let mut act = HudAction::None;
        let screen = ctx.screen_rect();
        let time_now = ctx.input(|i| i.time);

        if let Some((_, _, exp)) = &self.banner_text
            && time_now > *exp
        {
            self.banner_text = None;
        }
        if !view.god_mode && self.active_drawer == Some(DrawerKind::Architect) {
            self.active_drawer = None;
            canvas.active_tool = None;
        }
        if self.policy_scenario_id != view.scenario_id {
            self.policy_scenario_id = view.scenario_id.clone();
            self.policy_draft = None;
        }

        // Pause vignette border
        if self.speed_multiplier == 0 {
            ctx.layer_painter(egui::LayerId::new(Order::Background, Id::new("pause_rim")))
                .rect_stroke(
                    screen.shrink(1.0),
                    0.0,
                    Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(245, 158, 11, 110)),
                );
        }

        // 1. Top-Left Resource Readout & Toast
        Area::new(Id::new("hud_top_left"))
            .anchor(Align2::LEFT_TOP, egui::vec2(8.0, 8.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    let tot_res: u64 = view.materials.iter().map(|m| m.shelf_reservable).sum();
                    let tot_shelf: u64 =
                        view.materials.iter().map(|m| m.shelf_available_total).sum();
                    let tot_issued: u64 = view.materials.iter().map(|m| m.issued_unconsumed).sum();
                    let any_zero = view.materials.iter().any(|m| m.shelf_reservable == 0);

                    rw_window_frame()
                        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_width(210.0);
                            let mat_txt = if view.materials.len() == 1 {
                                format!("{}: {}/{}", view.materials[0].name_zh, tot_res, tot_shelf)
                            } else {
                                format!(
                                    "试剂耗材({}类): {}/{}{}",
                                    view.materials.len(),
                                    tot_res,
                                    tot_shelf,
                                    if tot_issued > 0 {
                                        format!(" +{tot_issued}")
                                    } else {
                                        String::new()
                                    }
                                )
                            };
                            ui.horizontal(|ui| {
                                draw_mini_icon(
                                    ui,
                                    MiniIconKind::Kit,
                                    13.0,
                                    if any_zero { WARN_YELLOW } else { AMBER_BRIGHT },
                                );
                                ui.label(
                                    egui::RichText::new(mat_txt).size(11.5).color(if any_zero {
                                        WARN_YELLOW
                                    } else {
                                        TEXT_PRIMARY
                                    }),
                                );
                            });
                            ui.horizontal(|ui| {
                                draw_mini_icon(ui, MiniIconKind::Order, 13.0, TEXT_MUTED);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "实验委托: {}/{}",
                                        view.summary.completed_orders, view.summary.total_orders
                                    ))
                                    .size(11.5),
                                );
                            });
                            ui.horizontal(|ui| {
                                draw_mini_icon(
                                    ui,
                                    MiniIconKind::Alert,
                                    13.0,
                                    if view.summary.blocked_orders > 0 {
                                        DANGER_RED
                                    } else {
                                        TEXT_MUTED
                                    },
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "当前阻塞: {}",
                                        view.summary.blocked_orders
                                    ))
                                    .size(11.5)
                                    .color(
                                        if view.summary.blocked_orders > 0 {
                                            DANGER_RED
                                        } else {
                                            TEXT_PRIMARY
                                        },
                                    ),
                                );
                            });
                            ui.horizontal(|ui| {
                                draw_mini_icon(ui, MiniIconKind::Lock, 13.0, INFO_BLUE);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "活跃预占锁: {}",
                                        view.reservations.len()
                                    ))
                                    .size(11.5),
                                );
                            });
                        });

                    if let Some((msg, is_err, _)) = &self.banner_text {
                        ui.add_space(4.0);
                        rw_chip(
                            ui,
                            msg,
                            if *is_err { DANGER_RED } else { AMBER_BRIGHT },
                            if *is_err {
                                DANGER_RED_BG
                            } else {
                                Color32::from_rgba_unmultiplied(18, 24, 31, 236)
                            },
                            if *is_err { DANGER_RED } else { AMBER },
                        );
                    }
                });
            });

        // 2. Top-Center Colonist Bar + God Mode / Replay banners
        Area::new(Id::new("hud_top_center"))
            .anchor(Align2::CENTER_TOP, egui::vec2(0.0, 6.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.horizontal(|ui| {
                        for w in &view.workers {
                            let is_sel = selected == Some(&SelectedEntity::Worker(w.id.clone()));
                            let off_site = w.attendance.as_deref() == Some("off_site");
                            let (tile_rect, resp) = ui
                                .allocate_exact_size(egui::vec2(74.0, 90.0), egui::Sense::click());
                            ui.painter().rect_filled(
                                tile_rect,
                                1.0,
                                Color32::from_rgba_unmultiplied(20, 26, 33, 226),
                            );
                            ui.painter().rect_stroke(
                                tile_rect,
                                1.0,
                                Stroke::new(
                                    if is_sel { 2.0_f32 } else { 1.0_f32 },
                                    if is_sel { AMBER_BRIGHT } else { SLATE_BORDER },
                                ),
                            );
                            let face_rect = egui::Rect::from_min_size(
                                tile_rect.min + egui::vec2(15.0, 4.0),
                                egui::vec2(44.0, 40.0),
                            );
                            draw_worker_portrait(
                                ui.painter(),
                                face_rect,
                                w.id.as_str(),
                                &w.name_zh,
                                w.active && !off_site,
                                w.is_slacking,
                            );

                            // Carry tiny badges on bottom-left of portrait frame
                            let mut carry_x = face_rect.left() + 2.0;
                            if w.carried_sample.is_some() {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::pos2(carry_x, face_rect.bottom() - 8.0),
                                        egui::vec2(6.0, 6.0),
                                    ),
                                    1.0,
                                    Color32::from_rgb(0xec, 0x48, 0x99),
                                );
                                carry_x += 8.0;
                            }
                            if w.carried_materials.values().sum::<u64>() > 0 {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::pos2(carry_x, face_rect.bottom() - 8.0),
                                        egui::vec2(6.0, 6.0),
                                    ),
                                    1.0,
                                    Color32::from_rgb(0xf5, 0x9e, 0x0b),
                                );
                                carry_x += 8.0;
                            }
                            if w.carried_tool.is_some() {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::pos2(carry_x, face_rect.bottom() - 8.0),
                                        egui::vec2(6.0, 6.0),
                                    ),
                                    1.0,
                                    Color32::from_rgb(0x22, 0xc5, 0x5e),
                                );
                            }

                            let bar_col = if !w.active {
                                DANGER_RED
                            } else if w.is_slacking {
                                WARN_YELLOW
                            } else if off_site {
                                Color32::from_rgb(100, 116, 139)
                            } else if w.step_zh.is_some() {
                                INFO_BLUE
                            } else {
                                OK_GREEN
                            };
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(tile_rect.left() + 4.0, tile_rect.top() + 46.0),
                                    egui::vec2(66.0, 3.0),
                                ),
                                0.0,
                                bar_col,
                            );

                            // Dual rest + joy micro-need bars
                            let name_y = if let Some(n) = &w.needs {
                                let rest_frac = (n.rest as f32 / 1000.0).clamp(0.0, 1.0);
                                let joy_frac = (n.joy as f32 / 1000.0).clamp(0.0, 1.0);
                                let t1 = egui::Rect::from_min_size(
                                    egui::pos2(tile_rect.left() + 4.0, tile_rect.top() + 51.0),
                                    egui::vec2(31.0, 3.0),
                                );
                                let t2 = egui::Rect::from_min_size(
                                    egui::pos2(tile_rect.left() + 39.0, tile_rect.top() + 51.0),
                                    egui::vec2(31.0, 3.0),
                                );
                                ui.painter()
                                    .rect_filled(t1, 0.0, Color32::from_rgb(15, 23, 42));
                                ui.painter()
                                    .rect_filled(t2, 0.0, Color32::from_rgb(15, 23, 42));
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        t1.min,
                                        egui::vec2(31.0 * rest_frac, 3.0),
                                    ),
                                    0.0,
                                    if rest_frac < 0.2 {
                                        DANGER_RED
                                    } else {
                                        INFO_BLUE
                                    },
                                );
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        t2.min,
                                        egui::vec2(31.0 * joy_frac, 3.0),
                                    ),
                                    0.0,
                                    if joy_frac < 0.2 {
                                        WARN_YELLOW
                                    } else {
                                        OK_GREEN
                                    },
                                );
                                63.0
                            } else {
                                59.0
                            };

                            ui.painter().text(
                                egui::pos2(tile_rect.center().x, tile_rect.top() + name_y),
                                Align2::CENTER_CENTER,
                                &w.name_zh,
                                egui::FontId::proportional(11.5),
                                TEXT_PRIMARY,
                            );
                            let step_raw = w.step_zh.as_deref().unwrap_or(if off_site {
                                "休班"
                            } else {
                                "空闲"
                            });
                            let step_short: String = step_raw.chars().take(6).collect();
                            ui.painter().text(
                                egui::pos2(tile_rect.center().x, tile_rect.top() + name_y + 15.0),
                                Align2::CENTER_CENTER,
                                &step_short,
                                egui::FontId::proportional(9.5),
                                TEXT_MUTED,
                            );

                            if resp.double_clicked() {
                                act = HudAction::FocusTile(w.pos);
                                self.inspector_hidden_manual = false;
                            } else if resp.clicked() {
                                act = HudAction::Select(Some(SelectedEntity::Worker(w.id.clone())));
                                self.inspector_hidden_manual = false;
                            }
                        }
                    });

                    if view.god_mode {
                        ui.add_space(4.0);
                        rw_window_frame()
                            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    rw_chip(ui, "开发者模式", WARN_YELLOW, WARN_YELLOW_BG, AMBER);
                                    ui.label("已开启即时扩建、人员增派与故障测试（沙盒演练）");
                                    if ui.button("转为剧本草稿").clicked() {
                                        act = HudAction::ExportGodToWizard;
                                    }
                                    if danger_button(ui, "退出开发者模式").clicked() {
                                        act = HudAction::Command(Command::SetGodMode {
                                            enabled: false,
                                        });
                                    }
                                });
                            });
                    }

                    if replay.active {
                        ui.add_space(4.0);
                        rw_window_frame()
                            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    rw_chip(ui, "策略回放", OK_GREEN, OK_GREEN_BG, OK_GREEN);
                                    ui.label(format!(
                                        "{} · {}/{} · {}",
                                        replay.label,
                                        replay.cursor,
                                        replay.records.len(),
                                        replay.last_action_zh
                                    ));
                                    if seg_button(ui, "停止回放", true).clicked() {
                                        act = HudAction::StopAgentReplay;
                                    }
                                });
                            });
                    }
                });
            });

        // 3. Right-Edge AlertsReadout
        self.draw_alerts_stack(ctx, view, &mut act);

        // 4. Bottom-Right Clock + Speed + PlaySettings
        self.draw_bottom_right_hud(ctx, view, canvas, &mut act);

        // 5. Bottom-Left Inspector + Gizmos (shown cleanly when drawer is closed)
        if !self.inspector_hidden_manual
            && self.active_drawer.is_none()
            && let Some(sel) = selected
        {
            self.draw_inspector_and_gizmos(ctx, view, sel, &mut act);
        }

        // 6. Floating Management Drawer (above bottom 34px tab bar)
        if let Some(drawer) = self.active_drawer {
            self.draw_drawer(ctx, drawer, view, scenario, canvas, snapshots, &mut act);
        }

        // 7. Bottom 34px Main Tab Bar
        self.draw_bottom_tabbar(ctx, view, canvas, &mut act);

        // 8. Esc System Menu
        if self.game_menu_open {
            self.draw_game_menu(ctx, view, current_scenario_id, &mut act);
        }

        act
    }

    fn draw_alerts_stack(&mut self, ctx: &egui::Context, view: &WorldView, act: &mut HudAction) {
        type AlertRow = (
            String,
            Color32,
            Color32,
            Option<SelectedEntity>,
            Option<GridPos>,
        );
        let mut alerts: Vec<AlertRow> = Vec::new();

        for st in &view.stations {
            if st.faulted {
                alerts.push((
                    format!("设备故障: {}", st.name_zh),
                    DANGER_RED,
                    DANGER_RED_BG,
                    Some(SelectedEntity::Station(st.id.clone())),
                    Some(st.entry_pos),
                ));
            }
        }
        let slacking: Vec<_> = view.workers.iter().filter(|w| w.is_slacking).collect();
        if let Some(first) = slacking.first() {
            alerts.push((
                format!("离岗摸鱼 ({}人)", slacking.len()),
                WARN_YELLOW,
                WARN_YELLOW_BG,
                Some(SelectedEntity::Worker(first.id.clone())),
                Some(first.pos),
            ));
        }
        if view.summary.blocked_orders > 0 {
            alerts.push((
                format!("产线阻塞 ({}单)", view.summary.blocked_orders),
                WARN_YELLOW,
                WARN_YELLOW_BG,
                None,
                None,
            ));
        }
        let dirty_cnt = view
            .stations
            .iter()
            .filter(|s| s.cleanliness_kind != "clean")
            .count();
        if dirty_cnt > 0 {
            alerts.push((
                format!("待清洁设备 ({dirty_cnt}台)"),
                INFO_BLUE,
                Color32::from_rgb(20, 38, 52),
                None,
                None,
            ));
        }

        if alerts.is_empty() {
            return;
        }
        Area::new(Id::new("hud_alerts_stack"))
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -150.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    for (txt, fg, bg, sel, pos) in alerts.into_iter().take(6) {
                        let btn = egui::Button::new(egui::RichText::new(txt).size(11.0).color(fg))
                            .min_size(egui::vec2(148.0, 24.0))
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, fg));
                        if ui.add(btn).clicked() {
                            if let Some(p) = pos {
                                *act = HudAction::FocusTile(p);
                            }
                            if let Some(s) = sel {
                                *act = HudAction::Select(Some(s));
                                self.inspector_hidden_manual = false;
                            }
                        }
                    }
                });
            });
    }

    fn draw_bottom_right_hud(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        canvas: &mut LabCanvas,
        act: &mut HudAction,
    ) {
        Area::new(Id::new("hud_bottom_right"))
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -40.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    if self.legend_open {
                        rw_window_frame()
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.set_width(220.0);
                                ui.strong("图例与颜色语义");
                                ui.label("绿点: 空闲就绪 · 蓝点: 运行中");
                                ui.label("橙点: 满槽待取 · 黄点: 待清洁");
                                ui.label("红点: 设备故障 · 蓝线: 预占锁");
                            });
                        ui.add_space(4.0);
                    }

                    rw_window_frame()
                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            ui.set_width(248.0);
                            ui.horizontal(|ui| {
                                let state_lbl = if self.speed_multiplier == 0 {
                                    "已暂停".to_string()
                                } else {
                                    format!("运行 {}×", self.speed_multiplier)
                                };
                                ui.label(egui::RichText::new(state_lbl).size(11.0).color(
                                    if self.speed_multiplier == 0 {
                                        WARN_YELLOW
                                    } else {
                                        OK_GREEN
                                    },
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.strong(format_sim_clock(
                                            view.now_ms.0,
                                            view.calendar.as_ref(),
                                        ));
                                    },
                                );
                            });
                            ui.horizontal(|ui| {
                                let paused = self.speed_multiplier == 0;
                                if seg_button(ui, if paused { "开始" } else { "暂停" }, !paused)
                                    .clicked()
                                {
                                    *act = HudAction::SetSpeed(if paused { 1 } else { 0 });
                                }
                                for sp in [1u8, 3, 10, 30] {
                                    if seg_button(
                                        ui,
                                        &format!("{sp}×"),
                                        self.speed_multiplier == sp,
                                    )
                                    .clicked()
                                    {
                                        *act = HudAction::SetSpeed(sp);
                                    }
                                }
                                if ui.button("单步").clicked() {
                                    *act = HudAction::StepNextEvent;
                                }
                            });
                            ui.horizontal(|ui| {
                                if seg_button(ui, "Alt", canvas.alt_overlay).clicked() {
                                    canvas.alt_overlay = !canvas.alt_overlay;
                                }
                                if seg_button(ui, "洁净", canvas.show_room_stats).clicked() {
                                    canvas.show_room_stats = !canvas.show_room_stats;
                                }
                                if seg_button(ui, "图例", self.legend_open).clicked() {
                                    self.legend_open = !self.legend_open;
                                }
                                if ui.button("＋").clicked() {
                                    canvas.camera.zoom_by(ctx.screen_rect(), 1.2, None);
                                }
                                if ui.button("－").clicked() {
                                    canvas.camera.zoom_by(ctx.screen_rect(), 0.84, None);
                                }
                                if ui.button("居中").clicked() {
                                    *act = HudAction::CenterMap;
                                }
                                if seg_button(ui, "面板", !self.inspector_hidden_manual).clicked()
                                {
                                    self.inspector_hidden_manual = !self.inspector_hidden_manual;
                                }
                            });
                        });
                });
            });
    }

    fn draw_inspector_and_gizmos(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        selected: &SelectedEntity,
        act: &mut HudAction,
    ) {
        Area::new(Id::new("hud_inspector_left"))
            .anchor(Align2::LEFT_BOTTOM, egui::vec2(8.0, -40.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    rw_window_frame().show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.set_min_height(195.0);

                        let title = match selected {
                            SelectedEntity::Station(id) => view
                                .stations
                                .iter()
                                .find(|s| &s.id == id)
                                .map(|s| s.name_zh.clone())
                                .unwrap_or_else(|| "设备".to_string()),
                            SelectedEntity::Worker(id) => view
                                .workers
                                .iter()
                                .find(|w| &w.id == id)
                                .map(|w| w.name_zh.clone())
                                .unwrap_or_else(|| "研究员".to_string()),
                            SelectedEntity::Order(id) => view
                                .orders
                                .iter()
                                .find(|o| &o.id == id)
                                .map(|o| o.order_code.clone())
                                .unwrap_or_else(|| "委托".to_string()),
                            SelectedEntity::Sample(id) => format!("样品 {id}"),
                            SelectedEntity::Tool(id) => view
                                .tools
                                .iter()
                                .find(|t| &t.id == id)
                                .map(|t| t.name_zh.clone())
                                .unwrap_or_else(|| "清洁工具".to_string()),
                        };
                        rw_titlebar(ui, &title, None);

                        egui::Frame::none()
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (tb, lbl) in [
                                        (InspectorTab::Overview, "概览"),
                                        (InspectorTab::Needs, "需求与环境"),
                                        (InspectorTab::Reservations, "预占与等待"),
                                        (InspectorTab::Metrics, "统计分项"),
                                    ] {
                                        if seg_button(ui, lbl, self.inspector_tab == tb).clicked() {
                                            self.inspector_tab = tb;
                                        }
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("×").clicked() {
                                                *act = HudAction::Select(None);
                                            }
                                        },
                                    );
                                });
                                ui.separator();
                                self.draw_inspector_body(ui, view, selected, act);
                            });
                    });

                    // Square Gizmos
                    ui.vertical(|ui| {
                        self.draw_gizmos_for_selection(ui, view, selected, act);
                    });
                });
            });
    }

    fn draw_inspector_body(
        &self,
        ui: &mut egui::Ui,
        view: &WorldView,
        selected: &SelectedEntity,
        act: &mut HudAction,
    ) {
        match selected {
            SelectedEntity::Station(sid) => {
                let Some(st) = view.stations.iter().find(|s| &s.id == sid) else {
                    ui.label("设备不存在");
                    return;
                };
                let room = st
                    .room_id
                    .as_ref()
                    .and_then(|rid| view.map.rooms.iter().find(|r| &r.room_id == rid));
                match self.inspector_tab {
                    InspectorTab::Overview => {
                        ui.label(format!(
                            "状态: {} · {}",
                            st.availability_zh, st.cleanliness_zh
                        ));
                        ui.label(format!(
                            "所在房间: {} (工效 ×{:.2})",
                            room.map(|r| r.name_zh.as_str()).unwrap_or("走廊/开放区"),
                            (st.work_speed_permille as f32) / 1000.0
                        ));
                        ui.label(format!("槽位: {}", st.slot_zh));
                        ui.label(format!(
                            "占用主体: {}",
                            format_assignment_label_zh(st.reserved_by.as_deref())
                        ));
                        if let (Some(rem), Some(tot)) =
                            (st.operation_remaining_ms, st.operation_total_ms)
                        {
                            ui.label(format!(
                                "工序剩余: {} / {}",
                                format_duration_human_zh(rem),
                                format_duration_human_zh(tot)
                            ));
                        }
                        if st.faulted {
                            ui.label(
                                egui::RichText::new(format!(
                                    "故障停机: {}",
                                    st.fault_reason_zh.as_deref().unwrap_or("故障")
                                ))
                                .color(DANGER_RED),
                            );
                        }
                    }
                    InspectorTab::Needs => {
                        if let Some(r) = room {
                            ui.label(format!("房间: {}", r.name_zh));
                            ui.label(format!(
                                "洁净评分: {} · 面积 {} 格",
                                r.cleanliness_score.unwrap_or(0),
                                r.tile_count.unwrap_or(0)
                            ));
                            ui.label(format!(
                                "工效倍率: {:.2}×",
                                (st.work_speed_permille as f32) / 1000.0
                            ));
                        } else {
                            ui.label("设备当前未位于气密围合房间内。");
                        }
                    }
                    InspectorTab::Reservations => {
                        let rel: Vec<_> = view
                            .reservations
                            .iter()
                            .filter(|r| r.target_id == st.id.as_str())
                            .collect();
                        ui.label(format!("活跃预占锁: {} 条", rel.len()));
                        for r in rel.into_iter().take(4) {
                            ui.label(format!("• {} ({}份)", r.owner_id, r.qty));
                        }
                    }
                    InspectorTab::Metrics => {
                        ui.label(format!(
                            "人工工作: {} · 无人自转: {}",
                            format_duration_human_zh(st.metrics.manual_work_ms),
                            format_duration_human_zh(st.metrics.auto_run_ms)
                        ));
                        ui.label(format!(
                            "满槽阻塞: {} · 清洁耗时: {}",
                            format_duration_human_zh(st.metrics.output_blocked_ms),
                            format_duration_human_zh(st.metrics.cleaning_ms)
                        ));
                        ui.label(format!(
                            "故障停机: {}",
                            format_duration_human_zh(st.metrics.faulted_ms)
                        ));
                    }
                }
            }
            SelectedEntity::Worker(wid) => {
                let Some(w) = view.workers.iter().find(|x| &x.id == wid) else {
                    ui.label("研究员不存在");
                    return;
                };
                match self.inspector_tab {
                    InspectorTab::Overview => {
                        ui.label(format!(
                            "班次: {} · {}",
                            w.shift_label_zh.as_deref().unwrap_or("常规班"),
                            if w.is_slacking {
                                "休息中"
                            } else if !w.active {
                                "停领新任务"
                            } else {
                                "正常在岗"
                            }
                        ));
                        ui.label(format!(
                            "当前动作: {}",
                            w.step_zh.as_deref().unwrap_or("待命")
                        ));
                        ui.label(format!(
                            "携带样品: {}",
                            w.carried_sample
                                .as_ref()
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| "无".to_string())
                        ));
                        if view.pending_job_interruptions.contains_key(&w.id) {
                            let message = if w.carried_tool.is_some() {
                                "已请求中断；先完成清洁并归还工具。"
                            } else if w.carried_sample.is_some() {
                                "已请求中断；先送达样品并完成当前上机操作。"
                            } else {
                                "已请求中断；当前不可中断的操作完成后切换。"
                            };
                            ui.colored_label(WARN_YELLOW, message);
                        } else if w.assignment_id.is_some() {
                            ui.colored_label(TEXT_MUTED, "正在完成当前任务。");
                        } else if let Some(trace) = view.worker_decisions.get(&w.id) {
                            if let Some(option) = &trace.selected {
                                ui.label(format!("下一步：{}", decision_label(option)));
                            }
                            for check in trace
                                .checks
                                .iter()
                                .filter(|check| check.priority > 0 && !check.produced_job)
                                .take(3)
                            {
                                let explanation = match check.giver {
                                    JobGiverKind::Attendance => {
                                        "暂时无法打卡或离园，请检查设施与路线。"
                                    }
                                    JobGiverKind::Bladder => {
                                        "暂时无法如厕，请检查卫生间名额与路线。"
                                    }
                                    JobGiverKind::Food => "暂时无法用餐，请检查餐厅名额与路线。",
                                    JobGiverKind::Rest => "暂时无法休息，请检查休息区名额与路线。",
                                    JobGiverKind::Recreation => "暂时没有可用的休闲地点。",
                                    JobGiverKind::Work => {
                                        let mode = view
                                            .worker_work_modes
                                            .get(&w.id)
                                            .copied()
                                            .unwrap_or(view.work_selection_mode);
                                        if mode == WorkSelectionMode::Managed
                                            && !view.work_queues.contains_key(&w.id)
                                        {
                                            "等待安排工作，可从“任务”加入待办。"
                                        } else {
                                            "暂无可接手的工作，可在“任务”查看设备、物料与人员条件。"
                                        }
                                    }
                                    JobGiverKind::Idle => "暂时没有可达的巡视地点。",
                                };
                                ui.colored_label(TEXT_MUTED, explanation);
                            }
                        }
                        ui.separator();
                        let queue = view
                            .work_queues
                            .get(&w.id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        ui.horizontal(|ui| {
                            ui.strong(format!("待办 {} 项", queue.len()));
                            if !queue.is_empty() && ui.button("清空待办").clicked() {
                                *act = HudAction::Command(Command::ClearWorkerDirective {
                                    worker_id: w.id.clone(),
                                });
                            }
                        });
                        if queue.is_empty() {
                            ui.colored_label(TEXT_MUTED, "在“任务”中可连续安排多项工作。");
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt(("worker_pending_queue", w.id.as_str()))
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    for (index, directive) in queue.iter().enumerate() {
                                        ui.label(format!(
                                            "{}. {}",
                                            index + 1,
                                            task_label(view, &directive.task_id)
                                        ));
                                        if let Some(task) = view
                                            .tasks
                                            .iter()
                                            .find(|task| task.id == directive.task_id)
                                            && !task.blocking_reasons.is_empty()
                                        {
                                            ui.colored_label(
                                                WARN_YELLOW,
                                                task.blocking_reasons
                                                    .iter()
                                                    .map(|reason| reason.label_zh())
                                                    .collect::<Vec<_>>()
                                                    .join(" · "),
                                            );
                                        }
                                    }
                                });
                            ui.colored_label(TEXT_MUTED, "按顺序接手；清空待办不停止当前任务。");
                        }
                    }
                    InspectorTab::Needs => {
                        if let Some(n) = &w.needs {
                            for (lbl, val) in [
                                ("饱腹", n.food),
                                ("精力", n.rest),
                                ("心情", n.joy),
                                ("如厕", n.bladder),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{lbl}: {:>3}%", val / 10));
                                    ui.add(
                                        egui::ProgressBar::new((val as f32) / 1000.0)
                                            .desired_width(170.0),
                                    );
                                });
                            }
                        } else {
                            ui.label("当前处于连续稳态模式（不启用生理需求）。");
                        }
                    }
                    InspectorTab::Reservations => {
                        let rel: Vec<_> = view
                            .reservations
                            .iter()
                            .filter(|r| r.worker_id.as_ref() == Some(&w.id))
                            .collect();
                        ui.label(format!("当前持有预占令牌: {} 条", rel.len()));
                        for r in rel.into_iter().take(4) {
                            ui.label(format!("• {} -> {}", r.target_id, r.qty));
                        }
                    }
                    InspectorTab::Metrics => {
                        ui.label(format!(
                            "步行: {} · 人工: {}",
                            format_duration_human_zh(w.metrics.walking_ms),
                            format_duration_human_zh(w.metrics.manual_work_ms)
                        ));
                        ui.label(format!(
                            "清洁: {} · 待机: {}",
                            format_duration_human_zh(w.metrics.cleaning_ms),
                            format_duration_human_zh(w.metrics.idle_ms)
                        ));
                    }
                }
            }
            SelectedEntity::Order(oid) => {
                if let Some(o) = view.orders.iter().find(|x| &x.id == oid) {
                    ui.label(format!("配方: {}", o.recipe_name_zh));
                    ui.label(format!(
                        "进度: {}/{} · {}",
                        o.current_stage_index + 1,
                        o.total_stages,
                        o.current_stage_zh
                    ));
                    if let Some(smp) = view.samples.iter().find(|s| s.id == o.sample_id) {
                        ui.label(format!("样品位置: {}", smp.location_zh));
                    }
                }
            }
            SelectedEntity::Sample(sid) => {
                if let Some(s) = view.samples.iter().find(|x| &x.id == sid) {
                    ui.label(format!("所属委托: {}", s.order_code));
                    ui.label(format!("位置: {}", s.location_zh));
                    ui.label(format!("当前工序: {}", s.current_stage_zh));
                    if ui.button("定位至所属委托").clicked() {
                        *act = HudAction::Select(Some(SelectedEntity::Order(s.order_id)));
                    }
                }
            }
            SelectedEntity::Tool(tid) => {
                if let Some(t) = view.tools.iter().find(|x| &x.id == tid) {
                    ui.label(format!("状态: {}", t.state_zh));
                    ui.label(format!("归属洗消站: {}", t.dock_station_id));
                }
            }
        }
    }

    fn draw_gizmos_for_selection(
        &self,
        ui: &mut egui::Ui,
        view: &WorldView,
        selected: &SelectedEntity,
        act: &mut HudAction,
    ) {
        match selected {
            SelectedEntity::Station(sid) => {
                let Some(st) = view.stations.iter().find(|s| &s.id == sid) else {
                    return;
                };
                if st.kind.is_processing() {
                    if st.availability == StationAvailability::Standby {
                        if primary_button(ui, "启用备用\n设备").clicked() {
                            *act = HudAction::Command(Command::EnableStandbyStation {
                                station_id: st.id.clone(),
                            });
                        }
                    } else if st.availability == StationAvailability::Active {
                        if ui.button("停接新单\n排空").clicked() {
                            *act = HudAction::Command(Command::SetStationActive {
                                station_id: st.id.clone(),
                                active: false,
                            });
                        }
                    } else if ui.button("恢复运行\n接单").clicked() {
                        *act = HudAction::Command(Command::SetStationActive {
                            station_id: st.id.clone(),
                            active: true,
                        });
                    }

                    if view.god_mode {
                        if st.faulted {
                            if primary_button(ui, "手动修复").clicked() {
                                *act = HudAction::Command(Command::RepairStation {
                                    station_id: st.id.clone(),
                                });
                            }
                        } else {
                            if danger_button(ui, "触发故障").clicked() {
                                *act = HudAction::Command(Command::InjectFault {
                                    station_id: st.id.clone(),
                                    auto_repair_after_ms: None,
                                    reason: Some("开发者测试故障（待手动维修）".to_string()),
                                });
                            }
                            if danger_button(ui, "30s故障").clicked() {
                                *act = HudAction::Command(Command::InjectFault {
                                    station_id: st.id.clone(),
                                    auto_repair_after_ms: Some(30_000),
                                    reason: Some("开发者测试故障（30秒自修）".to_string()),
                                });
                            }
                        }
                    }
                } else if st.kind == StationKind::Storage
                    && let Some(mat) = view.materials.first()
                    && primary_button(ui, "请购补料\n+2").clicked()
                {
                    *act = HudAction::Command(Command::RestockMaterial {
                        material_id: mat.material_id.clone(),
                        quantity: 2,
                    });
                }

                if view.god_mode
                    && !matches!(
                        st.kind,
                        StationKind::Storage
                            | StationKind::Archive
                            | StationKind::ToolDock
                            | StationKind::CampusGate
                            | StationKind::Timeclock
                    )
                    && danger_button(ui, "拆除设备").clicked()
                {
                    *act = HudAction::Command(Command::DemolishStation {
                        station_id: st.id.clone(),
                    });
                }
            }
            SelectedEntity::Worker(wid) => {
                let Some(w) = view.workers.iter().find(|x| &x.id == wid) else {
                    return;
                };
                if ui
                    .button(if w.active {
                        "停领新单"
                    } else {
                        "恢复接单"
                    })
                    .clicked()
                {
                    *act = HudAction::Command(Command::SetWorkerActive {
                        worker_id: w.id.clone(),
                        active: !w.active,
                    });
                }
                if w.is_slacking && primary_button(ui, "请求返岗").clicked() {
                    *act = HudAction::Command(Command::RequestWorkerReturn {
                        worker_id: w.id.clone(),
                    });
                }
                if w.assignment_id.is_some() {
                    let pending = view.pending_job_interruptions.contains_key(&w.id);
                    if ui.add_enabled(!pending, egui::Button::new(if pending {
                        "等待当前\n操作结束"
                    } else {
                        "中断当前\n任务"
                    }))
                        .on_hover_text("正在搬运样品、上机或使用工具时，会先完成必要操作再切换。待办队列继续保留。自动选工仍会继续；要等待安排可先选择“等待指派”。")
                        .clicked()
                    {
                        *act = HudAction::Command(Command::InterruptWorkerJob {
                            worker_id: w.id.clone(),
                        });
                    }
                }
                if view.god_mode
                    && view.workers.len() > 1
                    && danger_button(ui, "调离人员").clicked()
                {
                    *act = HudAction::Command(Command::RemoveWorker {
                        worker_id: w.id.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    fn draw_bottom_tabbar(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        canvas: &mut LabCanvas,
        _act: &mut HudAction,
    ) {
        let screen = ctx.screen_rect();
        Area::new(Id::new("hud_bottom_tabbar"))
            .anchor(Align2::LEFT_BOTTOM, egui::vec2(0.0, 0.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(17, 22, 28))
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                    .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_width(screen.width());
                        ui.set_height(26.0);
                        ui.horizontal(|ui| {
                            let mut tabs: Vec<(DrawerKind, &str)> =
                                vec![(DrawerKind::Policies, "策略 Policies")];
                            if view.god_mode {
                                tabs.push((DrawerKind::Architect, "建造 Architect"));
                            }
                            tabs.extend([
                                (DrawerKind::Workers, "工作 Work"),
                                (DrawerKind::Tasks, "任务 Tasks"),
                                (DrawerKind::Schedule, "日程 Schedule"),
                                (DrawerKind::Orders, "委托 Bills"),
                                (DrawerKind::Flow, "流向 Flow"),
                                (DrawerKind::Ops, "存档 Saves"),
                                (DrawerKind::Log, "日志 Log"),
                            ]);
                            for (kind, label) in tabs {
                                let active = self.active_drawer == Some(kind);
                                if seg_button(ui, label, active).clicked() {
                                    self.active_drawer = if active { None } else { Some(kind) };
                                    if self.active_drawer != Some(DrawerKind::Architect) {
                                        canvas.active_tool = None;
                                    }
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if seg_button(ui, "菜单 Menu", self.game_menu_open).clicked()
                                    {
                                        self.game_menu_open = !self.game_menu_open;
                                    }
                                    ui.label(
                                        egui::RichText::new(
                                            "Space 暂停 · 1/2/3/4 调速 · [ / ] 切人 · H 居中 · Esc 菜单",
                                        )
                                        .size(10.5)
                                        .color(TEXT_MUTED),
                                    );
                                },
                            );
                        });
                    });
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_drawer(
        &mut self,
        ctx: &egui::Context,
        drawer: DrawerKind,
        view: &WorldView,
        scenario: &Scenario,
        canvas: &mut LabCanvas,
        snapshots: &[SavedSnapshotEntry],
        act: &mut HudAction,
    ) {
        let screen = ctx.screen_rect();
        let w = (screen.width() - 24.0).clamp(640.0, 960.0);
        let h = 330.0;

        Area::new(Id::new("hud_drawer_panel"))
            .anchor(Align2::LEFT_BOTTOM, egui::vec2(8.0, -40.0))
            .order(Order::Middle)
            .show(ctx, |ui| {
                rw_window_frame().show(ui, |ui| {
                    ui.set_min_size(egui::vec2(w, h));
                    ui.set_max_size(egui::vec2(w, h));
                    let title = match drawer {
                        DrawerKind::Policies => "实验室常驻运营条例 (Policies)",
                        DrawerKind::Architect => {
                            "开发者造物与扩建台 (Architect · 右键取消 · R 旋转)"
                        }
                        DrawerKind::Workers => "工作方式、团队分工与耗材库存 (Work)",
                        DrawerKind::Tasks => "任务清单、阻塞原因与人员指派 (Tasks)",
                        DrawerKind::Schedule => "24小时跨天排班与考勤日程 (Schedule)",
                        DrawerKind::Orders => "实验委托列表 (Bills) 与等待条件",
                        DrawerKind::Flow => "产线流向、洁净倍率与背压透视 (Flow)",
                        DrawerKind::Ops => "世界快照、文件导入导出与双分支推演 (Saves)",
                        DrawerKind::Log => "离散事件与操作审计记录 (Log)",
                    };
                    rw_titlebar(ui, title, None);

                    egui::Frame::none()
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("drawer_body_scroll", drawer as u8))
                                .max_height(h - 46.0)
                                .show(ui, |ui| match drawer {
                                    DrawerKind::Policies => {
                                        self.draw_policies_drawer(ui, view, act)
                                    }
                                    DrawerKind::Architect => {
                                        self.draw_architect_drawer(ui, view, canvas, act)
                                    }
                                    DrawerKind::Workers => self.draw_workers_drawer(ui, view, act),
                                    DrawerKind::Tasks => self.draw_tasks_drawer(ui, view, act),
                                    DrawerKind::Schedule => {
                                        self.draw_schedule_drawer(ui, view, act)
                                    }
                                    DrawerKind::Orders => {
                                        self.draw_orders_drawer(ui, view, scenario, act)
                                    }
                                    DrawerKind::Flow => self.draw_flow_drawer(ui, view, act),
                                    DrawerKind::Ops => self.draw_ops_drawer(ui, snapshots, act),
                                    DrawerKind::Log => self.draw_log_drawer(ui, view),
                                });
                        });
                });
            });
    }

    fn draw_policies_drawer(&mut self, ui: &mut egui::Ui, view: &WorldView, act: &mut HudAction) {
        let draft = self.policy_draft.get_or_insert_with(|| {
            let mut base = view.standing_policies.clone();
            for m in &view.materials {
                if !base
                    .auto_restock
                    .iter()
                    .any(|r| r.material_id == m.material_id)
                {
                    base.auto_restock.push(AutoRestockRule {
                        material_id: m.material_id.clone(),
                        enabled: false,
                        trigger_at_or_below: 2,
                        order_qty: 4,
                        lead_time_ms: 0,
                        max_pending: 2,
                    });
                }
            }
            let mut counts: std::collections::BTreeMap<StationKind, usize> =
                std::collections::BTreeMap::new();
            for s in &view.stations {
                if s.kind.is_processing() {
                    *counts.entry(s.kind).or_insert(0) += 1;
                }
            }
            for (k, c) in counts {
                if (c >= 2
                    || view
                        .stations
                        .iter()
                        .any(|s| s.kind == k && s.availability == StationAvailability::Standby))
                    && !base.backlog_standby.iter().any(|r| r.station_kind == k)
                {
                    base.backlog_standby.push(BacklogStandbyRule {
                        station_kind: k,
                        enabled: false,
                        activate_at_backlog: 2,
                        drain_at_or_below: 0,
                    });
                }
            }
            if base.dirty_cleaning_boost.trigger_dirty_count == 0 {
                base.dirty_cleaning_boost.trigger_dirty_count = 2;
            }
            base
        });

        let sc = &view.scorecard;
        let pending_total: u8 = view.pending_deliveries.values().copied().sum();

        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.strong("运营绩效总览");
                ui.horizontal(|ui| {
                    if sc.god_mode_tainted {
                        rw_chip(ui, "开发者沙盒演练", WARN_YELLOW, WARN_YELLOW_BG, AMBER);
                    } else {
                        rw_chip(ui, "标准受控运行", OK_GREEN, OK_GREEN_BG, OK_GREEN);
                    }
                    ui.label(format!("在途请购单: {pending_total}"));
                });
                ui.label(format!(
                    "委托完成: {}/{} (阻塞 {})",
                    sc.completed_orders, sc.total_orders, sc.blocked_orders
                ));
                ui.label(format!(
                    "平均交付: {}",
                    sc.mean_completed_cycle_ms
                        .map(format_duration_human_zh)
                        .unwrap_or_else(|| "-".to_string())
                ));
                ui.label(format!(
                    "离岗摸鱼: {} 次 · 待洁台数: {} 台",
                    sc.total_worker_slack_count, sc.pending_dirty_stations
                ));
                ui.add_space(6.0);
                if primary_button(ui, "一键启用全自动防断料与扩能条例").clicked() {
                    for r in &mut draft.auto_restock {
                        r.enabled = true;
                        r.trigger_at_or_below = r.trigger_at_or_below.max(2);
                        r.order_qty = r.order_qty.max(4);
                    }
                    for r in &mut draft.backlog_standby {
                        r.enabled = true;
                        r.activate_at_backlog = 1;
                        r.drain_at_or_below = 0;
                    }
                    draft.dirty_cleaning_boost = DirtyCleaningBoostRule {
                        enabled: true,
                        trigger_dirty_count: 1,
                    };
                    *act = HudAction::Command(Command::SetStandingPolicies {
                        policies: draft.clone(),
                    });
                }
            });

            cols[1].group(|ui| {
                ui.strong("自动采购与扩能条例");
                for r in &mut draft.auto_restock {
                    let name = view
                        .materials
                        .iter()
                        .find(|m| m.material_id == r.material_id)
                        .map(|m| m.name_zh.as_str())
                        .unwrap_or(r.material_id.as_str());
                    ui.horizontal(|ui| {
                        ui.label(name);
                        if seg_button(ui, if r.enabled { "启用" } else { "停用" }, r.enabled)
                            .clicked()
                        {
                            r.enabled = !r.enabled;
                        }
                        ui.label("<=");
                        let mut trig = r.trigger_at_or_below as i32;
                        if ui
                            .add(egui::DragValue::new(&mut trig).range(0..=50))
                            .changed()
                        {
                            r.trigger_at_or_below = trig.max(0) as u64;
                        }
                        ui.label("+");
                        let mut qty = r.order_qty as i32;
                        if ui
                            .add(egui::DragValue::new(&mut qty).range(1..=50))
                            .changed()
                        {
                            r.order_qty = qty.max(1) as u64;
                        }
                    });
                }
                for r in &mut draft.backlog_standby {
                    ui.horizontal(|ui| {
                        ui.label(r.station_kind.label_zh());
                        if seg_button(ui, if r.enabled { "启用" } else { "停用" }, r.enabled)
                            .clicked()
                        {
                            r.enabled = !r.enabled;
                        }
                        ui.label("积压>=");
                        let mut act_v = r.activate_at_backlog as i32;
                        if ui
                            .add(egui::DragValue::new(&mut act_v).range(1..=20))
                            .changed()
                        {
                            r.activate_at_backlog = act_v.max(1) as u16;
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("脏台积压清洁优先:");
                    let en = draft.dirty_cleaning_boost.enabled;
                    if seg_button(ui, if en { "启用" } else { "停用" }, en).clicked() {
                        draft.dirty_cleaning_boost.enabled = !en;
                    }
                    if primary_button(ui, "保存并生效条例").clicked() {
                        *act = HudAction::Command(Command::SetStandingPolicies {
                            policies: draft.clone(),
                        });
                    }
                });
            });
        });
    }

    fn draw_architect_drawer(
        &mut self,
        ui: &mut egui::Ui,
        view: &WorldView,
        canvas: &mut LabCanvas,
        act: &mut HudAction,
    ) {
        ui.horizontal(|ui| {
            rw_chip(ui, "开发者造物台", WARN_YELLOW, WARN_YELLOW_BG, AMBER);
            ui.label(orientation_label_zh(canvas.orientation));
            if ui.button("旋转方向 (R)").clicked() {
                *act = HudAction::RotateArchitect;
            }
            ui.label("房间名:");
            ui.add(egui::TextEdit::singleline(&mut self.room_label_input).desired_width(130.0));
            if canvas.active_tool.is_some() && ui.button("取消当前蓝图").clicked() {
                *act = HudAction::PickArchitectTool(None);
            }
        });
        ui.separator();

        let tools = [
            BlueprintTool::Tile(TileKind::Floor, "铺洁净地板"),
            BlueprintTool::Tile(TileKind::Wall, "砌洁净隔墙"),
            BlueprintTool::Tile(TileKind::Door, "装自动门"),
            BlueprintTool::Tile(TileKind::Outdoor, "拆回室外空地"),
            BlueprintTool::Demolish,
            BlueprintTool::Station(StationKind::BufferPrep, "配液安全柜"),
            BlueprintTool::Station(StationKind::Prep, "样品制备台"),
            BlueprintTool::Station(StationKind::Centrifuge, "高速离心机"),
            BlueprintTool::Station(StationKind::Chromatography, "层析系统"),
            BlueprintTool::Station(StationKind::Tff, "超滤系统"),
            BlueprintTool::Station(StationKind::Analytics, "UPLC 分析仪"),
            BlueprintTool::Station(StationKind::Cafeteria, "员工餐厅"),
            BlueprintTool::Station(StationKind::Lounge, "咖啡休息角"),
            BlueprintTool::Station(StationKind::Restroom, "独立卫生间"),
        ];
        ui.horizontal_wrapped(|ui| {
            for t in tools {
                if seg_button(ui, t.label(), canvas.active_tool == Some(t)).clicked() {
                    let next = if canvas.active_tool == Some(t) {
                        None
                    } else {
                        Some(t)
                    };
                    *act = HudAction::PickArchitectTool(next);
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if danger_button(ui, "现场增派研究员").clicked() {
                let sc_dummy = Scenario {
                    schema_version: String::new(),
                    scenario_id: view.scenario_id.clone(),
                    name_zh: view.scenario_name_zh.clone(),
                    description_zh: String::new(),
                    map: view.map.clone(),
                    stations: Vec::new(),
                    materials: Vec::new(),
                    tools: Vec::new(),
                    workers: Vec::new(),
                    recipes: Vec::new(),
                    initial_orders: Vec::new(),
                    day_cycle: None,
                    procurement_lead_time_ms: None,
                    standing_policies: StandingPolicySet::default(),
                    scheduled_incidents: Vec::new(),
                    work_selection_mode: view.work_selection_mode,
                    worker_work_modes: Default::default(),
                    needs_tuning: Default::default(),
                    activity_tuning: Default::default(),
                    decision_tuning: Default::default(),
                    room_tuning: Default::default(),
                };
                let gate_pos = view
                    .stations
                    .iter()
                    .find(|s| s.kind == StationKind::CampusGate)
                    .or_else(|| {
                        view.stations
                            .iter()
                            .find(|s| s.kind == StationKind::Storage)
                    })
                    .map(|s| s.entry_pos)
                    .unwrap_or_else(|| GridPos::new(2, 2));
                let mut nw = create_random_worker(&sc_dummy, view.workers.len() + 20);
                nw.id =
                    WorkerId::new(format!("w-god-{}", view.workers.len() + 1)).expect("valid id");
                nw.start_pos = gate_pos;
                nw.shift_label_zh = Some("增援班".to_string());
                *act = HudAction::Command(Command::SpawnWorker { worker: nw });
            }
            for m in &view.materials {
                if ui.button(format!("空投 {} +5", m.name_zh)).clicked() {
                    *act = HudAction::Command(Command::DirectorGrantMaterial {
                        material_id: m.material_id.clone(),
                        quantity: 5,
                    });
                }
            }
        });
    }

    fn draw_workers_drawer(&self, ui: &mut egui::Ui, view: &WorldView, act: &mut HudAction) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("默认工作方式");
            for mode in [
                WorkSelectionMode::Autonomous,
                WorkSelectionMode::Greedy,
                WorkSelectionMode::Managed,
            ] {
                if seg_button(
                    ui,
                    work_selection_label_zh(mode),
                    view.work_selection_mode == mode,
                )
                .clicked()
                {
                    *act = HudAction::Command(Command::SetWorkSelectionMode { mode });
                }
            }
        });
        ui.label(match view.work_selection_mode {
            WorkSelectionMode::Autonomous => {
                "研究员按个人分工与路程选择下一项工作；需求与排班决定何时接活。"
            }
            WorkSelectionMode::Greedy => {
                "调度器在可用人员与任务之间匹配，优先考虑分工、紧急度与路程。"
            }
            WorkSelectionMode::Managed => {
                "研究员自行处理生活需求，实验与清洁工作由你在“任务”中指派。"
            }
        });
        ui.colored_label(
            TEXT_MUTED,
            "方式调整对下一项工作生效，已接手的搬运和操作继续完成。",
        );
        ui.separator();
        ui.strong("团队分工优先级 (左键 1→2→3→4→停用 · 右键反向)");
        egui::Grid::new("work_matrix_grid")
            .striped(true)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("研究员");
                ui.label("接单");
                ui.label("选工方式");
                ui.label("待办");
                for &(_, lbl) in ALL_WORK_CATS {
                    ui.label(lbl);
                }
                ui.end_row();

                for w in &view.workers {
                    if ui.link(&w.name_zh).clicked() {
                        *act = HudAction::Select(Some(SelectedEntity::Worker(w.id.clone())));
                    }
                    if seg_button(ui, if w.active { "接单" } else { "停领" }, w.active).clicked()
                    {
                        *act = HudAction::Command(Command::SetWorkerActive {
                            worker_id: w.id.clone(),
                            active: !w.active,
                        });
                    }
                    let current_mode = view.worker_work_modes.get(&w.id).copied();
                    let mut selected_mode = current_mode;
                    egui::ComboBox::from_id_salt(("worker_work_mode", w.id.as_str()))
                        .width(100.0)
                        .selected_text(
                            current_mode
                                .map(work_selection_label_zh)
                                .unwrap_or("跟随默认"),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected_mode, None, "跟随默认");
                            for mode in [
                                WorkSelectionMode::Autonomous,
                                WorkSelectionMode::Greedy,
                                WorkSelectionMode::Managed,
                            ] {
                                ui.selectable_value(
                                    &mut selected_mode,
                                    Some(mode),
                                    work_selection_label_zh(mode),
                                );
                            }
                        });
                    if selected_mode != current_mode {
                        *act = HudAction::Command(Command::SetWorkerWorkMode {
                            worker_id: w.id.clone(),
                            mode: selected_mode,
                        });
                    }
                    let queued = view.work_queues.get(&w.id).map_or(0, Vec::len);
                    if ui.link(format!("{queued} 项")).clicked() {
                        *act = HudAction::Select(Some(SelectedEntity::Worker(w.id.clone())));
                    }
                    for &(cat, _) in ALL_WORK_CATS {
                        let cur = w.preferences.get(&cat).copied().unwrap_or(0);
                        let txt = if cur == 0 {
                            "-".to_string()
                        } else {
                            cur.to_string()
                        };
                        let resp = ui.button(&txt);
                        let ctrl_secondary = cfg!(target_os = "macos")
                            && resp.clicked()
                            && ui.input(|i| i.modifiers.ctrl);
                        if resp.secondary_clicked() || ctrl_secondary {
                            let next = if cur == 0 { 4 } else { cur.saturating_sub(1) };
                            *act = HudAction::Command(Command::SetWorkerPreference {
                                worker_id: w.id.clone(),
                                category: cat,
                                rank: next,
                            });
                        } else if resp.clicked() {
                            let next = if cur == 0 {
                                1
                            } else if cur >= 4 {
                                0
                            } else {
                                cur + 1
                            };
                            *act = HudAction::Command(Command::SetWorkerPreference {
                                worker_id: w.id.clone(),
                                category: cat,
                                rank: next,
                            });
                        }
                    }
                    ui.end_row();
                }
            });
        for (worker_id, until_ms) in &view.return_to_work_until {
            if let Some(worker) = view.workers.iter().find(|worker| &worker.id == worker_id) {
                ui.colored_label(
                    INFO_BLUE,
                    format!(
                        "{}：已请求返岗，{}内优先工作；紧急需求与下班仍会生效。",
                        worker.name_zh,
                        format_duration_human_zh(until_ms.0.saturating_sub(view.now_ms.0)),
                    ),
                );
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for m in &view.materials {
                ui.label(format!(
                    "{}: 可用 {}/{} {}",
                    m.name_zh, m.shelf_reservable, m.shelf_available_total, m.unit_zh
                ));
                if ui.button("+2").clicked() {
                    *act = HudAction::Command(Command::RestockMaterial {
                        material_id: m.material_id.clone(),
                        quantity: 2,
                    });
                }
            }
            for t in &view.tools {
                if ui.link(format!("{}({})", t.name_zh, t.state_zh)).clicked() {
                    *act = HudAction::Select(Some(SelectedEntity::Tool(t.id.clone())));
                }
            }
        });
    }

    fn draw_tasks_drawer(&self, ui: &mut egui::Ui, view: &WorldView, act: &mut HudAction) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("当前工作 {} 项", view.tasks.len()));
            ui.label(format!(
                "默认：{}",
                work_selection_label_zh(view.work_selection_mode)
            ));
            ui.label("缺料、设备占用或人员忙碌时，指派会保留到条件满足。");
        });
        ui.colored_label(
            TEXT_MUTED,
            "任务加入人员待办末尾，按顺序接手；点击人员可查看队列、清空待办或中断当前任务。",
        );
        if view.tasks.is_empty() {
            ui.label("当前没有实验或清洁任务，可在“委托”中新建实验。");
        }
        for task in &view.tasks {
            ui.push_id(("task_card", &task.id), |ui| {
                rw_card_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&task.label_zh);
                        let (status, color) = match task.status {
                            TaskStatus::Available => ("可接手", OK_GREEN),
                            TaskStatus::Blocked => ("等待条件", WARN_YELLOW),
                            TaskStatus::Claimed => ("已接手", INFO_BLUE),
                            TaskStatus::Running => ("执行中", INFO_BLUE),
                        };
                        ui.colored_label(color, status);
                        if let Some(priority) = task.priority {
                            ui.label(priority_label_zh(priority));
                        }
                        if let Some(worker) = task
                            .claimed_by
                            .as_ref()
                            .and_then(|id| view.workers.iter().find(|w| &w.id == id))
                            && ui.link(&worker.name_zh).clicked()
                        {
                            *act =
                                HudAction::Select(Some(SelectedEntity::Worker(worker.id.clone())));
                        }
                        if let Some(worker_id) = &task.directed_to {
                            let name = view
                                .workers
                                .iter()
                                .find(|w| &w.id == worker_id)
                                .map(|w| w.name_zh.as_str())
                                .unwrap_or(worker_id.as_str());
                            let queue = view.work_queues.get(worker_id);
                            let position = queue.and_then(|queue| queue.iter()
                                .position(|directive| directive.task_id == task.id));
                            let label = if let Some(position) = position {
                                format!("{name} · 待办第 {} 项", position + 1)
                            } else {
                                format!("待 {name} 接手")
                            };
                            if ui.link(label).clicked() {
                                *act = HudAction::Select(Some(SelectedEntity::Worker(worker_id.clone())));
                            }
                        } else if matches!(task.status, TaskStatus::Available | TaskStatus::Blocked)
                        {
                            ui.menu_button("加入待办…", |ui| {
                                for worker in &view.workers {
                                    let queued = view.work_queues.get(&worker.id).map_or(0, Vec::len);
                                    let permitted = worker
                                            .preferences
                                            .get(&task.category)
                                            .copied()
                                            .unwrap_or(0)
                                            > 0 && queued < MAX_QUEUED_JOBS;
                                    let availability = if queued >= MAX_QUEUED_JOBS {
                                        "待办已满"
                                    } else if !worker.active {
                                        "恢复接单后执行"
                                    } else if worker.assignment_id.is_some() {
                                        "当前任务结束后执行"
                                    } else {
                                        "条件满足后接手"
                                    };
                                    let label = format!("{} · 已排 {} 项 · {}", worker.name_zh, queued, availability);
                                    if ui
                                        .add_enabled(permitted, egui::Button::new(label))
                                        .clicked()
                                    {
                                        *act = HudAction::Command(Command::EnqueueTask {
                                            worker_id: worker.id.clone(),
                                            task_id: task.id.clone(),
                                            target_station_id: None,
                                        });
                                        ui.close_menu();
                                    }
                                }
                                ui.label("已安排的工作会依次执行；未启用此类工作或待办已满的人员不可选。");
                            });
                        }
                    });
                    if !task.blocking_reasons.is_empty() {
                        ui.colored_label(
                            WARN_YELLOW,
                            task.blocking_reasons
                                .iter()
                                .map(|reason| reason.label_zh())
                                .collect::<Vec<_>>()
                                .join(" · "),
                        );
                    }
                    if !task.station_ids.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("设备：");
                            for station_id in &task.station_ids {
                                if let Some(station) =
                                    view.stations.iter().find(|s| &s.id == station_id)
                                    && ui.link(&station.name_zh).clicked()
                                {
                                    *act = HudAction::Select(Some(SelectedEntity::Station(
                                        station_id.clone(),
                                    )));
                                }
                            }
                        });
                    }
                });
            });
        }
    }

    fn draw_schedule_drawer(&mut self, ui: &mut egui::Ui, view: &WorldView, act: &mut HudAction) {
        ui.horizontal(|ui| {
            ui.label("作息画刷:");
            for (tk, lbl) in [
                (TimeAssignment::Work, "专注实验 (工)"),
                (TimeAssignment::Joy, "用餐茶歇 (休)"),
                (TimeAssignment::Sleep, "休班睡眠 (睡)"),
                (TimeAssignment::Anything, "弹性在岗 (由)"),
            ] {
                if seg_button(ui, lbl, self.active_schedule_brush == tk).clicked() {
                    self.active_schedule_brush = tk;
                }
            }
        });
        ui.separator();
        for w in &view.workers {
            let Some(sched) = &w.schedule else {
                ui.label(format!("{}: 未启用 24h 排班", w.name_zh));
                continue;
            };
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(64.0, 22.0), |ui| {
                    ui.strong(&w.name_zh);
                });
                for (h, slot) in sched.iter().enumerate() {
                    let (bg, short) = match slot {
                        TimeAssignment::Work => (Color32::from_rgb(38, 72, 46), "工"),
                        TimeAssignment::Joy => (Color32::from_rgb(92, 68, 22), "休"),
                        TimeAssignment::Sleep => (Color32::from_rgb(34, 46, 68), "睡"),
                        TimeAssignment::Anything => (Color32::from_rgb(48, 56, 64), "由"),
                    };
                    let btn = egui::Button::new(egui::RichText::new(short).size(9.5))
                        .min_size(egui::vec2(22.0, 20.0))
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, SLATE_BORDER));
                    if ui.add(btn).clicked() {
                        *act = HudAction::Command(Command::SetWorkerSchedule {
                            worker_id: w.id.clone(),
                            hours: vec![h as u8],
                            assignment: self.active_schedule_brush,
                        });
                    }
                }
                if ui.button("复制").clicked() {
                    self.schedule_clipboard = Some(sched.clone());
                }
                if let Some(clip) = &self.schedule_clipboard
                    && clip.len() == 24
                    && ui.button("粘贴").clicked()
                {
                    // Apply Work/Joy/Sleep/Anything by group; send first matching diff via Work if clicked
                    for (h, &target_a) in clip.iter().enumerate() {
                        if sched.get(h) != Some(&target_a) {
                            *act = HudAction::Command(Command::SetWorkerSchedule {
                                worker_id: w.id.clone(),
                                hours: vec![h as u8],
                                assignment: target_a,
                            });
                            break;
                        }
                    }
                }
            });
        }
    }

    fn draw_orders_drawer(
        &mut self,
        ui: &mut egui::Ui,
        view: &WorldView,
        scenario: &Scenario,
        act: &mut HudAction,
    ) {
        ui.horizontal(|ui| {
            ui.label("新增实验委托:");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_order_code)
                    .hint_text("单号(可选)")
                    .desired_width(90.0),
            );
            for (ri, r) in scenario.recipes.iter().enumerate() {
                if seg_button(ui, &r.name_zh, self.new_order_recipe_idx == ri).clicked() {
                    self.new_order_recipe_idx = ri;
                }
            }
            for p in [
                OrderPriority::Urgent,
                OrderPriority::High,
                OrderPriority::Normal,
                OrderPriority::Low,
            ] {
                if seg_button(ui, priority_label_zh(p), self.new_order_prio == p).clicked() {
                    self.new_order_prio = p;
                }
            }
            if primary_button(ui, "创建并收样").clicked()
                && let Some(rec) = scenario.recipes.get(self.new_order_recipe_idx)
            {
                let code = self.new_order_code.trim().to_string();
                *act = HudAction::Command(Command::AddOrder {
                    order_code: if code.is_empty() { None } else { Some(code) },
                    recipe_id: rec.id.clone(),
                    priority: self.new_order_prio,
                });
                self.new_order_code.clear();
            }
        });
        ui.separator();
        for o in &view.orders {
            ui.horizontal(|ui| {
                ui.strong(&o.order_code);
                ui.label(&o.recipe_name_zh);
                ui.label(if o.completed {
                    "已归档完成".to_string()
                } else {
                    format!(
                        "第 {}/{} 步 · {}",
                        o.current_stage_index + 1,
                        o.total_stages,
                        o.current_stage_zh
                    )
                });
                if seg_button(ui, priority_label_zh(o.priority), !o.completed).clicked()
                    && !o.completed
                {
                    let next = match o.priority {
                        OrderPriority::Normal => OrderPriority::High,
                        OrderPriority::High => OrderPriority::Urgent,
                        OrderPriority::Urgent => OrderPriority::Low,
                        OrderPriority::Low => OrderPriority::Normal,
                    };
                    *act = HudAction::Command(Command::SetOrderPriority {
                        order_id: o.id,
                        priority: next,
                    });
                }
                if o.blocked {
                    rw_chip(ui, "阻塞", WARN_YELLOW, WARN_YELLOW_BG, AMBER);
                } else if o.completed {
                    rw_chip(ui, "完成", OK_GREEN, OK_GREEN_BG, OK_GREEN);
                }
            });
        }
    }

    fn draw_flow_drawer(&self, ui: &mut egui::Ui, view: &WorldView, act: &mut HudAction) {
        let stages = [
            (StationKind::BufferPrep, "配液制备"),
            (StationKind::Prep, "样品制备"),
            (StationKind::Centrifuge, "离心收获"),
            (StationKind::Chromatography, "层析纯化"),
            (StationKind::Tff, "超滤换液"),
            (StationKind::Analytics, "分析检测"),
            (StationKind::Archive, "归档入库"),
        ];
        ui.horizontal_wrapped(|ui| {
            for (kind, title) in stages {
                let machines: Vec<_> = view.stations.iter().filter(|s| s.kind == kind).collect();
                if machines.is_empty() {
                    continue;
                }
                rw_card_frame().show(ui, |ui| {
                    ui.set_width(210.0);
                    ui.strong(title);
                    for m in machines {
                        ui.horizontal(|ui| {
                            if ui.link(&m.name_zh).clicked() {
                                *act = HudAction::FocusTile(m.entry_pos);
                            }
                            ui.label(format!(
                                "×{:.2} · {}",
                                (m.work_speed_permille as f32) / 1000.0,
                                if m.faulted {
                                    "故障"
                                } else {
                                    m.slot_zh.as_str()
                                }
                            ));
                        });
                    }
                });
            }
        });
    }

    fn draw_ops_drawer(
        &mut self,
        ui: &mut egui::Ui,
        snapshots: &[SavedSnapshotEntry],
        act: &mut HudAction,
    ) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.snap_label_input)
                    .hint_text("快照标签(可选)")
                    .desired_width(140.0),
            );
            if primary_button(ui, "保存当前快照").clicked() {
                *act = HudAction::SaveSnapshot(self.snap_label_input.clone());
                self.snap_label_input.clear();
            }
            if ui.button("导出快照 JSON 文件").clicked() {
                *act = HudAction::ExportSnapshotFile;
            }
            if ui.button("导入并还原快照 JSON").clicked() {
                *act = HudAction::ImportSnapshotFile;
            }
            if ui.button("导出命令日志 JSON").clicked() {
                *act = HudAction::ExportCommandLogFile;
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if primary_button(ui, "观战智能体回放 (10×)").clicked() {
                *act = HudAction::StartAgentDemoReplay;
            }
            if ui.button("导入决策轨迹 JSON 回放").clicked() {
                *act = HudAction::ImportAgentReplayFile;
            }
        });
        ui.separator();
        if snapshots.is_empty() {
            ui.label("尚无已保存快照。保存快照后可随时还原或进行双分支反事实比较。");
        } else {
            for (si, s) in snapshots.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.strong(&s.label);
                    ui.label(format!(
                        "{} · {}...",
                        format_duration_human_zh(s.now_ms),
                        &s.state_hash[..s.state_hash.len().min(20)]
                    ));
                    if ui.button("还原").clicked() {
                        *act = HudAction::RestoreSnapshot(Box::new(s.snapshot.clone()));
                    }
                    if seg_button(ui, "设为推演起点", self.cmp_snap_idx == si).clicked() {
                        self.cmp_snap_idx = si;
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("推演时长(分钟):");
                ui.add(egui::DragValue::new(&mut self.cmp_horizon_min).range(1..=1440));
                for (bi, lbl) in [
                    (0, "分支B:全开分析仪"),
                    (1, "分支B:启用备机"),
                    (2, "分支B:补料+4"),
                ] {
                    if seg_button(ui, lbl, self.cmp_preset_b == bi).clicked() {
                        self.cmp_preset_b = bi;
                    }
                }
                if primary_button(ui, "执行双分支对照").clicked() {
                    *act = HudAction::RunBranchCompare {
                        snap_idx: self.cmp_snap_idx.min(snapshots.len() - 1),
                        horizon_ms: (self.cmp_horizon_min.max(1) as u64) * 60_000,
                        preset_b: self.cmp_preset_b,
                    };
                }
            });
            if let Some(cmp) = &self.last_comparison {
                ui.label(format!(
                    "{}: 完成 {}/{} | {}: 完成 {}/{}",
                    cmp.branch_a.branch_name,
                    cmp.branch_a.completed_orders,
                    cmp.branch_a.total_orders,
                    cmp.branch_b.branch_name,
                    cmp.branch_b.completed_orders,
                    cmp.branch_b.total_orders,
                ));
            }
        }
    }

    fn draw_log_drawer(&self, ui: &mut egui::Ui, view: &WorldView) {
        ui.strong(format!(
            "事件与操作记录（总计 {} · 最近 {} 条）",
            view.summary.events_processed_total,
            view.recent_events.len().min(80)
        ));
        for ev in view.recent_events.iter().rev().take(80) {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format_duration_human_zh(ev.time_ms.0))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.strong(&ev.label_zh);
                ui.label(&ev.detail_zh);
            });
        }
    }

    fn draw_game_menu(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        current_scenario_id: &str,
        act: &mut HudAction,
    ) {
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("menu_backdrop"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (_rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    0.0,
                    Color32::from_rgba_unmultiplied(6, 9, 13, 195),
                );
                if resp.clicked() {
                    self.game_menu_open = false;
                }
            });

        egui::Window::new("game_menu_window")
            .id(Id::new("game_menu_window"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(540.0, 520.0))
            .frame(rw_window_frame())
            .show(ctx, |ui| {
                rw_titlebar(ui, "PD Lab World — 系统菜单 (Menu)", None);
                egui::Frame::none()
                    .inner_margin(egui::Margin::same(14.0))
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("继续实验 (Esc)")
                                        .strong()
                                        .color(AMBER_BRIGHT),
                                )
                                .min_size(egui::vec2(510.0, 30.0))
                                .fill(AMBER_DARK_BG)
                                .stroke(Stroke::new(1.0_f32, AMBER_BRIGHT)),
                            )
                            .clicked()
                        {
                            self.game_menu_open = false;
                        }
                        ui.add_space(6.0);
                        egui::Grid::new("menu_btn_grid")
                            .num_columns(3)
                            .spacing([6.0, 6.0])
                            .show(ui, |ui| {
                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new("新建 / 编辑剧本"))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    *act = HudAction::OpenWizard;
                                }
                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new("实地蓝图测绘"))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    *act = HudAction::OpenBlueprint;
                                }
                                let god_lbl = if view.god_mode {
                                    "退出开发者模式"
                                } else {
                                    "开启开发者模式"
                                };
                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new(god_lbl))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    *act = HudAction::Command(Command::SetGodMode {
                                        enabled: !view.god_mode,
                                    });
                                }
                                ui.end_row();

                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new("观战智能体回放"))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    *act = HudAction::StartAgentDemoReplay;
                                }
                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new("存档与分支推演"))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    self.active_drawer = Some(DrawerKind::Ops);
                                }
                                if ui
                                    .add_sized([166.0, 28.0], egui::Button::new("居中复位视角"))
                                    .clicked()
                                {
                                    self.game_menu_open = false;
                                    *act = HudAction::CenterMap;
                                }
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("快速切换内置剧本")
                                .strong()
                                .color(AMBER),
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("menu_scen_scroll")
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for b in BUILTIN_SCENARIOS {
                                    let active = current_scenario_id == b.id;
                                    let btn = egui::Button::new(
                                        egui::RichText::new(format!(
                                            "{}\n{}",
                                            b.title_zh, b.subtitle_zh
                                        ))
                                        .size(11.5)
                                        .color(if active { AMBER_BRIGHT } else { TEXT_PRIMARY }),
                                    )
                                    .min_size(egui::vec2(506.0, 40.0))
                                    .fill(if active {
                                        AMBER_DARK_BG
                                    } else {
                                        Color32::from_rgb(20, 25, 31)
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if active { AMBER_BRIGHT } else { SLATE_BORDER },
                                    ));
                                    if ui.add(btn).clicked() {
                                        self.game_menu_open = false;
                                        *act = HudAction::LoadBuiltinScenario(b.id);
                                    }
                                    ui.add_space(3.0);
                                }
                            });

                        ui.add_space(8.0);
                        if can_quit_app() && danger_button(ui, "退出桌面程序").clicked() {
                            *act = HudAction::QuitApp;
                        }
                    });
            });
    }
}
