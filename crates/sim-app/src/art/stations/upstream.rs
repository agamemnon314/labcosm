use super::common::StationDrawCtx;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) fn draw_bioreactor(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let vessel_rect = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.08_f32,
            deck.top() + deck.height() * 0.14_f32,
        ),
        Pos2::new(
            deck.left() + deck.width() * 0.56_f32,
            deck.bottom() - deck.height() * 0.12_f32,
        ),
    );
    painter.rect_filled(
        vessel_rect,
        Rounding::same(10.0),
        Color32::from_rgb(24, 38, 46),
    );
    painter.rect_stroke(
        vessel_rect,
        Rounding::same(10.0),
        Stroke::new(1.5_f32, st.accent.gamma_multiply(0.9_f32)),
    );
    for port_frac in [0.30_f32, 0.50_f32, 0.70_f32] {
        let px = vessel_rect.left() + vessel_rect.width() * port_frac;
        painter.line_segment(
            [
                Pos2::new(px, vessel_rect.top() - 4.0),
                Pos2::new(px, vessel_rect.top() + 2.0),
            ],
            Stroke::new(2.0_f32, Color32::from_rgb(148, 163, 184)),
        );
    }

    let sight = vessel_rect.shrink2(Vec2::new(
        vessel_rect.width() * 0.18_f32,
        vessel_rect.height() * 0.14_f32,
    ));
    painter.rect_filled(sight, Rounding::same(6.0), Color32::from_rgb(12, 26, 32));
    let broth = Rect::from_min_max(
        Pos2::new(sight.left() + 1.5, sight.top() + sight.height() * 0.34_f32),
        Pos2::new(sight.right() - 1.5, sight.bottom() - 1.5),
    );
    let broth_col = if st.is_running() {
        Color32::from_rgba_unmultiplied(16, 185, 129, 145)
    } else {
        Color32::from_rgba_unmultiplied(56, 189, 248, 80)
    };
    painter.rect_filled(broth, Rounding::same(4.0), broth_col);

    let shaft_x = sight.center().x;
    painter.line_segment(
        [
            Pos2::new(shaft_x, vessel_rect.top() + 2.0),
            Pos2::new(shaft_x, sight.bottom() - 3.0),
        ],
        Stroke::new(1.5_f32, Color32::from_rgb(203, 213, 225)),
    );
    let speed = if st.auto.is_some() || st.batch_running {
        5.5
    } else if st.human_active_worker.is_some() {
        2.8
    } else {
        0.0
    };
    let ang = (now_secs * speed) as f32;
    let span = sight.width() * 0.36_f32 * (0.35_f32 + 0.65_f32 * ang.cos().abs());
    for y_frac in [0.58_f32, 0.78_f32] {
        let iy = sight.top() + sight.height() * y_frac;
        painter.line_segment(
            [Pos2::new(shaft_x - span, iy), Pos2::new(shaft_x + span, iy)],
            Stroke::new(2.2_f32, Color32::from_rgb(226, 232, 240)),
        );
    }
    if st.is_running() {
        for b_idx in 0..3 {
            let phase = ((now_secs * 1.4 + b_idx as f64 * 0.33) as f32).fract();
            let bx = broth.left() + broth.width() * (0.25_f32 + b_idx as f32 * 0.25_f32);
            let by = broth.bottom() - 3.0 - phase * (broth.height() - 6.0);
            painter.circle_filled(Pos2::new(bx, by), 1.8_f32, Color32::from_rgb(167, 243, 208));
        }
    }

    draw_do_ph_monitor(painter, deck, st, now_secs);
}

fn draw_do_ph_monitor(painter: &egui::Painter, deck: Rect, st: &StationDrawCtx<'_>, now_secs: f64) {
    let scr = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.62_f32,
            deck.top() + deck.height() * 0.16_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - deck.height() * 0.16_f32,
        ),
    );
    painter.rect_filled(scr, Rounding::same(4.0), Color32::from_rgb(10, 20, 30));
    painter.rect_stroke(
        scr,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, st.accent.gamma_multiply(0.8_f32)),
    );
    let inner = scr.shrink(3.5_f32);
    let steps = 14usize;
    let speed = if st.is_running() { 5.2 } else { 1.4 };
    let amp = if st.is_running() {
        inner.height() * 0.22_f32
    } else {
        inner.height() * 0.07_f32
    };
    let mut pts_do = Vec::with_capacity(steps);
    let mut pts_ph = Vec::with_capacity(steps);
    for i in 0..steps {
        let u = i as f32 / (steps - 1) as f32;
        let x = inner.left() + u * inner.width();
        let y1 = inner.center().y - inner.height() * 0.14_f32
            + (u * 8.0_f32 - (now_secs * speed) as f32).sin() * amp;
        let y2 = inner.center().y
            + inner.height() * 0.16_f32
            + (u * 5.0_f32 - (now_secs * 2.1) as f32).cos() * (amp * 0.5_f32);
        pts_do.push(Pos2::new(x, y1));
        pts_ph.push(Pos2::new(x, y2));
    }
    for pair in pts_do.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.5_f32, WORK_EMERALD));
    }
    for pair in pts_ph.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.2_f32, AUTO_CYAN));
    }
}

pub(super) fn draw_biosafety_cabinet(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let bay = deck.shrink2(Vec2::new(deck.width() * 0.08_f32, deck.height() * 0.14_f32));
    painter.rect_filled(bay, Rounding::same(3.0), Color32::from_rgb(18, 36, 48));
    painter.rect_stroke(
        bay,
        Rounding::same(3.0),
        Stroke::new(1.2_f32, AUTO_CYAN.gamma_multiply(0.7_f32)),
    );

    let glow = if st.is_running() {
        0.75_f32 + 0.25_f32 * ((now_secs * 4.0).sin() as f32)
    } else {
        0.35_f32
    };
    painter.line_segment(
        [
            Pos2::new(bay.left() + 3.0, bay.top() + 3.5),
            Pos2::new(bay.right() - 3.0, bay.top() + 3.5),
        ],
        Stroke::new(2.2_f32, AUTO_CYAN.gamma_multiply(glow)),
    );

    for i in 0..5 {
        let lx = bay.left() + 5.0 + i as f32 * ((bay.width() - 10.0) / 5.0);
        painter.line_segment(
            [
                Pos2::new(lx, bay.top() + 7.0),
                Pos2::new(lx + 4.0, bay.bottom() - 4.0),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(186, 230, 253, 55)),
        );
    }

    for frac in [0.32_f32, 0.68_f32] {
        let p = Pos2::new(bay.left() + bay.width() * frac, bay.bottom() - 5.0_f32);
        painter.circle_filled(p, 4.0_f32, Color32::from_rgb(28, 46, 62));
        painter.circle_stroke(
            p,
            4.0_f32,
            Stroke::new(1.0_f32, Color32::from_rgb(125, 211, 252)),
        );
    }
}

pub(super) fn draw_mixer_bench(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let pad = Rect::from_center_size(
        Pos2::new(deck.left() + deck.width() * 0.34_f32, deck.center().y),
        Vec2::new(deck.width() * 0.44_f32, deck.height() * 0.68_f32),
    );
    painter.rect_filled(pad, Rounding::same(4.0), Color32::from_rgb(24, 34, 44));
    let flask_c = pad.center();
    let r = (pad.width().min(pad.height()) * 0.36_f32).max(6.0_f32);
    painter.circle_filled(
        flask_c,
        r,
        Color32::from_rgba_unmultiplied(16, 185, 129, 130),
    );
    painter.circle_stroke(
        flask_c,
        r,
        Stroke::new(1.3_f32, Color32::from_rgb(226, 232, 240)),
    );

    let bar_ang = if st.is_running() {
        (now_secs * 9.0) as f32
    } else {
        0.3_f32
    };
    let d = Vec2::new(bar_ang.cos(), bar_ang.sin()) * (r * 0.55_f32);
    painter.line_segment(
        [flask_c - d, flask_c + d],
        Stroke::new(2.2_f32, AMBER_BRIGHT),
    );

    let panel = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.64_f32,
            deck.top() + deck.height() * 0.18_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - deck.height() * 0.18_f32,
        ),
    );
    painter.rect_filled(panel, Rounding::same(3.0), Color32::from_rgb(14, 24, 34));
    for idx in 0..2 {
        let py = panel.top() + panel.height() * (0.34_f32 + idx as f32 * 0.34_f32);
        painter.circle_filled(
            Pos2::new(panel.center().x, py),
            (panel.width() * 0.24_f32).max(2.5_f32),
            if st.is_running() {
                WORK_EMERALD
            } else {
                AUTO_CYAN
            },
        );
    }
}
