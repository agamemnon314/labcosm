use super::common::StationDrawCtx;
use super::{BONE, BRASS, INK, RIM, TEAL, controls, part, plate, rotor};
use eframe::egui::{Color32, Painter, Rect, vec2};

pub(super) fn draw_centrifuge(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let u = r.height().min(r.width() * 0.52);
    let hub = r.lerp_inside(vec2(0.26, 0.46));
    let steel = Color32::from_rgb(151, 162, 161);
    plate(p, part(r, 0.21, 0.17, 0.79, 0.78), RIM);
    plate(p, part(r, 0.21, 0.09, 0.79, 0.68), steel);
    p.circle(hub + vec2(0., 0.09) * u, u * 0.45, TEAL, (u * 0.043, INK));
    p.circle(hub, u * 0.45, BONE, (u * 0.032, INK));
    rotor(p, hub, u * 0.389, st.has_inside_sample);
    controls(p, part(r, 0.53, 0.17, 0.39, 0.29), st.is_running());
    for i in 0..3 {
        let c = r.lerp_inside(vec2(0.58 + i as f32 * 0.135, 0.61));
        p.circle(
            c,
            u * 0.073,
            if i == 2 { BRASS } else { BONE },
            (u * 0.023, INK),
        );
        p.line_segment([c, c - vec2(0.026, 0.054) * u], (u * 0.024, INK));
    }
    for i in 0..6 {
        p.rect_filled(
            part(r, 0.66 + i as f32 * 0.043, 0.81, 0.025, 0.085),
            0.,
            INK,
        );
    }
}

pub(super) fn draw_chromatography_skid(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let steel = Color32::from_rgb(161, 177, 176);
    plate(p, part(r, 0.03, 0.1, 0.94, 0.84), RIM);
    plate(p, part(r, 0.03, 0.08, 0.94, 0.68), TEAL);
    for y in [0.16, 0.78] {
        plate(p, part(r, 0.02, y, 0.94, 0.086), steel);
    }
    for (i, tint) in [BRASS, steel, BONE].into_iter().enumerate() {
        let x = 0.06 + i as f32 * 0.127;
        let column = part(r, x, 0.03, 0.096, 0.91);
        plate(p, column, tint);
        p.rect_filled(
            part(column, 0.17, 0.16, 0.16, 0.68),
            0.,
            Color32::from_white_alpha(105),
        );
        for y in [0.05, 0.8] {
            plate(p, part(column, -0.05, y, 1.1, 0.13), steel);
        }
    }
    plate(p, part(r, 0.49, 0.18, 0.43, 0.57), BONE);
    controls(p, part(r, 0.52, 0.25, 0.22, 0.25), st.is_running());
    let radius = (r.height() * 0.18).min(r.width() * 0.082);
    rotor(
        p,
        r.lerp_inside(vec2(0.83, 0.47)),
        radius,
        st.has_inside_sample,
    );
    plate(p, part(r, 0.54, 0.57, 0.13, 0.09), BRASS);
}
