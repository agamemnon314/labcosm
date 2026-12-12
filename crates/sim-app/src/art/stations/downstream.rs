use super::common::StationDrawCtx;
use super::{BONE, BRASS, INK, RIM, TEAL, controls, part, plate, rotor};
use eframe::egui::{Painter, Rect, vec2};

pub(super) fn draw_centrifuge(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    let u = r.height().min(r.width() * 0.53);
    rotor(
        p,
        r.lerp_inside(vec2(0.25, 0.49)),
        u * 0.43,
        st.has_inside_sample,
    );
    controls(p, part(r, 0.5, 0.16, 0.42, 0.27), st.is_running());
    for i in 0..3 {
        let c = r.lerp_inside(vec2(0.57 + i as f32 * 0.13, 0.63));
        p.circle(c, u * 0.062, if i == 2 { BRASS } else { RIM }, (0.7, INK));
    }
    plate(p, part(r, 0.54, 0.79, 0.33, 0.13), TEAL);
}

pub(super) fn draw_chromatography_skid(p: &Painter, r: Rect, st: &StationDrawCtx<'_>) {
    for i in 0..3 {
        let x = 0.046 + i as f32 * 0.125;
        plate(p, part(r, x, 0.12, 0.105, 0.75), TEAL);
        for j in 0..3 {
            p.rect_filled(
                part(r, x + 0.022, 0.22 + 0.21 * j as f32, 0.062, 0.113),
                1.,
                BONE,
            );
        }
    }
    controls(p, part(r, 0.46, 0.14, 0.25, 0.29), st.is_running());
    plate(p, part(r, 0.46, 0.56, 0.31, 0.15), BRASS);
    let radius = (r.height() * 0.26).min(r.width() * 0.128);
    rotor(
        p,
        r.lerp_inside(vec2(0.84, 0.52)),
        radius,
        st.has_inside_sample,
    );
}
