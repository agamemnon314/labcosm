use crate::art::{
    self, GizmoIcon, draw_gizmo_icon, draw_researcher_portrait, draw_selection_brackets,
    draw_station_portrait,
};
use crate::platform::can_quit_app;
use crate::theme::{
    self, AMBER, AMBER_BRIGHT, AMBER_DARK_BG, AUTO_CYAN, DANGER_RED, DANGER_RED_BG, GIZMO_BG,
    GIZMO_DISABLED, GIZMO_HOVER, INFO_BLUE, NAMEPLATE_BG, OK_GREEN, OK_GREEN_BG, PAUSE_BORDER_RED,
    SLATE_BORDER, SLATE_BORDER_LIGHT, SLATE_HEADER, SLATE_INPUT, SLATE_PANEL_TRANSLUCENT,
    TEXT_MUTED, TEXT_PRIMARY, W2_CORAL, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Color32, FontId, Key, Margin, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{
    GridPos, SampleLocation, ScenarioDef, StationId, TaskBlockReason, TaskId, TaskKind, TaskStatus,
    WorkerId, WorldView,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScenarioPreset {
    S10ComplexDetour,
    S10Backpressure,
    S10Pipeline,
    S9Reagent,
    S8Sample,
    S7SaveRestore,
    S6Autonomous,
    S5Contention,
    S4CancelReplace,
    S3Queue,
    S2Detour,
    S1Regression,
}

impl ScenarioPreset {
    pub const ALL: [Self; 12] = [
        Self::S10ComplexDetour,
        Self::S10Backpressure,
        Self::S10Pipeline,
        Self::S9Reagent,
        Self::S8Sample,
        Self::S7SaveRestore,
        Self::S6Autonomous,
        Self::S5Contention,
        Self::S4CancelReplace,
        Self::S3Queue,
        Self::S2Detour,
        Self::S1Regression,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::S10ComplexDetour => "S10 迷宫绕障",
            Self::S10Backpressure => "S10 下游背压",
            Self::S10Pipeline => "S10 双机流水",
            Self::S9Reagent => "S9 试剂台账",
            Self::S8Sample => "S8 样本流转",
            Self::S7SaveRestore => "S7 快照读档",
            Self::S6Autonomous => "S6 自动自检",
            Self::S5Contention => "S5 双人争抢",
            Self::S4CancelReplace => "S4 途中取消",
            Self::S3Queue => "S3 连续排队",
            Self::S2Detour => "S2 绕障寻路",
            Self::S1Regression => "S1 原地检查",
        }
    }

    #[must_use]
    pub fn load_scenario(self) -> ScenarioDef {
        match self {
            Self::S10ComplexDetour => serde_json::from_str(include_str!(
                "../../../scenarios/s10_complex_detour_lab.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_pipeline_default()),
            Self::S10Backpressure => serde_json::from_str(include_str!(
                "../../../scenarios/s10_downstream_backpressure.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_backpressure_default()),
            Self::S10Pipeline => serde_json::from_str(include_str!(
                "../../../scenarios/s10_two_station_pipeline.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s10_pipeline_default()),
            Self::S9Reagent => serde_json::from_str(include_str!(
                "../../../scenarios/s9_reagent_consumables.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s9_default()),
            Self::S8Sample => {
                serde_json::from_str(include_str!("../../../scenarios/s8_sample_lifecycle.json"))
                    .unwrap_or_else(|_| ScenarioDef::s8_default())
            }
            Self::S7SaveRestore => {
                serde_json::from_str(include_str!("../../../scenarios/s7_save_restore.json"))
                    .unwrap_or_else(|_| ScenarioDef::s7_default())
            }
            Self::S6Autonomous => {
                serde_json::from_str(include_str!("../../../scenarios/s6_autonomous_check.json"))
                    .unwrap_or_else(|_| ScenarioDef::s6_default())
            }
            Self::S5Contention => serde_json::from_str(include_str!(
                "../../../scenarios/s5_two_workers_walk_contention.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s5_walk_contention_default()),
            Self::S4CancelReplace => serde_json::from_str(include_str!(
                "../../../scenarios/s4_cancel_and_replace.json"
            ))
            .unwrap_or_else(|_| ScenarioDef::s4_default()),
            Self::S3Queue => {
                serde_json::from_str(include_str!("../../../scenarios/s3_sequential_queue.json"))
                    .unwrap_or_else(|_| ScenarioDef::s3_default())
            }
            Self::S2Detour => {
                serde_json::from_str(include_str!("../../../scenarios/s2_detour_obstacle.json"))
                    .unwrap_or_else(|_| ScenarioDef::s2_detour_default())
            }
            Self::S1Regression => {
                serde_json::from_str(include_str!("../../../scenarios/s1_manual_check.json"))
                    .unwrap_or_else(|_| ScenarioDef::s1_default())
            }
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InspectTab {
    Bills,
    History,
    Logs,
}

#[derive(Clone, Debug)]
pub enum HudAction {
    SelectTarget(SelectedTarget),
    FocusWorker(WorkerId),
    FocusStation(StationId),
    SelectPreset(ScenarioPreset),
    EnqueueManualCheck,
    EnqueueAutonomousCheck,
    EnqueueSampleProcess,
    RestockReagent,
    QuickSaveSnapshot,
    QuickLoadSnapshot,
    CancelMostRelevant,
    CancelTask(TaskId),
    TogglePause,
    SetSpeed(u32),
    StepOne,
    StepFive,
    ResetWorld,
    ResetCamera,
    QuitApp,
}

pub struct HudOutput {
    pub actions: Vec<HudAction>,
    pub pointer_over_hud: bool,
}

fn track_rect(screen: Rect, pointer: Option<Pos2>, rect: Rect, any_hit: &mut bool) {
    let _ = screen;
    if let Some(p) = pointer
        && rect.contains(p)
    {
        *any_hit = true;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_rimworld_hud(
    ctx: &egui::Context,
    view: &WorldView,
    visuals: &VisualStateTracker,
    preset: ScenarioPreset,
    selected: SelectedTarget,
    open_tab: &mut Option<InspectTab>,
    speed_multiplier: u32,
    hover_cell: Option<GridPos>,
    now_secs: f64,
    subtick_alpha: f32,
    zoom: f32,
    has_snapshot: bool,
) -> HudOutput {
    let mut actions = Vec::new();
    let screen = ctx.screen_rect();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let mut pointer_over_hud = false;

    // 1. RimWorld pause frame outline around viewport
    if view.paused {
        let fg = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("rw_pause_border"),
        ));
        fg.rect_stroke(
            screen.shrink(1.5_f32),
            0.0,
            Stroke::new(3.0_f32, PAUSE_BORDER_RED),
        );
    }

    // 2. Top-Left Stage Selector + Telemetry Readout
    let top_left_area = egui::Area::new(egui::Id::new("hud_top_left"))
        .anchor(egui::Align2::LEFT_TOP, Vec2::new(12.0_f32, 10.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(10.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("preset_combo")
                            .selected_text(
                                egui::RichText::new(preset.label())
                                    .strong()
                                    .size(12.0)
                                    .color(AMBER_BRIGHT),
                            )
                            .width(116.0_f32)
                            .show_ui(ui, |ui| {
                                for p in ScenarioPreset::ALL {
                                    if ui.selectable_label(preset == p, p.label()).clicked() {
                                        actions.push(HudAction::SelectPreset(p));
                                    }
                                }
                            });
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("完工 {}", view.completed_count))
                                .size(11.5)
                                .strong()
                                .color(OK_GREEN),
                        );
                        ui.label(
                            egui::RichText::new(format!("· 取消 {}", view.cancelled_count))
                                .size(11.5)
                                .color(if view.cancelled_count > 0 {
                                    WARN_YELLOW
                                } else {
                                    TEXT_MUTED
                                }),
                        );
                        let active_or_pending = view
                            .tasks
                            .iter()
                            .filter(|t| {
                                !matches!(
                                    t.status,
                                    TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                                )
                            })
                            .count();
                        ui.label(
                            egui::RichText::new(format!("· 排队 {active_or_pending}"))
                                .size(11.5)
                                .color(INFO_BLUE),
                        );
                        if let Some(r) = &view.reagent {
                            ui.label(
                                egui::RichText::new(format!(
                                    "· 试剂 {}/{} (约{})",
                                    r.in_stock, r.total_received, r.reservable
                                ))
                                .size(11.5)
                                .color(if r.reservable == 0 {
                                    DANGER_RED
                                } else {
                                    OK_GREEN
                                }),
                            );
                        }
                        if !view.task_blocks.is_empty() {
                            ui.label(
                                egui::RichText::new(format!("· 阻塞 {}", view.task_blocks.len()))
                                    .size(11.5)
                                    .strong()
                                    .color(WARN_YELLOW),
                            );
                        }
                    });
                });
        });
    track_rect(
        screen,
        pointer,
        top_left_area.response.rect,
        &mut pointer_over_hud,
    );

    // 3. RimWorld `Messages` floating fading toast stack under top-left bar
    if !visuals.toasts.is_empty() {
        let toast_area = egui::Area::new(egui::Id::new("hud_messages"))
            .anchor(egui::Align2::LEFT_TOP, Vec2::new(12.0_f32, 54.0_f32))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                for toast in visuals.toasts.iter().rev() {
                    let age = (now_secs - toast.created_secs).max(0.0);
                    let fade = if toast.sticky || age < 5.5 {
                        1.0_f32
                    } else {
                        (1.0_f32 - ((age - 5.5) / 2.0) as f32).clamp(0.0_f32, 1.0_f32)
                    };
                    let flash = if age < 0.35 {
                        ((1.0 - age / 0.35) * 0.35) as f32
                    } else {
                        0.0_f32
                    };
                    let (fg, bg, bd) = if toast.is_err {
                        (DANGER_RED, DANGER_RED_BG, DANGER_RED)
                    } else {
                        (OK_GREEN, OK_GREEN_BG, OK_GREEN)
                    };
                    let bg_alpha = bg.gamma_multiply(fade * (0.92_f32 + flash));
                    egui::Frame::none()
                        .fill(bg_alpha)
                        .stroke(Stroke::new(1.0_f32, bd.gamma_multiply(fade)))
                        .rounding(Rounding::same(2.0))
                        .inner_margin(Margin::symmetric(8.0_f32, 4.0_f32))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&toast.text)
                                    .size(11.5)
                                    .color(fg.gamma_multiply(fade)),
                            );
                        });
                    ui.add_space(3.0_f32);
                }
            });
        let _ = toast_area;
    }

    // 4. Top-Right Desktop Exit Pill
    if can_quit_app() {
        let quit_area = egui::Area::new(egui::Id::new("hud_top_right"))
            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-12.0_f32, 10.0_f32))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                theme::rw_window_frame()
                    .inner_margin(Margin::symmetric(6.0_f32, 4.0_f32))
                    .show(ui, |ui| {
                        if ui
                            .button(egui::RichText::new("退出桌面").size(11.5))
                            .clicked()
                        {
                            actions.push(HudAction::QuitApp);
                        }
                    });
            });
        track_rect(
            screen,
            pointer,
            quit_area.response.rect,
            &mut pointer_over_hud,
        );
    }

    // 5. Top-Center `ColonistBar` (Researchers + Station quick card)
    let bar_anchor_x = if screen.width() >= 1200.0_f32 {
        80.0_f32
    } else {
        40.0_f32
    };
    let colonist_area = egui::Area::new(egui::Id::new("hud_colonist_bar"))
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(bar_anchor_x, 10.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(15, 20, 26, 206))
                .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::symmetric(8.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for w in &view.workers {
                            let is_sel = selected == SelectedTarget::Worker(w.id);
                            let is_waiting = view.wait_queue.iter().any(|r| r.worker_id == w.id);
                            let (card_rect, resp) = ui
                                .allocate_exact_size(Vec2::new(76.0_f32, 84.0_f32), Sense::click());
                            let painter = ui.painter_at(card_rect);
                            let bg = if is_sel {
                                Color32::from_rgb(42, 52, 66)
                            } else if resp.hovered() {
                                GIZMO_HOVER
                            } else {
                                GIZMO_BG
                            };
                            painter.rect_filled(card_rect, Rounding::same(2.0), bg);

                            let portrait_rect = Rect::from_min_max(
                                card_rect.left_top() + Vec2::new(8.0_f32, 4.0_f32),
                                Pos2::new(
                                    card_rect.right() - 8.0_f32,
                                    card_rect.bottom() - 29.0_f32,
                                ),
                            );
                            draw_researcher_portrait(
                                &painter,
                                portrait_rect,
                                w.id,
                                w.busy && !w.moving,
                            );

                            // Top-right status dot
                            let dot_col = if w.moving {
                                INFO_BLUE
                            } else if w.busy {
                                WORK_EMERALD
                            } else if is_waiting {
                                WARN_YELLOW
                            } else {
                                Color32::from_rgb(120, 134, 150)
                            };
                            painter.circle_filled(
                                Pos2::new(card_rect.right() - 7.0_f32, card_rect.top() + 7.0_f32),
                                3.5_f32,
                                dot_col,
                            );

                            // Bottom nameplate
                            let name_band = Rect::from_min_max(
                                Pos2::new(
                                    card_rect.left() + 1.0_f32,
                                    card_rect.bottom() - 28.0_f32,
                                ),
                                Pos2::new(
                                    card_rect.right() - 1.0_f32,
                                    card_rect.bottom() - 1.0_f32,
                                ),
                            );
                            painter.rect_filled(name_band, 0.0, NAMEPLATE_BG);
                            painter.text(
                                Pos2::new(name_band.center().x, name_band.top() + 2.5_f32),
                                egui::Align2::CENTER_TOP,
                                &w.name,
                                FontId::proportional(9.5),
                                TEXT_PRIMARY,
                            );
                            let sub_txt = if w.moving {
                                "行走"
                            } else if w.busy {
                                "操作"
                            } else if is_waiting {
                                "等候"
                            } else {
                                "空闲"
                            };
                            painter.text(
                                Pos2::new(name_band.center().x, name_band.bottom() - 2.5_f32),
                                egui::Align2::CENTER_BOTTOM,
                                sub_txt,
                                FontId::proportional(8.5),
                                dot_col,
                            );

                            painter.rect_stroke(
                                card_rect,
                                Rounding::same(2.0),
                                Stroke::new(
                                    if is_sel { 1.6_f32 } else { 1.0_f32 },
                                    if is_sel { AMBER_BRIGHT } else { SLATE_BORDER },
                                ),
                            );

                            if is_sel {
                                draw_selection_brackets(
                                    &painter,
                                    card_rect.shrink(3.0_f32),
                                    AMBER_BRIGHT,
                                    0.0,
                                    now_secs,
                                );
                            }

                            if resp.double_clicked() {
                                actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
                                actions.push(HudAction::FocusWorker(w.id));
                            } else if resp.clicked() {
                                actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
                            }
                            resp.on_hover_text(format!(
                                "{} ({}) · 位置 ({},{})\n单击选中，双击镜头居中",
                                w.name, w.id, w.pos.x, w.pos.y
                            ));
                        }

                        // Thin divider + All Station quick cards (`S1`, `S2`, ...)
                        ui.separator();
                        for station in &view.stations {
                            let st_sel = selected == SelectedTarget::Station(station.id);
                            let (st_rect, st_resp) = ui
                                .allocate_exact_size(Vec2::new(76.0_f32, 84.0_f32), Sense::click());
                            let st_painter = ui.painter_at(st_rect);
                            st_painter.rect_filled(
                                st_rect,
                                Rounding::same(2.0),
                                if st_sel {
                                    Color32::from_rgb(38, 52, 68)
                                } else if st_resp.hovered() {
                                    GIZMO_HOVER
                                } else {
                                    GIZMO_BG
                                },
                            );
                            let st_icon_rect = Rect::from_min_max(
                                st_rect.left_top() + Vec2::new(9.0_f32, 4.0_f32),
                                Pos2::new(st_rect.right() - 9.0_f32, st_rect.bottom() - 29.0_f32),
                            );
                            draw_station_portrait(
                                &st_painter,
                                st_icon_rect,
                                station.autonomous.is_some(),
                                station.occupied_by.is_some(),
                            );
                            let st_band = Rect::from_min_max(
                                Pos2::new(st_rect.left() + 1.0_f32, st_rect.bottom() - 28.0_f32),
                                Pos2::new(st_rect.right() - 1.0_f32, st_rect.bottom() - 1.0_f32),
                            );
                            st_painter.rect_filled(st_band, 0.0, NAMEPLATE_BG);
                            let short_name: String = station.name.chars().take(5).collect();
                            st_painter.text(
                                Pos2::new(st_band.center().x, st_band.top() + 2.5_f32),
                                egui::Align2::CENTER_TOP,
                                short_name,
                                FontId::proportional(9.2),
                                TEXT_PRIMARY,
                            );
                            let (st_sub, st_col) = if let Some(out_s) = station.output_sample
                                && station.autonomous.is_none()
                            {
                                (format!("待取 {out_s}"), WARN_YELLOW)
                            } else if let Some(auto) = &station.autonomous {
                                (
                                    format!("自动 {}/{}", auto.ticks_spent, auto.total_auto_ticks),
                                    AUTO_CYAN,
                                )
                            } else if station.occupied_by.is_some() {
                                ("占用中".to_owned(), WORK_EMERALD)
                            } else {
                                ("待机".to_owned(), TEXT_MUTED)
                            };
                            st_painter.text(
                                Pos2::new(st_band.center().x, st_band.bottom() - 2.5_f32),
                                egui::Align2::CENTER_BOTTOM,
                                st_sub,
                                FontId::proportional(8.5),
                                st_col,
                            );
                            st_painter.rect_stroke(
                                st_rect,
                                Rounding::same(2.0),
                                Stroke::new(
                                    if st_sel { 1.6_f32 } else { 1.0_f32 },
                                    if st_sel { AMBER_BRIGHT } else { SLATE_BORDER },
                                ),
                            );
                            if st_sel {
                                draw_selection_brackets(
                                    &st_painter,
                                    st_rect.shrink(3.0_f32),
                                    AMBER_BRIGHT,
                                    0.0,
                                    now_secs,
                                );
                            }
                            if st_resp.double_clicked() {
                                actions.push(HudAction::SelectTarget(SelectedTarget::Station(
                                    station.id,
                                )));
                                actions.push(HudAction::FocusStation(station.id));
                            } else if st_resp.clicked() {
                                actions.push(HudAction::SelectTarget(SelectedTarget::Station(
                                    station.id,
                                )));
                            }
                            st_resp.on_hover_text(format!(
                                "{} ({})\n单击选中，双击镜头居中",
                                station.name, station.id
                            ));
                        }
                    });
                });
        });
    track_rect(
        screen,
        pointer,
        colonist_area.response.rect,
        &mut pointer_over_hud,
    );

    // 6. Bottom-Left `InspectPane` + `ITab` Drawer (`MainTabWindow_Inspect` & `InspectPaneUtility`)
    let pane_w = if screen.width() < 1180.0_f32 {
        336.0_f32
    } else {
        382.0_f32
    };
    let inspect_area = egui::Area::new(egui::Id::new("hud_inspect_pane"))
        .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(12.0_f32, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_width(pane_w);

            // Optional open ITab drawer perched directly above the tab strip
            if let Some(tab) = *open_tab {
                egui::Frame::none()
                    .fill(SLATE_PANEL_TRANSLUCENT)
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
                    .rounding(Rounding::same(2.0))
                    .inner_margin(Margin::same(8.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(pane_w - 18.0_f32);
                        let drawer_h = if screen.height() >= 820.0_f32 {
                            238.0_f32
                        } else {
                            188.0_f32
                        };
                        ui.set_height(drawer_h);
                        render_itab_contents(ui, tab, view, &mut actions);
                    });
            }

            // ITab row (`72x30` inspired tabs flush on top of InspectPane)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0_f32;
                let active_bills = view
                    .tasks
                    .iter()
                    .filter(|t| {
                        !matches!(
                            t.status,
                            TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                        )
                    })
                    .count();
                let tabs = [
                    (InspectTab::Bills, format!("任务单 ({active_bills})")),
                    (
                        InspectTab::History,
                        format!(
                            "记录 ({})",
                            view.completions.len() + view.cancellations.len()
                        ),
                    ),
                    (InspectTab::Logs, format!("日志 ({})", view.logs.len())),
                ];
                for (tab_kind, label) in tabs {
                    let is_open = *open_tab == Some(tab_kind);
                    let resp = ui.add_sized(
                        Vec2::new(96.0_f32, 26.0_f32),
                        egui::Button::new(
                            egui::RichText::new(label).size(11.0).color(if is_open {
                                AMBER_BRIGHT
                            } else {
                                TEXT_PRIMARY
                            }),
                        )
                        .fill(if is_open {
                            SLATE_HEADER
                        } else {
                            Color32::from_rgb(20, 25, 32)
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_open { AMBER_BRIGHT } else { SLATE_BORDER },
                        ))
                        .rounding(Rounding {
                            nw: 2.0,
                            ne: 2.0,
                            sw: 0.0,
                            se: 0.0,
                        }),
                    );
                    if resp.clicked() {
                        *open_tab = if is_open { None } else { Some(tab_kind) };
                    }
                }
            });

            // Main Bottom-Left `InspectPane` (`PaneHeight ~ 162px`)
            egui::Frame::none()
                .fill(SLATE_PANEL_TRANSLUCENT)
                .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
                .rounding(Rounding::same(2.0))
                .inner_margin(Margin::same(10.0_f32))
                .show(ui, |ui| {
                    ui.set_width(pane_w - 22.0_f32);
                    ui.set_height(142.0_f32);
                    render_inspect_pane_body(ui, view, selected, subtick_alpha, &mut actions);
                });
        });
    track_rect(
        screen,
        pointer,
        inspect_area.response.rect,
        &mut pointer_over_hud,
    );

    // 7. Bottom-Center `GizmoGridDrawer` (`Command_Action` vector-icon square tiles)
    let gizmo_start_x = 12.0_f32 + pane_w + 10.0_f32;
    let time_box_w = 246.0_f32;
    let avail_gizmo_w = (screen.width() - gizmo_start_x - time_box_w - 22.0_f32).max(200.0_f32);
    let has_samples = !view.samples.is_empty();
    let has_reagent = view.reagent.is_some();
    let tile_count = 8usize + usize::from(has_samples) + usize::from(has_reagent);
    let max_tile_fit = ((avail_gizmo_w - ((tile_count.saturating_sub(1)) as f32 * 4.0_f32))
        / tile_count as f32)
        .floor();
    let tile_size = max_tile_fit.clamp(50.0_f32, 68.0_f32);
    let can_cancel = view.tasks.iter().any(|t| {
        matches!(
            t.status,
            TaskStatus::Pending
                | TaskStatus::InProgress { .. }
                | TaskStatus::AutonomousRunning { .. }
                | TaskStatus::AwaitingUnload { .. }
        ) && !t.cancel_requested
    }) || view.workers.iter().any(|w| w.active_job_id.is_some());

    let gizmo_area = egui::Area::new(egui::Id::new("hud_gizmos"))
        .anchor(
            egui::Align2::LEFT_BOTTOM,
            Vec2::new(gizmo_start_x, -12.0_f32),
        )
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_max_width(avail_gizmo_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0_f32);

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::ManualCheck,
                    "人工检查",
                    "1",
                    Some(&format!("{}t", view.station.default_check_duration_ticks)),
                    true,
                    &format!(
                        "添加人工检查任务（{} ticks），自动空闲调度人员并启动播放",
                        view.station.default_check_duration_ticks
                    ),
                    Key::Num1,
                ) {
                    actions.push(HudAction::EnqueueManualCheck);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::AutonomousCheck,
                    "自动自检",
                    "2",
                    Some(&format!(
                        "{}+{}t",
                        view.station.default_auto_setup_ticks, view.station.default_auto_run_ticks
                    )),
                    true,
                    &format!(
                        "添加人机分离自检任务：人工启动 {}t 后人员释放，设备独立运行 {}t",
                        view.station.default_auto_setup_ticks, view.station.default_auto_run_ticks
                    ),
                    Key::Num2,
                ) {
                    actions.push(HudAction::EnqueueAutonomousCheck);
                }

                if has_samples
                    && draw_gizmo_tile(
                        ui,
                        tile_size,
                        GizmoIcon::SampleProcess,
                        "样本流转",
                        "3",
                        if view.stations.len() >= 2 {
                            Some("A→B")
                        } else {
                            None
                        },
                        true,
                        "新建样本取放加工任务（自动适配当前单站 S8/S9 或双站 A→B 流水线）",
                        Key::Num3,
                    )
                {
                    actions.push(HudAction::EnqueueSampleProcess);
                }

                if has_reagent
                    && draw_gizmo_tile(
                        ui,
                        tile_size,
                        GizmoIcon::RestockReagent,
                        "补料 +1",
                        "G",
                        None,
                        true,
                        "补给 +1 份试剂入库（即时唤醒因 MissingReagent 阻塞的排队任务）",
                        Key::G,
                    )
                {
                    actions.push(HudAction::RestockReagent);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::SaveSnapshot,
                    "快存 S7",
                    "F5",
                    None,
                    true,
                    "保存当前世界状态 JSON 快照（含在途路径/自主读秒/样本与台账）",
                    Key::F5,
                ) {
                    actions.push(HudAction::QuickSaveSnapshot);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::LoadSnapshot,
                    "读档 S7",
                    "F9",
                    None,
                    has_snapshot,
                    if has_snapshot {
                        "恢复上一次保存的 S7 快照并继续推进"
                    } else {
                        "尚未保存快照，请先按快存 S7 [F5]"
                    },
                    Key::F9,
                ) {
                    actions.push(HudAction::QuickLoadSnapshot);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::CancelTask,
                    "取消任务",
                    "C",
                    None,
                    can_cancel,
                    if can_cancel {
                        "尝试取消当前活跃/待办任务（已携样本将安全归位，自检按规则拒绝）"
                    } else {
                        "当前没有可取消的活跃或待办任务"
                    },
                    Key::C,
                ) {
                    actions.push(HudAction::CancelMostRelevant);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::StepOne,
                    "单步 +1t",
                    ".",
                    None,
                    true,
                    "暂停并精确推进一步（+1 tick，1 tick = 1s）",
                    Key::Period,
                ) {
                    actions.push(HudAction::StepOne);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::StepFive,
                    "推进 +5t",
                    ">",
                    None,
                    true,
                    "暂停并连续推进 5 个确定性 Tick",
                    Key::CloseBracket,
                ) {
                    actions.push(HudAction::StepFive);
                }

                if draw_gizmo_tile(
                    ui,
                    tile_size,
                    GizmoIcon::ResetScene,
                    "重置实验",
                    "R",
                    None,
                    true,
                    "重置当前预设场景至 t=0 初始状态",
                    Key::R,
                ) {
                    actions.push(HudAction::ResetWorld);
                }
            });
        });
    track_rect(
        screen,
        pointer,
        gizmo_area.response.rect,
        &mut pointer_over_hud,
    );

    // 8. Bottom-Right `MouseoverReadout` + Clock & RimWorld `TimeControls`
    // Split into 3 independent shrink-wrapped RIGHT_BOTTOM Areas so `egui` lays out horizontally without expanding across the map.
    let time_speed_area = egui::Area::new(egui::Id::new("hud_time_speed"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0_f32, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(8.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if draw_time_speed_button(ui, "||", "暂停 / 继续 [Space]", view.paused)
                        {
                            actions.push(HudAction::TogglePause);
                        }
                        for (mult, glyphs, tip) in [
                            (1u32, "▶ 1x", "正常速度 (1 tick/s)"),
                            (2u32, "▶▶ 2x", "快速 (2 ticks/s)"),
                            (5u32, "▶▶▶ 5x", "极速 (5 ticks/s)"),
                        ] {
                            let active = !view.paused && speed_multiplier == mult;
                            if draw_time_speed_button(ui, glyphs, tip, active) {
                                actions.push(HudAction::SetSpeed(mult));
                            }
                        }
                    });
                });
        });
    track_rect(
        screen,
        pointer,
        time_speed_area.response.rect,
        &mut pointer_over_hud,
    );

    let clock_area = egui::Area::new(egui::Id::new("hud_clock_readout"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0_f32, -56.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(8.0_f32, 5.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let status_txt = if view.paused {
                            ("已暂停", WARN_YELLOW)
                        } else {
                            ("运行中", OK_GREEN)
                        };
                        ui.label(
                            egui::RichText::new(status_txt.0)
                                .size(11.0)
                                .strong()
                                .color(status_txt.1),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("t = {} tick", view.now_tick))
                                .monospace()
                                .strong()
                                .size(12.5)
                                .color(AMBER_BRIGHT),
                        );
                        ui.separator();
                        if ui
                            .small_button(format!("居中 {:.0}%", zoom * 100.0_f32))
                            .on_hover_text(
                                "重置镜头视角与缩放 [Home]\n滚轮缩放 · 右键/中键或 WASD 拖拽平移",
                            )
                            .clicked()
                        {
                            actions.push(HudAction::ResetCamera);
                        }
                    });
                });
        });
    track_rect(
        screen,
        pointer,
        clock_area.response.rect,
        &mut pointer_over_hud,
    );

    if let Some(cell) = hover_cell {
        let mouseover_area = egui::Area::new(egui::Id::new("hud_mouseover_readout"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0_f32, -96.0_f32))
            .order(egui::Order::Middle)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(12, 16, 22, 200))
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                    .rounding(Rounding::same(2.0))
                    .inner_margin(Margin::symmetric(8.0_f32, 4.0_f32))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(art::hover_cell_summary(view, cell))
                                .size(11.0)
                                .color(TEXT_PRIMARY),
                        );
                    });
            });
        let _ = mouseover_area;
    }

    HudOutput {
        actions,
        pointer_over_hud,
    }
}

fn render_inspect_pane_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: SelectedTarget,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    match selected {
        SelectedTarget::Station(sid) => {
            let st = view
                .stations
                .iter()
                .find(|s| s.id == sid)
                .unwrap_or(&view.station);
            ui.horizontal(|ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
                draw_station_portrait(
                    &ui.painter_at(icon_r),
                    icon_r,
                    st.autonomous.is_some(),
                    st.occupied_by.is_some(),
                );
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{} ({})", st.name, st.id))
                            .strong()
                            .size(13.5)
                            .color(AMBER_BRIGHT),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "占地 ({},{}) · 操作位 ({},{}) · 人工 {}t / 自检 {}+{}t",
                            st.footprint_pos.x,
                            st.footprint_pos.y,
                            st.interaction_pos.x,
                            st.interaction_pos.y,
                            st.default_check_duration_ticks,
                            st.default_auto_setup_ticks,
                            st.default_auto_run_ticks,
                        ))
                        .size(10.5)
                        .color(TEXT_MUTED),
                    );
                });
            });
            ui.add_space(5.0_f32);

            if let Some(auto) = &st.autonomous {
                let ratio = ((auto.ticks_spent as f32
                    + if view.paused || view.now_tick <= auto.auto_start_tick {
                        0.0_f32
                    } else {
                        subtick_alpha
                    })
                    / auto.total_auto_ticks.max(1) as f32)
                    .clamp(0.0_f32, 1.0_f32);
                ui.colored_label(
                    AUTO_CYAN,
                    format!(
                        "自主运行中 {} · 人员已释放，剩余 {}t",
                        auto.task_id, auto.ticks_remaining
                    ),
                );
                draw_panel_fillable_bar(
                    ui,
                    ratio,
                    AUTO_CYAN,
                    &format!(
                        "自主推进 {}/{} ticks",
                        auto.ticks_spent, auto.total_auto_ticks
                    ),
                );
            } else if let Some(out_smp) = st.output_sample {
                ui.colored_label(
                    WARN_YELLOW,
                    format!("输出位滞留 {out_smp} · 设备锁定等待卸载/转移后释放"),
                );
            } else if let Some(occ) = st.occupied_by {
                let holder = view.workers.iter().find(|w| w.id == occ.worker_id);
                if let Some(w) = holder
                    && w.busy
                    && !w.moving
                    && w.total_duration > 0
                {
                    let ratio = ((w.ticks_spent as f32
                        + if view.paused { 0.0_f32 } else { subtick_alpha })
                        / w.total_duration as f32)
                        .clamp(0.0_f32, 1.0_f32);
                    ui.colored_label(
                        WORK_EMERALD,
                        format!(
                            "人工操作占用 · {} 执行 {}（余 {}t）",
                            occ.worker_id, occ.job_id, w.ticks_remaining
                        ),
                    );
                    draw_panel_fillable_bar(
                        ui,
                        ratio,
                        WORK_EMERALD,
                        &format!("人工工时 {}/{} ticks", w.ticks_spent, w.total_duration),
                    );
                } else {
                    ui.colored_label(
                        WARN_YELLOW,
                        format!(
                            "在途预约占用 (1/1) · {} / {} 正在前往操作位",
                            occ.worker_id, occ.job_id
                        ),
                    );
                }
            } else {
                ui.colored_label(OK_GREEN, "设备状态: 空闲 (0/1) · 可接受人工或自动指令");
            }
        }
        SelectedTarget::Worker(wid) => {
            if let Some(w) = view.workers.iter().find(|w| w.id == wid) {
                ui.horizontal(|ui| {
                    let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
                    draw_researcher_portrait(
                        &ui.painter_at(icon_r),
                        icon_r,
                        w.id,
                        w.busy && !w.moving,
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} ({})", w.name, w.id))
                                .strong()
                                .size(13.5)
                                .color(AMBER_BRIGHT),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "网格位置: ({}, {}) · {} · 点击头像可切回设备",
                                w.pos.x,
                                w.pos.y,
                                w.cur_toil_kind.as_deref().unwrap_or("待命状态")
                            ))
                            .size(10.5)
                            .color(TEXT_MUTED),
                        );
                    });
                });
                ui.add_space(6.0_f32);
                if let Some(jid) = w.active_job_id {
                    if w.moving {
                        ui.colored_label(
                            INFO_BLUE,
                            format!(
                                "状态: 沿规划路径前往操作位 ({}) · 剩余 {} 格（随后作业 {}t）",
                                jid,
                                w.path_remaining.len(),
                                w.ticks_remaining
                            ),
                        );
                    } else {
                        let ratio = if w.total_duration > 0 {
                            ((w.ticks_spent as f32
                                + if view.paused { 0.0_f32 } else { subtick_alpha })
                                / w.total_duration as f32)
                                .clamp(0.0_f32, 1.0_f32)
                        } else {
                            0.0_f32
                        };
                        ui.colored_label(
                            WORK_EMERALD,
                            format!(
                                "状态: 在位操作 ({}) · 进度 {}/{} ticks（余 {}t）",
                                jid, w.ticks_spent, w.total_duration, w.ticks_remaining
                            ),
                        );
                        draw_panel_fillable_bar(
                            ui,
                            ratio,
                            WORK_EMERALD,
                            &format!("操作进度 {}/{}", w.ticks_spent, w.total_duration),
                        );
                    }
                } else {
                    let is_waiting = view.wait_queue.iter().any(|r| r.worker_id == w.id);
                    if is_waiting {
                        ui.colored_label(WARN_YELLOW, "状态: 等候设备释放中（FIFO 请求排队）");
                    } else {
                        ui.colored_label(TEXT_MUTED, "状态: 空闲（已释放，随时可接下一件工作）");
                    }
                }
            }
        }
    }

    // Bottom quick selector row inside InspectPane
    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("快选:").size(10.5).color(TEXT_MUTED));
            for st in &view.stations {
                if theme::seg_button(
                    ui,
                    &format!("{}", st.id),
                    selected == SelectedTarget::Station(st.id),
                )
                .clicked()
                {
                    actions.push(HudAction::SelectTarget(SelectedTarget::Station(st.id)));
                }
            }
            for w in &view.workers {
                if theme::seg_button(
                    ui,
                    &format!("{}", w.id),
                    selected == SelectedTarget::Worker(w.id),
                )
                .clicked()
                {
                    actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
                }
            }
        });
    });
}

fn draw_panel_fillable_bar(ui: &mut egui::Ui, ratio: f32, fill_col: Color32, text: &str) {
    let w = ui.available_width().max(80.0_f32);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 16.0_f32), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(2.0), SLATE_INPUT);
    if ratio > 0.01_f32 {
        let fg = Rect::from_min_size(
            rect.min + Vec2::splat(1.5_f32),
            Vec2::new(
                ((rect.width() - 3.0_f32) * ratio).max(4.0_f32),
                rect.height() - 3.0_f32,
            ),
        );
        p.rect_filled(fg, Rounding::same(1.5), fill_col.gamma_multiply(0.75_f32));
    }
    p.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, SLATE_BORDER),
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        TEXT_PRIMARY,
    );
}

fn render_itab_contents(
    ui: &mut egui::Ui,
    tab: InspectTab,
    view: &WorldView,
    actions: &mut Vec<HudAction>,
) {
    match tab {
        InspectTab::Bills => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("生产任务单 / Bills & 预约等待")
                        .strong()
                        .size(12.0)
                        .color(AMBER_BRIGHT),
                );
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("itab_bills_scroll")
                .show(ui, |ui| {
                    if view.tasks.is_empty() {
                        ui.label(egui::RichText::new("当前无任务单").color(TEXT_MUTED));
                    } else {
                        for t in &view.tasks {
                            let kind_label = match t.kind {
                                TaskKind::ManualCheck { duration_ticks } => {
                                    format!("人工检查 {duration_ticks}t")
                                }
                                TaskKind::AutonomousSelfCheck {
                                    setup_ticks,
                                    auto_ticks,
                                } => format!("自检 {setup_ticks}+{auto_ticks}t"),
                                TaskKind::SampleProcess {
                                    sample_id,
                                    load_ticks,
                                    auto_ticks,
                                    unload_ticks,
                                    reagent_cost,
                                    ref followup,
                                    ..
                                } => {
                                    let pipe = if followup.is_some() { "→" } else { "" };
                                    if reagent_cost > 0 {
                                        format!("{sample_id}{pipe} {load_ticks}+{auto_ticks}+{unload_ticks}t · 试剂{reagent_cost}")
                                    } else {
                                        format!("{sample_id}{pipe} {load_ticks}+{auto_ticks}+{unload_ticks}t")
                                    }
                                }
                            };
                            let (status_label, col, can_cancel) = match t.status {
                                TaskStatus::Pending => ("待办排队", TEXT_MUTED, true),
                                TaskStatus::InProgress { worker_id, .. } => (
                                    if worker_id.0 > 1 {
                                        "W2执行中"
                                    } else {
                                        "人工执行"
                                    },
                                    if worker_id.0 > 1 {
                                        W2_CORAL
                                    } else {
                                        WORK_EMERALD
                                    },
                                    true,
                                ),
                                TaskStatus::AutonomousRunning { .. } => {
                                    ("自动运行", AUTO_CYAN, !t.cancel_requested)
                                }
                                TaskStatus::AwaitingUnload { .. } => {
                                    ("待卸载", AUTO_CYAN, !t.cancel_requested)
                                }
                                TaskStatus::Cancelling { .. } => ("安全归位", WARN_YELLOW, false),
                                TaskStatus::Completed { .. } => ("已完成", INFO_BLUE, false),
                                TaskStatus::Cancelled { .. } => ("已取消", DANGER_RED, false),
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} · {kind_label}", t.id))
                                        .monospace()
                                        .size(11.0),
                                );
                                ui.colored_label(col, status_label);
                                if can_cancel {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if theme::danger_button(ui, "取消").clicked() {
                                                actions.push(HudAction::CancelTask(t.id));
                                            }
                                        },
                                    );
                                }
                            });
                        }
                    }
                    if !view.task_blocks.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new("阻塞原因 / Backpressure & Shortage")
                                .strong()
                                .size(11.0)
                                .color(DANGER_RED),
                        );
                        for blk in &view.task_blocks {
                            let reason_str = match blk.reason {
                                TaskBlockReason::MissingReagent {
                                    required,
                                    reservable,
                                } => format!("缺料：需 {required} / 可约 {reservable}"),
                                TaskBlockReason::DownstreamStationBusy { station_id } => {
                                    format!("下游 {station_id} 忙占用，等待转移")
                                }
                                TaskBlockReason::StationOutputBlocked {
                                    station_id,
                                    blocking_sample,
                                } => format!(
                                    "{station_id} 输出位被 {blocking_sample} 滞留阻塞"
                                ),
                                TaskBlockReason::StationBusy { station_id } => {
                                    format!("{station_id} 正在执行中")
                                }
                                TaskBlockReason::SampleUnavailable { sample_id } => {
                                    format!("样本 {sample_id} 尚在占用或移动中")
                                }
                                TaskBlockReason::Unreachable => "目标交互格不可达".to_owned(),
                            };
                            ui.colored_label(
                                WARN_YELLOW,
                                format!("· {} -> {reason_str}", blk.task_id),
                            );
                        }
                    }
                    if !view.samples.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new("物理样本唯一去向 (ThingOwner)")
                                .strong()
                                .size(11.0)
                                .color(AUTO_CYAN),
                        );
                        for s in &view.samples {
                            let loc_str = match s.location {
                                SampleLocation::StorageSlot { slot_id } => {
                                    format!("在架 {slot_id}")
                                }
                                SampleLocation::CarriedBy { worker_id } => {
                                    format!("携行中 {worker_id}")
                                }
                                SampleLocation::InsideStation { station_id } => {
                                    format!("机内 {station_id}")
                                }
                                SampleLocation::StationOutput { station_id } => {
                                    format!("待取输出 {station_id}")
                                }
                            };
                            ui.label(
                                egui::RichText::new(format!("· {} {} -> {loc_str}", s.id, s.name))
                                    .size(10.5)
                                    .color(TEXT_PRIMARY),
                            );
                        }
                    }
                    if let Some(r) = &view.reagent {
                        ui.separator();
                        ui.colored_label(
                            OK_GREEN,
                            format!(
                                "试剂守恒 {} · 收{}=库{}+在途{}+耗{} (已约{})",
                                r.name,
                                r.total_received,
                                r.in_stock,
                                r.carried_unconsumed,
                                r.total_consumed,
                                r.reserved_in_stock
                            ),
                        );
                    }
                    if !view.wait_queue.is_empty() {
                        ui.separator();
                        for req in &view.wait_queue {
                            ui.colored_label(
                                WARN_YELLOW,
                                format!(
                                    "等候 FIFO: {} · {} 申请 {}",
                                    req.id, req.worker_id, req.task_id
                                ),
                            );
                        }
                    }
                });
        }
        InspectTab::History => {
            ui.label(
                egui::RichText::new("完成与取消历史")
                    .strong()
                    .size(12.0)
                    .color(AMBER_BRIGHT),
            );
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("itab_hist_scroll")
                .show(ui, |ui| {
                    if view.completions.is_empty() && view.cancellations.is_empty() {
                        ui.label(egui::RichText::new("尚无完工或取消记录").color(TEXT_MUTED));
                    } else {
                        for rec in view.completions.iter().rev() {
                            let auto_part = if rec.auto_ticks > 0 {
                                format!("+自{}", rec.auto_ticks)
                            } else {
                                String::new()
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "[完工] {} ({}) · 步{}+人{}{auto_part} · t=[{}, {})",
                                    rec.job_id,
                                    rec.worker_id,
                                    rec.walk_ticks,
                                    rec.duration_ticks,
                                    rec.start_tick,
                                    rec.completed_tick
                                ))
                                .monospace()
                                .size(11.0)
                                .color(OK_GREEN),
                            );
                        }
                        for cre in view.cancellations.iter().rev() {
                            let id_str = cre
                                .task_id
                                .map(|t| t.to_string())
                                .or_else(|| cre.job_id.map(|j| j.to_string()))
                                .unwrap_or_else(|| "-".to_owned());
                            ui.colored_label(
                                WARN_YELLOW,
                                format!("[取消] {id_str} 于 t={} 取消释放", cre.cancelled_tick),
                            );
                        }
                    }
                });
        }
        InspectTab::Logs => {
            ui.label(
                egui::RichText::new("内核确定性事件日志")
                    .strong()
                    .size(12.0)
                    .color(AMBER_BRIGHT),
            );
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("itab_logs_scroll")
                .show(ui, |ui| {
                    for entry in view.logs.iter().rev() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("[t={}]", entry.tick))
                                    .monospace()
                                    .size(10.5)
                                    .color(AMBER),
                            );
                            ui.label(
                                egui::RichText::new(&entry.message)
                                    .size(10.5)
                                    .color(TEXT_PRIMARY),
                            );
                        });
                    }
                });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gizmo_tile(
    ui: &mut egui::Ui,
    size: f32,
    icon: GizmoIcon,
    label: &str,
    hotkey_label: &str,
    top_right: Option<&str>,
    enabled: bool,
    tooltip: &str,
    hotkey: Key,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter_at(rect);

    let bg = if !enabled {
        GIZMO_DISABLED
    } else if resp.is_pointer_button_down_on() {
        AMBER_DARK_BG
    } else if resp.hovered() {
        GIZMO_HOVER
    } else {
        GIZMO_BG
    };
    let border = if !enabled {
        SLATE_BORDER
    } else if resp.hovered() {
        AMBER_BRIGHT
    } else {
        SLATE_BORDER_LIGHT
    };
    let icon_col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };

    painter.rect_filled(rect, Rounding::same(2.0), bg);
    painter.rect_stroke(rect, Rounding::same(2.0), Stroke::new(1.2_f32, border));

    let icon_area = Rect::from_min_max(
        rect.left_top() + Vec2::new(6.0_f32, 12.0_f32),
        Pos2::new(rect.right() - 6.0_f32, rect.bottom() - 20.0_f32),
    );
    draw_gizmo_icon(&painter, icon_area, icon, icon_col);

    // Top-left hotkey corner (`Command.cs:156`)
    painter.text(
        rect.left_top() + Vec2::new(4.0_f32, 2.0_f32),
        egui::Align2::LEFT_TOP,
        hotkey_label,
        FontId::monospace(9.5),
        if enabled {
            TEXT_MUTED
        } else {
            Color32::from_rgb(80, 90, 102)
        },
    );

    // Optional Top-right duration badge (`Command.cs:178`)
    if let Some(tr) = top_right {
        let tr_rect = Rect::from_min_max(
            Pos2::new(rect.right() - 34.0_f32, rect.top() + 2.0_f32),
            Pos2::new(rect.right() - 2.0_f32, rect.top() + 14.0_f32),
        );
        painter.rect_filled(tr_rect, Rounding::same(1.5), NAMEPLATE_BG);
        painter.text(
            tr_rect.center(),
            egui::Align2::CENTER_CENTER,
            tr,
            FontId::monospace(8.5),
            AMBER_BRIGHT,
        );
    }

    // Bottom translucent label banner (`TexUI.GrayTextBG`)
    let label_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0_f32, rect.bottom() - 18.0_f32),
        Pos2::new(rect.right() - 1.0_f32, rect.bottom() - 1.0_f32),
    );
    painter.rect_filled(
        label_rect,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: 2.0,
            se: 2.0,
        },
        NAMEPLATE_BG,
    );
    painter.text(
        label_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(if size < 66.0_f32 { 9.5 } else { 10.5 }),
        if enabled { TEXT_PRIMARY } else { TEXT_MUTED },
    );

    let key_triggered =
        enabled && !ui.ctx().wants_keyboard_input() && ui.ctx().input(|i| i.key_pressed(hotkey));

    let clicked = resp.clicked();
    resp.on_hover_text(tooltip);
    (enabled && clicked) || key_triggered
}

fn draw_time_speed_button(ui: &mut egui::Ui, label: &str, tooltip: &str, active: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(11.0)
            .strong()
            .color(if active { AMBER_BRIGHT } else { TEXT_PRIMARY }),
    )
    .fill(if active { AMBER_DARK_BG } else { GIZMO_BG })
    .stroke(Stroke::new(
        if active { 1.4_f32 } else { 1.0_f32 },
        if active { AMBER_BRIGHT } else { SLATE_BORDER },
    ))
    .min_size(Vec2::new(46.0_f32, 26.0_f32));
    ui.add(btn).on_hover_text(tooltip).clicked()
}
