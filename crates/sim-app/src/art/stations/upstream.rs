use super::common::StationDrawCtx;
use super::{BONE, BRASS, INK, RIM, TEAL, controls, part, plate};
use eframe::egui::{Painter, Rect, vec2};

pub(super) fn draw_bioreactor(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let radius = (r.width() * 0.213).min(r.height() * 0.418);
    let metal = eframe::egui::Color32::from_rgb(171, 180, 175);
    plate(p, part(r, 0.08, 0.19, 0.84, 0.58), TEAL);
    for y in [0.17, 0.66] {
        plate(p, part(r, 0.02, y, 0.96, 0.095), metal);
    }
    for x in [0.26, 0.74] {
        let c = r.lerp_inside(vec2(x, 0.43));
        p.circle(
            c + vec2(0., 0.32) * radius,
            radius,
            RIM,
            (radius * 0.09, INK),
        );
        p.circle(c, radius, metal, (radius * 0.08, INK));
        p.circle(c, radius * 0.84, BONE, (radius * 0.05, TEAL));
        for i in 0..8 {
            let dir = eframe::egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
            p.circle_filled(c + dir * radius * 0.71, radius * 0.062, INK);
        }
        p.circle(c, radius * 0.42, RIM, (radius * 0.065, INK));
        p.circle(
            c - vec2(0., 0.15) * radius,
            radius * 0.31,
            metal,
            (radius * 0.07, INK),
        );
        p.circle_filled(c - vec2(0., 0.15) * radius, radius * 0.16, BRASS);
        plate(
            p,
            Rect::from_center_size(c + vec2(0., 0.9) * radius, vec2(0.4, 0.32) * radius),
            TEAL,
        );
    }
    plate(p, part(r, 0.383, 0.54, 0.235, 0.39), metal);
    controls(p, part(r, 0.41, 0.59, 0.18, 0.22), st.is_running());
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
