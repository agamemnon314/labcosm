use super::common::StationDrawCtx;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) fn draw_centrifuge(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let rotor_c = Pos2::new(deck.left() + deck.width() * 0.42_f32, deck.center().y);
    let rotor_r = (deck.width() * 0.32_f32)
        .min(deck.height() * 0.38_f32)
        .max(8.0_f32);
    painter.circle_filled(rotor_c, rotor_r, Color32::from_rgb(16, 24, 36));
    painter.circle_stroke(
        rotor_c,
        rotor_r,
        Stroke::new(1.5_f32, st.accent.gamma_multiply(0.9_f32)),
    );

    let spin = if st.auto.is_some() || st.batch_running {
        (now_secs * 7.5) as f32
    } else if st.human_active_worker.is_some() {
        (now_secs * 2.4) as f32
    } else {
        0.0_f32
    };
    for i in 0..6 {
        let ang = spin + i as f32 * (std::f32::consts::TAU / 6.0_f32);
        let dir = Vec2::new(ang.cos(), ang.sin());
        let p = rotor_c + dir * (rotor_r * 0.62_f32);
        painter.line_segment(
            [rotor_c, p],
            Stroke::new(1.1_f32, Color32::from_rgb(120, 140, 160)),
        );
        let bucket_col = if i % 2 == 0 { AUTO_CYAN } else { AMBER_BRIGHT };
        painter.circle_filled(p, (rotor_r * 0.17_f32).max(2.0_f32), bucket_col);
    }
    painter.circle_filled(
        rotor_c,
        (rotor_r * 0.20_f32).max(2.5_f32),
        Color32::from_rgb(76, 92, 110),
    );

    let readout = Rect::from_min_max(
        Pos2::new(
            deck.right() - deck.width() * 0.24_f32,
            deck.top() + deck.height() * 0.18_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - deck.height() * 0.18_f32,
        ),
    );
    painter.rect_filled(readout, Rounding::same(2.5), Color32::from_rgb(10, 18, 28));
    let latch_col = if st.is_running() {
        DANGER_RED
    } else {
        WORK_EMERALD
    };
    painter.circle_filled(
        Pos2::new(readout.center().x, readout.top() + 5.0_f32),
        2.5_f32,
        latch_col,
    );
    for bar_i in 0..3 {
        let y = readout.bottom() - 5.0 - bar_i as f32 * 4.0;
        let active_bar = st.is_running() || bar_i == 0;
        painter.line_segment(
            [
                Pos2::new(readout.left() + 3.0, y),
                Pos2::new(readout.right() - 3.0, y),
            ],
            Stroke::new(
                1.6_f32,
                if active_bar {
                    AUTO_CYAN
                } else {
                    Color32::from_rgb(48, 60, 74)
                },
            ),
        );
    }
}

pub(super) fn draw_chromatography_skid(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let col_r = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.07_f32,
            deck.top() + deck.height() * 0.12_f32,
        ),
        Pos2::new(
            deck.left() + deck.width() * 0.22_f32,
            deck.bottom() - deck.height() * 0.12_f32,
        ),
    );
    painter.rect_filled(col_r, Rounding::same(3.0), Color32::from_rgb(208, 228, 240));
    painter.rect_stroke(
        col_r,
        Rounding::same(3.0),
        Stroke::new(1.3_f32, Color32::from_rgb(71, 85, 105)),
    );
    let resin = col_r.shrink2(Vec2::new(2.0_f32, col_r.height() * 0.15_f32));
    painter.rect_filled(resin, Rounding::same(2.0), Color32::from_rgb(148, 194, 212));
    if st.is_running() {
        let band_t = ((now_secs * 0.65) as f32).fract();
        let band_y = resin.top() + band_t * (resin.height() - 4.0);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(resin.left(), band_y),
                Vec2::new(resin.width(), 4.5_f32),
            ),
            Rounding::same(1.5),
            AMBER_BRIGHT,
        );
    }

    let mid_x = deck.left() + deck.width() * 0.36_f32;
    for row in [0.34_f32, 0.68_f32] {
        let p = Pos2::new(mid_x, deck.top() + deck.height() * row);
        painter.circle_filled(
            p,
            (deck.height() * 0.13_f32).max(4.5_f32),
            Color32::from_rgb(28, 40, 52),
        );
        painter.circle_stroke(
            p,
            (deck.height() * 0.13_f32).max(4.5_f32),
            Stroke::new(1.2_f32, AUTO_CYAN),
        );
    }
    painter.line_segment(
        [col_r.right_center(), Pos2::new(mid_x, deck.center().y)],
        Stroke::new(1.4_f32, Color32::from_rgb(186, 230, 253)),
    );

    draw_uv_peak_screen(painter, deck, st, now_secs);
}

fn draw_uv_peak_screen(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let scr = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.50_f32,
            deck.top() + st.cell * 0.09_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - st.cell * 0.10_f32,
        ),
    );
    painter.rect_filled(scr, Rounding::same(3.0), Color32::from_rgb(10, 20, 30));
    painter.rect_stroke(
        scr,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, st.accent.gamma_multiply(0.85_f32)),
    );

    let inner = scr.shrink(3.5_f32);
    let steps = 16usize;
    let peak_shift = if st.is_running() {
        (((now_secs * 0.5).sin() as f32) * 0.16_f32) + 0.55_f32
    } else {
        0.55_f32
    };
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let u = i as f32 / (steps - 1) as f32;
        let dx = (u - peak_shift) / 0.13_f32;
        let h_norm = (-dx * dx).exp() * if st.is_running() { 0.85_f32 } else { 0.35_f32 };
        pts.push(Pos2::new(
            inner.left() + u * inner.width(),
            inner.bottom() - 2.0_f32 - h_norm * (inner.height() - 4.0_f32),
        ));
    }
    let trace_col = if st.is_running() {
        AUTO_CYAN
    } else {
        Color32::from_rgb(100, 140, 168)
    };
    for pair in pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, trace_col));
    }
    painter.line_segment(
        [
            Pos2::new(inner.left(), inner.bottom() - 2.0),
            Pos2::new(inner.right(), inner.top() + inner.height() * 0.25_f32),
        ],
        Stroke::new(0.9_f32, AMBER_BRIGHT.gamma_multiply(0.45_f32)),
    );
}
