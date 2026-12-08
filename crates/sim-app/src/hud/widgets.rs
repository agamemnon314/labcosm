use crate::theme::{SLATE_BORDER, SLATE_INPUT, TEXT_PRIMARY};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};

pub(super) fn track_rect(screen: Rect, pointer: Option<Pos2>, rect: Rect, any_hit: &mut bool) {
    let _ = screen;
    if let Some(p) = pointer
        && rect.contains(p)
    {
        *any_hit = true;
    }
}

pub(super) fn draw_panel_fillable_bar(
    ui: &mut egui::Ui,
    ratio: f32,
    fill_col: Color32,
    text: &str,
) {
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
