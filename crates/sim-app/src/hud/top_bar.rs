use super::HudAction;
use super::presets::ScenarioPreset;
use super::widgets::track_rect;
use crate::art::{GizmoIcon, draw_gizmo_icon};
use crate::platform::can_quit_app;
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, DANGER_RED_BG, GIZMO_BG, GIZMO_DISABLED,
    GIZMO_HOVER, INFO_BLUE, OK_GREEN, OK_GREEN_BG, PAUSE_BORDER_RED, SLATE_BORDER, TEXT_MUTED,
    TEXT_PRIMARY, WARN_YELLOW,
};
use crate::tween::VisualStateTracker;
use eframe::egui::{self, Key, Margin, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{DispatchPolicy, TaskStatus, WorldView};

pub(super) fn render_pause_outline(ctx: &egui::Context, screen: Rect, paused: bool) {
    if !paused {
        return;
    }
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

#[allow(clippy::too_many_arguments)]
pub(super) fn render_top_bars(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<egui::Pos2>,
    view: &WorldView,
    visuals: &VisualStateTracker,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    has_snapshot: bool,
    now_secs: f64,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let top_left_area = egui::Area::new(egui::Id::new("hud_top_left"))
        .anchor(egui::Align2::LEFT_TOP, Vec2::new(12.0_f32, 10.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(10.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    render_top_telemetry_row(ui, view, preset, demo_script_enabled, actions);
                });
        });
    track_rect(
        screen,
        pointer,
        top_left_area.response.rect,
        pointer_over_hud,
    );

    render_system_toolbar(
        ctx,
        screen,
        pointer,
        has_snapshot,
        actions,
        pointer_over_hud,
    );
    render_toast_stack(ctx, visuals, now_secs);
}

fn render_preset_combo(
    ui: &mut egui::Ui,
    view: &WorldView,
    preset: ScenarioPreset,
    actions: &mut Vec<HudAction>,
) {
    egui::ComboBox::from_id_salt("preset_combo")
        .selected_text(
            egui::RichText::new(if preset == ScenarioPreset::FacilityMap {
                &view.scenario_title
            } else {
                preset.label()
            })
            .strong()
            .size(12.0)
            .color(AMBER_BRIGHT),
        )
        .width(152.0_f32)
        .show_ui(ui, |ui| {
            ui.label(
                egui::RichText::new("综合演示（旗舰）")
                    .size(10.5)
                    .strong()
                    .color(AUTO_CYAN),
            );
            for p in ScenarioPreset::FLAGSHIP {
                if ui.selectable_label(preset == p, p.label()).clicked() {
                    actions.push(HudAction::SelectPreset(p));
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new("阶段回归验证")
                    .size(10.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            for p in ScenarioPreset::STAGE_REGRESSION {
                if ui.selectable_label(preset == p, p.label()).clicked() {
                    actions.push(HudAction::SelectPreset(p));
                }
            }
        });
}

fn render_top_telemetry_row(
    ui: &mut egui::Ui,
    view: &WorldView,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    actions: &mut Vec<HudAction>,
) {
    ui.horizontal(|ui| {
        render_preset_combo(ui, view, preset, actions);
        ui.separator();
        if view.has_workflow {
            let active_cnt = view
                .tasks
                .iter()
                .filter(|t| {
                    !matches!(
                        t.status,
                        TaskStatus::Completed { .. }
                            | TaskStatus::Cancelled { .. }
                            | TaskStatus::Expired { .. }
                            | TaskStatus::Skipped
                    )
                })
                .count();
            ui.label(
                egui::RichText::new(format!("完工 {}", view.completed_count))
                    .size(11.5)
                    .strong()
                    .color(OK_GREEN),
            );
            ui.label(
                egui::RichText::new(format!("· 在途 {active_cnt}"))
                    .size(11.5)
                    .color(INFO_BLUE),
            );
            if !view.task_blocks.is_empty() {
                ui.label(
                    egui::RichText::new(format!("· 阻塞 {}", view.task_blocks.len()))
                        .size(11.5)
                        .strong()
                        .color(WARN_YELLOW),
                );
            }
        } else {
            ui.label(
                egui::RichText::new(format!("纯物理 · 事件 {}", view.physical_events.len()))
                    .size(11.5)
                    .strong()
                    .color(AUTO_CYAN),
            );
        }
        if matches!(
            preset,
            ScenarioPreset::S17Physical | ScenarioPreset::S20Facilities
        ) {
            let lbl = if demo_script_enabled {
                "脚本演示"
            } else {
                "手动操作"
            };
            if theme::seg_button(ui, lbl, !demo_script_enabled)
                .on_hover_text("切换：自动演示脚本 / 纯手动物理动作")
                .clicked()
            {
                actions.push(HudAction::ToggleDemoScript);
            }
        }
        let cost_milli = view.cost_summary.total_milli();
        if cost_milli > 0 {
            ui.label(
                egui::RichText::new(format!("· ¥{:.2}", cost_milli as f64 / 1000.0))
                    .size(11.5)
                    .color(AMBER_BRIGHT),
            );
        }
        if view.has_workflow && !matches!(view.dispatch_policy, DispatchPolicy::Utility) {
            let pol_lbl = match &view.dispatch_policy {
                DispatchPolicy::Utility => "效用优先",
                DispatchPolicy::Fifo => "先到先服务",
                DispatchPolicy::FixedOrder { .. } => "固定序列",
            };
            ui.label(
                egui::RichText::new(format!("· 策略:{pol_lbl}"))
                    .size(11.0)
                    .color(AUTO_CYAN),
            );
        }
    });
}

fn render_system_toolbar(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<egui::Pos2>,
    has_snapshot: bool,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let kb_free = !ctx.wants_keyboard_input();
    if kb_free && ctx.input(|i| i.key_pressed(Key::F5)) {
        actions.push(HudAction::QuickSaveSnapshot);
    }
    if kb_free && has_snapshot && ctx.input(|i| i.key_pressed(Key::F9)) {
        actions.push(HudAction::QuickLoadSnapshot);
    }
    if kb_free && ctx.input(|i| i.key_pressed(Key::R)) {
        actions.push(HudAction::ResetWorld);
    }

    let area = egui::Area::new(egui::Id::new("hud_top_right"))
        .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-12.0_f32, 10.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(8.0_f32, 5.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0_f32;
                        if sys_icon_button(
                            ui,
                            GizmoIcon::SaveSnapshot,
                            "存档",
                            Some("F5"),
                            true,
                            "保存当前完整状态快照（可恢复路径、自动读秒与库存）",
                        ) {
                            actions.push(HudAction::QuickSaveSnapshot);
                        }
                        if sys_icon_button(
                            ui,
                            GizmoIcon::LoadSnapshot,
                            "读档",
                            Some("F9"),
                            has_snapshot,
                            if has_snapshot {
                                "从最近一次保存的快照恢复并继续"
                            } else {
                                "尚未保存快照（请先点击「存档 [F5]」）"
                            },
                        ) {
                            actions.push(HudAction::QuickLoadSnapshot);
                        }
                        if sys_icon_button(
                            ui,
                            GizmoIcon::ResetScene,
                            "重置",
                            Some("R"),
                            true,
                            "清空当前运行并重置至预设初始状态",
                        ) {
                            actions.push(HudAction::ResetWorld);
                        }
                        if ui
                            .button("车间地图")
                            .on_hover_text("查看和编辑五区车间布局")
                            .clicked()
                        {
                            actions.push(HudAction::OpenFacilityMap);
                        }
                        if can_quit_app() && ui.small_button("退出").clicked() {
                            actions.push(HudAction::QuitApp);
                        }
                    });
                });
        });
    track_rect(screen, pointer, area.response.rect, pointer_over_hud);
}

fn sys_icon_button(
    ui: &mut egui::Ui,
    icon: GizmoIcon,
    label: &str,
    hotkey: Option<&str>,
    enabled: bool,
    tip: &str,
) -> bool {
    let w = if hotkey.is_some() { 68.0_f32 } else { 52.0_f32 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, 26.0_f32),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(rect);
    let bg = if !enabled {
        GIZMO_DISABLED
    } else if resp.hovered() {
        GIZMO_HOVER
    } else {
        GIZMO_BG
    };
    p.rect_filled(rect, Rounding::same(2.0), bg);
    p.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(
            1.0_f32,
            if enabled && resp.hovered() {
                AMBER_BRIGHT
            } else {
                SLATE_BORDER
            },
        ),
    );
    let fg = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::splat(18.0_f32));
    draw_gizmo_icon(&p, icon_rect, icon, fg);
    let txt = match hotkey {
        Some(k) => format!("{label} {k}"),
        None => label.to_owned(),
    };
    p.text(
        egui::Pos2::new(icon_rect.right() + 3.0_f32, rect.center().y),
        egui::Align2::LEFT_CENTER,
        txt,
        egui::FontId::proportional(10.5),
        fg,
    );
    resp.on_hover_text(tip).clicked() && enabled
}

fn render_toast_stack(ctx: &egui::Context, visuals: &VisualStateTracker, now_secs: f64) {
    if visuals.toasts.is_empty() {
        return;
    }
    let _toast_area = egui::Area::new(egui::Id::new("hud_messages"))
        .anchor(egui::Align2::LEFT_TOP, Vec2::new(12.0_f32, 52.0_f32))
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
                let (fg, bg, bd) = if toast.is_err {
                    (DANGER_RED, DANGER_RED_BG, DANGER_RED)
                } else {
                    (OK_GREEN, OK_GREEN_BG, OK_GREEN)
                };
                egui::Frame::none()
                    .fill(bg.gamma_multiply(fade * 0.92_f32))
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
}
