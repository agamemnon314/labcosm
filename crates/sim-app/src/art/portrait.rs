use super::palette::palette_for;
use crate::theme::{AUTO_CYAN, INFO_BLUE, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::WorkerId;

/// Renders a stylized researcher portrait bust inside `ColonistBar` or `InspectPane`.
pub fn draw_researcher_portrait(
    painter: &egui::Painter,
    rect: Rect,
    worker_id: WorkerId,
    is_working: bool,
) {
    let pal = palette_for(worker_id);
    let outline = Color32::from_rgb(20, 26, 34);
    let s = (rect.width().min(rect.height()) / 44.0_f32).clamp(0.55_f32, 1.5_f32);
    let c = rect.center() + Vec2::new(0.0_f32, 2.0_f32 * s);

    let torso = Rect::from_center_size(
        Pos2::new(c.x, c.y + 11.5_f32 * s),
        Vec2::new(28.0_f32 * s, 16.0_f32 * s),
    );
    painter.rect_filled(torso, Rounding::same(8.0_f32 * s), pal.coat);
    painter.rect_stroke(
        torso,
        Rounding::same(8.0_f32 * s),
        Stroke::new(1.3_f32, outline),
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(torso.left() + 3.0_f32 * s, torso.top() + 1.0_f32 * s),
            Pos2::new(torso.right() - 3.0_f32 * s, torso.top() + 6.5_f32 * s),
        ),
        Rounding::same(3.0_f32 * s),
        pal.trim,
    );

    let head_c = Pos2::new(c.x, c.y - 3.5_f32 * s);
    let hr = 9.5_f32 * s;
    painter.circle_filled(head_c, hr, pal.skin);
    painter.circle_stroke(head_c, hr, Stroke::new(1.3_f32, outline));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(head_c.x - hr * 0.96_f32, head_c.y - hr * 1.04_f32),
            Pos2::new(head_c.x + hr * 0.96_f32, head_c.y - hr * 0.12_f32),
        ),
        Rounding::same(5.0_f32 * s),
        pal.hair,
    );
    let eye = Color32::from_rgb(24, 30, 38);
    painter.circle_filled(
        Pos2::new(head_c.x - 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    painter.circle_filled(
        Pos2::new(head_c.x + 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    if is_working {
        painter.circle_filled(
            Pos2::new(c.x + 11.0_f32 * s, c.y + 6.0_f32 * s),
            3.0_f32 * s,
            WORK_EMERALD,
        );
    }
}

/// Renders a miniature diagnostic analyzer icon for the top bar & InspectPane.
pub fn draw_station_portrait(
    painter: &egui::Painter,
    rect: Rect,
    auto_running: bool,
    occupied: bool,
) {
    let accent = if auto_running {
        AUTO_CYAN
    } else if occupied {
        WORK_EMERALD
    } else {
        INFO_BLUE
    };
    let box_r = rect.shrink(rect.width() * 0.14_f32);
    painter.rect_filled(box_r, Rounding::same(4.0), Color32::from_rgb(38, 50, 64));
    painter.rect_stroke(box_r, Rounding::same(4.0), Stroke::new(1.4_f32, accent));

    let scr = Rect::from_min_max(
        Pos2::new(
            box_r.left() + box_r.width() * 0.44_f32,
            box_r.top() + 5.0_f32,
        ),
        Pos2::new(box_r.right() - 4.0_f32, box_r.bottom() - 6.0_f32),
    );
    painter.rect_filled(scr, Rounding::same(2.0), Color32::from_rgb(10, 20, 30));
    painter.line_segment(
        [
            Pos2::new(scr.left() + 2.0_f32, scr.center().y),
            Pos2::new(scr.center().x - 1.0_f32, scr.top() + 4.0_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.line_segment(
        [
            Pos2::new(scr.center().x - 1.0_f32, scr.top() + 4.0_f32),
            Pos2::new(scr.right() - 2.0_f32, scr.bottom() - 4.0_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.circle_filled(
        Pos2::new(box_r.left() + box_r.width() * 0.24_f32, box_r.center().y),
        4.5_f32,
        accent.gamma_multiply(0.85_f32),
    );
}
