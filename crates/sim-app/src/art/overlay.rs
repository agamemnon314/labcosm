use crate::camera::CameraProjection;
use crate::theme::{
    AUTO_CYAN, DANGER_RED, NAMEPLATE_BG, OK_GREEN, SLATE_BORDER, SLATE_INPUT, WORK_EMERALD,
};
use crate::tween::{MoteKind, VisualStateTracker};
use eframe::egui::{self, Color32, FontId, Rect, Rounding, Stroke, Vec2};

pub(super) fn draw_world_fillable_bar(
    painter: &egui::Painter,
    rect: Rect,
    ratio: f32,
    fill_col: Color32,
    text: &str,
) {
    painter.rect_filled(rect, Rounding::same(2.0), NAMEPLATE_BG);
    let inner = rect.shrink(1.5_f32);
    painter.rect_filled(inner, Rounding::same(1.0), SLATE_INPUT);
    if ratio > 0.01_f32 {
        let fg = Rect::from_min_size(
            inner.min,
            Vec2::new((inner.width() * ratio).max(3.0_f32), inner.height()),
        );
        painter.rect_filled(fg, Rounding::same(1.0), fill_col.gamma_multiply(0.85_f32));
    }
    painter.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, SLATE_BORDER),
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(9.5),
        Color32::WHITE,
    );
}

pub(super) fn draw_motes(
    painter: &egui::Painter,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    now_secs: f64,
) {
    let cell = proj.cell_px;
    for m in &visuals.motes {
        let age = (now_secs - m.born_secs).max(0.0);
        let t = (age / m.ttl_secs).clamp(0.0, 1.0) as f32;
        let alpha = (1.0_f32 - t).clamp(0.0_f32, 1.0_f32);
        let p = proj.world_to_screen(m.pos);
        match &m.kind {
            MoteKind::WorkSpark => {
                painter.circle_filled(
                    p,
                    2.5_f32 * alpha + 1.0_f32,
                    WORK_EMERALD.gamma_multiply(alpha),
                );
            }
            MoteKind::AutoTelemetry => {
                let r = 3.2_f32 * (0.6_f32 + 0.4_f32 * alpha);
                painter.circle_filled(p, r + 2.5_f32, AUTO_CYAN.gamma_multiply(alpha * 0.25_f32));
                painter.circle_filled(p, r, AUTO_CYAN.gamma_multiply(alpha * 0.9_f32));
            }
            MoteKind::AutoTakeoverRing => {
                let r = cell * (0.28_f32 + 0.55_f32 * t);
                painter.circle_stroke(p, r, Stroke::new(2.2_f32, AUTO_CYAN.gamma_multiply(alpha)));
            }
            MoteKind::TaskCancelRipple => {
                let r = cell * (0.25_f32 + 0.50_f32 * t);
                painter.circle_stroke(p, r, Stroke::new(2.2_f32, DANGER_RED.gamma_multiply(alpha)));
            }
            MoteKind::TaskCompleteBadge { text } => {
                let pill = Rect::from_center_size(p, Vec2::new(56.0_f32, 16.0_f32));
                painter.rect_filled(
                    pill,
                    Rounding::same(3.0),
                    Color32::from_rgba_unmultiplied(16, 48, 32, (220.0_f32 * alpha) as u8),
                );
                painter.rect_stroke(
                    pill,
                    Rounding::same(3.0),
                    Stroke::new(1.0_f32, OK_GREEN.gamma_multiply(alpha)),
                );
                painter.text(
                    pill.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(10.0),
                    OK_GREEN.gamma_multiply(alpha),
                );
            }
        }
    }
}

/// RimWorld `SelectionDrawer` 4-corner L-brackets with click jump (`SelJumpDuration`) & pulse.
pub fn draw_selection_brackets(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    jump_factor: f32,
    now_secs: f64,
) {
    let pulse = ((now_secs * 4.2).sin() as f32) * 1.5_f32;
    let expand = jump_factor * 9.0_f32 + pulse;
    let r = rect.expand(expand);
    let arm = (r.width().min(r.height()) * 0.24_f32).clamp(6.0_f32, 15.0_f32);

    let shadow = Stroke::new(3.6_f32, Color32::from_rgba_unmultiplied(8, 12, 18, 155));
    let stroke = Stroke::new(2.2_f32, color);

    let corners = [
        (r.left_top(), Vec2::new(arm, 0.0), Vec2::new(0.0, arm)),
        (r.right_top(), Vec2::new(-arm, 0.0), Vec2::new(0.0, arm)),
        (r.left_bottom(), Vec2::new(arm, 0.0), Vec2::new(0.0, -arm)),
        (r.right_bottom(), Vec2::new(-arm, 0.0), Vec2::new(0.0, -arm)),
    ];
    for (c, dx, dy) in corners {
        painter.line_segment([c, c + dx], shadow);
        painter.line_segment([c, c + dy], shadow);
        painter.line_segment([c, c + dx], stroke);
        painter.line_segment([c, c + dy], stroke);
    }
}
