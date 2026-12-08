use super::HudAction;
use super::presets::ScenarioPreset;
use super::widgets::track_rect;
use crate::platform::can_quit_app;
use crate::theme::{
    self, AMBER_BRIGHT, DANGER_RED, DANGER_RED_BG, INFO_BLUE, OK_GREEN, OK_GREEN_BG,
    PAUSE_BORDER_RED, TEXT_MUTED, WARN_YELLOW,
};
use crate::tween::VisualStateTracker;
use eframe::egui::{self, Margin, Rect, Rounding, Stroke, Vec2};
use sim_core::{TaskStatus, WorldView};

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
                    render_top_telemetry_row(ui, view, preset, actions);
                });
        });
    track_rect(
        screen,
        pointer,
        top_left_area.response.rect,
        pointer_over_hud,
    );

    render_toast_stack(ctx, visuals, now_secs);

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
        track_rect(screen, pointer, quit_area.response.rect, pointer_over_hud);
    }
}

fn render_top_telemetry_row(
    ui: &mut egui::Ui,
    view: &WorldView,
    preset: ScenarioPreset,
    actions: &mut Vec<HudAction>,
) {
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
}

fn render_toast_stack(ctx: &egui::Context, visuals: &VisualStateTracker, now_secs: f64) {
    if visuals.toasts.is_empty() {
        return;
    }
    let _toast_area = egui::Area::new(egui::Id::new("hud_messages"))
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
}
