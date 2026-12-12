use super::common::StationDrawCtx;
use super::{BONE, BRASS, INK, LIT, RIM, TEAL, controls, part, plate};
use eframe::egui::{Painter, Rect, vec2};

pub(super) fn draw_report_desk(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    plate(p, r, eframe::egui::Color32::from_rgb(87, 55, 37));
    plate(
        p,
        part(r, 0., 0., 1., 0.84),
        eframe::egui::Color32::from_rgb(173, 126, 82),
    );
    for y in [0.28, 0.54] {
        p.rect_filled(
            part(r, 0.02, y, 0.96, 0.02),
            0.,
            eframe::egui::Color32::from_black_alpha(48),
        );
    }
    plate(p, part(r, 0.14, 0.09, 0.24, 0.56), BONE);
    plate(p, part(r, 0.08, 0.15, 0.27, 0.61), LIT);
    for y in [0.25, 0.38, 0.51] {
        p.rect_filled(part(r, 0.13, y, 0.17, 0.032), 0., RIM);
    }
    plate(p, part(r, 0.43, 0.11, 0.47, 0.36), TEAL);
    if st.is_running() {
        p.rect_filled(part(r, 0.49, 0.2, 0.27, 0.05), 0., BONE);
    }
    plate(p, part(r, 0.49, 0.62, 0.35, 0.19), INK);
}

pub(super) fn draw_qc_analyzer(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    plate(p, part(r, 0.03, 0.16, 0.94, 0.78), TEAL);
    plate(p, part(r, 0.04, 0.06, 0.37, 0.79), RIM);
    plate(p, part(r, 0.4, 0.01, 0.59, 0.83), BONE);
    plate(p, part(r, 0.06, 0.13, 0.33, 0.68), TEAL);
    let radius = (r.height() * 0.055).min(r.width() * 0.029);
    for x in 0..4 {
        for y in 0..3 {
            let pt = r.lerp_inside(vec2(0.119 + x as f32 * 0.07, 0.27 + y as f32 * 0.19));
            p.circle_filled(pt, radius, if y == 0 { BRASS } else { BONE });
        }
    }
    controls(p, part(r, 0.45, 0.17, 0.45, 0.29), st.is_running());
    plate(p, part(r, 0.57, 0.61, 0.28, 0.18), RIM);
}

pub(super) fn draw_diagnostic_bench(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    controls(p, part(r, 0.08, 0.12, 0.54, 0.53), st.is_running());
    plate(p, part(r, 0.15, 0.73, 0.42, 0.13), INK);
    for y in [0.2, 0.47, 0.74] {
        plate(p, part(r, 0.7, y, 0.2, 0.14), TEAL);
        p.rect_filled(part(r, 0.75, y + 0.02, 0.1, 0.06), 0., BRASS);
    }
}
