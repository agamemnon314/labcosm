use super::HudAction;
use super::widgets::track_rect;
use crate::art;
use crate::theme::{
    self, AMBER_BRIGHT, AMBER_DARK_BG, GIZMO_BG, OK_GREEN, SLATE_BORDER, TEXT_PRIMARY, WARN_YELLOW,
};
use eframe::egui::{self, Color32, Key, Margin, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{GridPos, WorldView};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_time_controls(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    view: &WorldView,
    speed_multiplier: u32,
    hover_cell: Option<GridPos>,
    zoom: f32,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let kb_free = !ctx.wants_keyboard_input();
    if kb_free && ctx.input(|i| i.key_pressed(Key::Period)) {
        actions.push(HudAction::StepOne);
    }
    if kb_free && ctx.input(|i| i.key_pressed(Key::CloseBracket)) {
        actions.push(HudAction::StepFive);
    }

    let deck_area = egui::Area::new(egui::Id::new("hud_time_deck"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0_f32, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(9.0_f32, 6.0_f32))
                .show(ui, |ui| {
                    render_time_deck_inner(ui, view, speed_multiplier, zoom, actions);
                });
        });
    track_rect(screen, pointer, deck_area.response.rect, pointer_over_hud);

    if let Some(cell) = hover_cell {
        let _mouseover_area = egui::Area::new(egui::Id::new("hud_mouseover_readout"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0_f32, -82.0_f32))
            .order(egui::Order::Middle)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(12, 16, 22, 206))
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
    }
}

fn render_time_deck_inner(
    ui: &mut egui::Ui,
    view: &WorldView,
    speed_multiplier: u32,
    zoom: f32,
    actions: &mut Vec<HudAction>,
) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let (status_txt, status_col) = if view.paused {
                ("已暂停", WARN_YELLOW)
            } else {
                ("运行中", OK_GREEN)
            };
            ui.label(
                egui::RichText::new(status_txt)
                    .size(11.0)
                    .strong()
                    .color(status_col),
            );
            ui.label(
                egui::RichText::new(format!("t = {}", view.now_tick))
                    .monospace()
                    .strong()
                    .size(12.5)
                    .color(AMBER_BRIGHT),
            );
            if ui
                .small_button("+1")
                .on_hover_text("暂停并单步推进 +1 tick [.]")
                .clicked()
            {
                actions.push(HudAction::StepOne);
            }
            if ui
                .small_button("+5")
                .on_hover_text("暂停并连推 +5 tick []]")
                .clicked()
            {
                actions.push(HudAction::StepFive);
            }
            if ui
                .small_button(format!("{:.0}%", zoom * 100.0_f32))
                .on_hover_text("重置镜头视角与缩放 [Home]\n滚轮缩放 · 右键/WASD 平移")
                .clicked()
            {
                actions.push(HudAction::ResetCamera);
            }
        });
        ui.add_space(2.0_f32);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0_f32;
            if draw_time_speed_button(ui, "暂停", "暂停 / 继续 [Space]", view.paused) {
                actions.push(HudAction::TogglePause);
            }
            for (mult, glyphs, tip) in [
                (1u32, "1x", "常速 (1 tick/s)"),
                (2u32, "2x", "二倍速 (2 ticks/s)"),
                (5u32, "5x", "五倍速 (5 ticks/s)"),
            ] {
                let active = !view.paused && speed_multiplier == mult;
                if draw_time_speed_button(ui, glyphs, tip, active) {
                    actions.push(HudAction::SetSpeed(mult));
                }
            }
        });
    });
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
    .min_size(Vec2::new(58.0_f32, 24.0_f32));
    ui.add(btn).on_hover_text(tooltip).clicked()
}
