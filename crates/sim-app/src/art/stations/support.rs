use super::common::StationDrawCtx;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub(super) fn draw_qc_analyzer(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let tray = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.08_f32,
            deck.top() + st.cell * 0.12_f32,
        ),
        Pos2::new(
            deck.left() + deck.width() * 0.44_f32,
            deck.bottom() - st.cell * 0.12_f32,
        ),
    );
    painter.rect_filled(tray, Rounding::same(3.0), Color32::from_rgb(18, 28, 38));
    for r in 0..3 {
        for c in 0..3 {
            let x = tray.left() + tray.width() * ((c as f32 + 0.5_f32) / 3.0_f32);
            let y = tray.top() + tray.height() * ((r as f32 + 0.5_f32) / 3.0_f32);
            painter.circle_filled(
                Pos2::new(x, y),
                2.0_f32,
                if (r + c) % 2 == 0 {
                    AUTO_CYAN
                } else {
                    AMBER_BRIGHT
                },
            );
        }
    }
    if st.is_running() {
        let gx =
            tray.left() + tray.width() * (0.25 + 0.5 * ((now_secs * 2.8).sin() as f32 * 0.5 + 0.5));
        painter.line_segment(
            [Pos2::new(gx, tray.top()), Pos2::new(gx, tray.bottom())],
            Stroke::new(1.3_f32, Color32::WHITE),
        );
    }
    draw_oscilloscope_crt(painter, deck, st, now_secs, true);
}

pub(super) fn draw_report_desk(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    let mon = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.08_f32,
            deck.top() + deck.height() * 0.16_f32,
        ),
        Pos2::new(
            deck.left() + deck.width() * 0.54_f32,
            deck.bottom() - deck.height() * 0.22_f32,
        ),
    );
    painter.rect_filled(mon, Rounding::same(3.0), Color32::from_rgb(14, 24, 38));
    painter.rect_stroke(mon, Rounding::same(3.0), Stroke::new(1.1_f32, st.accent));
    for i in 0..3 {
        let y = mon.top() + 5.0 + i as f32 * ((mon.height() - 8.0) / 3.0);
        let col = if st.is_running() && ((now_secs * 3.0) as usize % 3 == i) {
            WORK_EMERALD
        } else {
            AUTO_CYAN.gamma_multiply(0.7_f32)
        };
        painter.line_segment(
            [
                Pos2::new(mon.left() + 4.0, y),
                Pos2::new(mon.right() - 4.0, y),
            ],
            Stroke::new(1.6_f32, col),
        );
    }

    let pad = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.62_f32,
            deck.top() + deck.height() * 0.18_f32,
        ),
        Pos2::new(
            deck.right() - deck.width() * 0.10_f32,
            deck.bottom() - deck.height() * 0.16_f32,
        ),
    );
    painter.rect_filled(pad, Rounding::same(2.0), Color32::from_rgb(226, 232, 240));
    painter.line_segment(
        [
            Pos2::new(pad.center().x - 3.0, pad.top()),
            Pos2::new(pad.center().x + 3.0, pad.top()),
        ],
        Stroke::new(2.2_f32, Color32::from_rgb(71, 85, 105)),
    );
}

pub(super) fn draw_diagnostic_bench(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
) {
    draw_carousel(painter, deck, st, now_secs);
    draw_oscilloscope_crt(painter, deck, st, now_secs, false);
}

fn draw_carousel(painter: &egui::Painter, deck: Rect, st: &StationDrawCtx<'_>, now_secs: f64) {
    let carousel_center = Pos2::new(deck.left() + deck.width() * 0.25_f32, deck.center().y);
    let carousel_r = (deck.width() * 0.18_f32)
        .min(deck.height() * 0.34_f32)
        .max(8.0_f32);
    painter.circle_filled(carousel_center, carousel_r, Color32::from_rgb(22, 30, 40));
    painter.circle_stroke(
        carousel_center,
        carousel_r,
        Stroke::new(1.2_f32, Color32::from_rgb(92, 110, 128)),
    );
    let rot_offset = if st.auto.is_some() {
        (now_secs * 2.2) as f32
    } else if st.human_active_worker.is_some() {
        (now_secs * 1.1) as f32
    } else {
        0.0_f32
    };
    let vial_colors = [AUTO_CYAN, WORK_EMERALD, AMBER_BRIGHT];
    for (idx, vc) in vial_colors.iter().enumerate() {
        let ang = rot_offset + idx as f32 * (std::f32::consts::TAU / 3.0_f32);
        let vp = carousel_center + Vec2::new(ang.cos(), ang.sin()) * (carousel_r * 0.48_f32);
        painter.circle_filled(vp, (carousel_r * 0.24_f32).max(2.2_f32), *vc);
    }
    if st.auto.is_some() || st.human_active_worker.is_some() {
        let arm_ang = -rot_offset * 1.6_f32;
        painter.line_segment(
            [
                carousel_center,
                carousel_center + Vec2::new(arm_ang.cos(), arm_ang.sin()) * (carousel_r * 0.85_f32),
            ],
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(240, 253, 255, 190)),
        );
    }
}

fn draw_oscilloscope_crt(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawCtx<'_>,
    now_secs: f64,
    sharp_peaks: bool,
) {
    let screen = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.49_f32,
            deck.top() + st.cell * 0.09_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - st.cell * 0.10_f32,
        ),
    );
    painter.rect_filled(screen, Rounding::same(3.0), Color32::from_rgb(10, 20, 30));
    painter.rect_stroke(
        screen,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, st.accent.gamma_multiply(0.8_f32)),
    );

    let steps = 14usize;
    let mut wave_pts = Vec::with_capacity(steps);
    let inner_s = screen.shrink(3.0_f32);
    for i in 0..steps {
        let u = i as f32 / (steps - 1) as f32;
        let x = inner_s.left() + u * inner_s.width();
        let y = if sharp_peaks {
            let d = (u - 0.55_f32) / 0.10_f32;
            let amp = if st.is_running() { 0.85_f32 } else { 0.35_f32 };
            inner_s.bottom() - 2.0 - (-d * d).exp() * amp * (inner_s.height() - 4.0)
        } else {
            let amp = if st.is_running() {
                inner_s.height() * 0.30_f32
            } else {
                inner_s.height() * 0.08_f32
            };
            inner_s.center().y + (u * 11.0_f32 - (now_secs * 5.2) as f32).sin() * amp
        };
        wave_pts.push(Pos2::new(x, y));
    }
    let trace_col = if st.auto.is_some() || st.batch_running {
        AUTO_CYAN
    } else if st.human_active_worker.is_some() {
        WORK_EMERALD
    } else {
        Color32::from_rgba_unmultiplied(94, 130, 152, 160)
    };
    for pair in wave_pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.5_f32, trace_col));
    }
}
