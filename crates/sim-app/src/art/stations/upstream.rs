use super::common::StationDrawCtx;
use super::{BONE, BRASS, INK, RIM, TEAL, controls, part, plate, rotor};
use eframe::egui::{Painter, Rect, vec2};

pub(super) fn draw_bioreactor(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let radius = (r.width() * 0.205).min(r.height() * 0.43);
    plate(p, part(r, 0.36, 0.31, 0.28, 0.22), BRASS);
    for x in [0.26, 0.74] {
        rotor(p, r.lerp_inside(vec2(x, 0.47)), radius, true);
    }
    controls(p, part(r, 0.38, 0.73, 0.24, 0.16), st.is_running());
}

pub(super) fn draw_mixer_bench(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let tray = part(r, 0.05, 0.12, 0.49, 0.76);
    plate(p, tray, TEAL);
    for x in [0.28, 0.72] {
        let c = tray.lerp_inside(vec2(x, 0.5));
        let u = (tray.width() * 0.2).min(tray.height() * 0.38);
        p.circle(c, u, BONE, (1., INK));
        p.circle_filled(c, u * 0.7, RIM);
        p.line_segment(
            [c - vec2(0.3, 0.23) * u, c + vec2(0.3, 0.23) * u],
            (u * 0.22, BONE),
        );
    }
    controls(p, part(r, 0.6, 0.2, 0.31, 0.29), st.is_running());
    plate(p, part(r, 0.65, 0.65, 0.21, 0.14), RIM);
}

pub(super) fn draw_biosafety_cabinet(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let hood = part(r, 0.045, 0.05, 0.91, 0.84);
    plate(p, hood, TEAL);
    plate(p, part(hood, 0.06, 0.23, 0.88, 0.65), INK);
    plate(p, part(hood, 0.09, 0.48, 0.82, 0.37), BONE);
    for i in 0..9 {
        p.rect_filled(
            part(hood, 0.09 + i as f32 * 0.058, 0.07, 0.023, 0.1),
            0.,
            INK,
        );
    }
    plate(p, part(hood, 0.13, 0.52, 0.28, 0.24), RIM);
    p.rect_filled(
        part(hood, 0.07, 0.21, 0.86, 0.37),
        0.,
        eframe::egui::Color32::from_rgba_unmultiplied(135, 192, 191, 94),
    );
    controls(p, part(hood, 0.68, 0.03, 0.22, 0.16), st.is_running());
}
