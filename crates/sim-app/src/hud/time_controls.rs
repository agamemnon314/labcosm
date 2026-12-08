use super::HudAction;
use super::widgets::track_rect;
use crate::art;
use crate::theme::{
    self, AMBER_BRIGHT, AMBER_DARK_BG, GIZMO_BG, OK_GREEN, SLATE_BORDER, TEXT_PRIMARY, WARN_YELLOW,
};
use eframe::egui::{self, Color32, Margin, Pos2, Rect, Rounding, Stroke, Vec2};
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
        pointer_over_hud,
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
    track_rect(screen, pointer, clock_area.response.rect, pointer_over_hud);

    if let Some(cell) = hover_cell {
        let _mouseover_area = egui::Area::new(egui::Id::new("hud_mouseover_readout"))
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
    }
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
