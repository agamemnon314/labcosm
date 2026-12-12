use super::palette::{WARN_YELLOW_BG_SOLID, WorkerPalette};
use crate::theme::{AUTO_CYAN, DANGER_RED, OK_GREEN, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD};
use crate::tween::Rot4;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{CleanroomGown, WorkerView, WorldView};

const GOWN_PILL_BG: Color32 = Color32::from_rgb(16, 46, 62);
const REST_PILL_BG: Color32 = WARN_YELLOW_BG_SOLID;

pub(super) fn effective_gown_palette(worker: &WorkerView, base: WorkerPalette) -> WorkerPalette {
    match worker.gown {
        CleanroomGown::LabCoat => base,
        CleanroomGown::CleanSuitC => WorkerPalette {
            coat: Color32::from_rgb(208, 232, 248),
            trim: Color32::from_rgb(52, 136, 184),
            ..base
        },
        CleanroomGown::SterileSuitB => WorkerPalette {
            coat: Color32::from_rgb(232, 248, 252),
            trim: Color32::from_rgb(16, 174, 196),
            ..base
        },
    }
}

pub(super) fn draw_gown_head_hood_and_visor(
    painter: &egui::Painter,
    head_center: Pos2,
    head_r: f32,
    scale: f32,
    worker: &WorkerView,
    facing: Rot4,
) {
    if worker.gown == CleanroomGown::LabCoat {
        return;
    }
    let is_grade_b = worker.gown == CleanroomGown::SterileSuitB;
    let hood_col = if is_grade_b {
        Color32::from_rgb(224, 245, 252)
    } else {
        Color32::from_rgb(186, 222, 244)
    };
    let visor_col = if is_grade_b {
        AUTO_CYAN
    } else {
        Color32::from_rgb(94, 184, 226)
    };

    let crown_rect = Rect::from_min_max(
        Pos2::new(
            head_center.x - head_r * 0.98_f32,
            head_center.y - head_r * 1.04_f32,
        ),
        Pos2::new(
            head_center.x + head_r * 0.98_f32,
            head_center.y - head_r * 0.14_f32,
        ),
    );
    painter.rect_filled(crown_rect, Rounding::same(6.0_f32 * scale), hood_col);
    painter.line_segment(
        [
            Pos2::new(crown_rect.left() + 2.0_f32 * scale, crown_rect.bottom()),
            Pos2::new(crown_rect.right() - 2.0_f32 * scale, crown_rect.bottom()),
        ],
        Stroke::new(1.5_f32 * scale, visor_col),
    );

    if matches!(facing, Rot4::South | Rot4::East | Rot4::West) {
        let visor_rect = Rect::from_center_size(
            Pos2::new(head_center.x, head_center.y + 1.6_f32 * scale),
            Vec2::new(12.2_f32 * scale, 4.6_f32 * scale),
        );
        painter.rect_filled(
            visor_rect,
            Rounding::same(1.8_f32 * scale),
            Color32::from_rgba_unmultiplied(36, 178, 214, 58),
        );
        painter.rect_stroke(visor_rect, 1.8_f32 * scale, Stroke::new(1.2_f32, visor_col));
    }
    if is_grade_b && facing != Rot4::North {
        let mouth_mask = Rect::from_center_size(
            Pos2::new(head_center.x, head_center.y + 6.4_f32 * scale),
            Vec2::new(8.5_f32 * scale, 4.2_f32 * scale),
        );
        painter.rect_filled(mouth_mask, Rounding::same(2.0_f32 * scale), hood_col);
    }
}

pub(super) fn draw_pawn_ergo_status_pill(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    worker: &WorkerView,
    now_secs: f64,
) {
    let text_and_colors = if worker.gowning_ticks_left > 0 {
        Some((
            format!("更衣 {}t", worker.gowning_ticks_left),
            GOWN_PILL_BG,
            AUTO_CYAN,
        ))
    } else if worker.recovering_fatigue {
        Some((
            format!("休整 {}%", worker.fatigue_permille / 10),
            REST_PILL_BG,
            WARN_YELLOW,
        ))
    } else {
        None
    };
    let Some((label, bg, border)) = text_and_colors else {
        return;
    };
    let bob = ((now_secs * 3.5).sin() as f32 * 0.5_f32 + 0.5_f32) * 1.4_f32;
    let pill_rect = Rect::from_center_size(
        Pos2::new(pos.x, pos.y - 25.5_f32 * scale - bob),
        Vec2::new(52.0_f32 * scale.max(0.85_f32), 13.5_f32),
    );
    painter.rect_filled(pill_rect, Rounding::same(3.0), bg);
    painter.rect_stroke(pill_rect, Rounding::same(3.0), Stroke::new(1.0_f32, border));
    painter.text(
        pill_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(8.8),
        TEXT_PRIMARY,
    );
}

pub(super) fn draw_nameplate_fatigue_and_gown_badge(
    painter: &egui::Painter,
    label_rect: Rect,
    worker: &WorkerView,
) {
    if !worker.has_ergonomics && worker.gown.is_default() {
        return;
    }
    if worker.has_ergonomics {
        let ratio = (f32::from(worker.fatigue_permille) / 1000.0_f32).clamp(0.0_f32, 1.0_f32);
        let bar_bg = Rect::from_min_max(
            Pos2::new(label_rect.left() + 2.0_f32, label_rect.top() - 3.5_f32),
            Pos2::new(label_rect.right() - 2.0_f32, label_rect.top() - 1.0_f32),
        );
        painter.rect_filled(bar_bg, 1.0, Color32::from_rgb(20, 26, 34));
        let fill_col = fatigue_bar_color(worker);
        let fill_w = (bar_bg.width() * ratio).max(if ratio > 0.0 { 2.0_f32 } else { 0.0 });
        if fill_w > 0.0 {
            let fill_rect = Rect::from_min_size(bar_bg.min, Vec2::new(fill_w, bar_bg.height()));
            painter.rect_filled(fill_rect, 1.0, fill_col);
        }
    }
}

pub(crate) fn fatigue_bar_color(worker: &WorkerView) -> Color32 {
    if worker.recovering_fatigue || worker.fatigue_permille >= 750 {
        Color32::from_rgb(236, 98, 86)
    } else if worker.fatigue_permille >= 450 {
        WARN_YELLOW
    } else {
        WORK_EMERALD
    }
}

pub(super) fn draw_worker_training_badge(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    view: &WorldView,
    worker: &WorkerView,
) {
    let badge = if worker.cur_toil_kind.as_deref() == Some("maintain_equipment") {
        Some(("维修中", WARN_YELLOW, Color32::from_rgb(60, 44, 14)))
    } else if worker
        .training
        .credentials
        .iter()
        .any(|c| c.expires_at.is_some_and(|exp| view.now_tick >= exp))
    {
        Some(("证过期", DANGER_RED, Color32::from_rgb(68, 22, 26)))
    } else if worker.training.courses.iter().any(|c| c.assessed.is_none()) {
        Some(("待考核", WARN_YELLOW, Color32::from_rgb(58, 44, 16)))
    } else if !worker.training.credentials.is_empty() {
        Some(("持证", OK_GREEN, Color32::from_rgb(18, 48, 32)))
    } else {
        None
    };
    let Some((label, border, bg)) = badge else {
        return;
    };
    let r = Rect::from_center_size(
        Pos2::new(pos.x - 16.0_f32 * scale, pos.y - 16.0_f32 * scale),
        Vec2::new(34.0_f32 * scale.max(0.85_f32), 12.5_f32),
    );
    painter.rect_filled(r, Rounding::same(2.5_f32), bg);
    painter.rect_stroke(r, Rounding::same(2.5_f32), Stroke::new(1.0_f32, border));
    painter.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(8.0_f32),
        border,
    );
}
