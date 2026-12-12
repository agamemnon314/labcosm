use eframe::egui::{self, Color32 as C, Painter, Rect, Stroke, Vec2, vec2};
use sim_core::WorkerView;

const INK: C = C::from_rgb(22, 32, 37);
const PAPER: C = C::from_rgb(232, 224, 200);
const COPPER: C = C::from_rgb(202, 149, 90);
const RED: C = C::from_rgb(221, 69, 43);
const MINT: C = C::from_rgb(130, 223, 201);

fn hair(id: u32) -> C {
    [
        C::from_rgb(106, 66, 45),
        C::from_rgb(44, 35, 32),
        C::from_rgb(65, 45, 39),
        C::from_rgb(33, 38, 49),
        C::from_rgb(153, 130, 108),
        C::from_rgb(65, 48, 42),
        C::from_rgb(128, 72, 44),
    ][id as usize % 7]
}

fn coat(w: &WorkerView) -> C {
    use sim_core::WorkerRole::*;
    match w.role {
        PurificationSpecialist => PAPER,
        QcAnalyst => C::from_rgb(176, 206, 208),
        ProcessEngineer => C::from_rgb(220, 213, 183),
        LabTechnician => C::from_rgb(185, 205, 184),
        Generalist => C::from_rgb(130, 157, 179),
    }
}

pub(super) fn draw(
    p: &Painter,
    c: egui::Pos2,
    cell: f32,
    w: &WorkerView,
    forward: Vec2,
    phase: f32,
    waiting: bool,
) {
    let u = (cell * 1.12).clamp(10., 165.);
    if !p.clip_rect().expand(u).contains(c) {
        return;
    }
    let right = vec2(forward.y, -forward.x);
    let at = |x: f32, y: f32| c + (right * x + forward * y) * u;
    let stride = if w.moving && w.gowning_ticks_left == 0 {
        phase.sin() * 0.09
    } else {
        0.
    };
    let cargo = !w.carried_samples.is_empty()
        || w.carried_reagent > 0
        || w.carried_reagents.values().any(|&n| n > 0);
    let reach = if cargo || w.busy && !w.moving {
        0.32
    } else {
        0.12
    };
    let cloth = if w.gown.is_default() { coat(w) } else { PAPER };
    let rim = (u * 0.026).max(0.8);
    p.circle_filled(c + vec2(0.04, 0.07) * u, 0.33 * u, C::from_black_alpha(75));
    for sign in [-1., 1.] {
        p.circle_filled(at(sign * 0.115, -0.19 + stride * sign), u * 0.09, INK);
    }
    let line = |a, b, r: f32, color| {
        p.line_segment([a, b], (u * r + rim * 2., INK));
        p.line_segment([a, b], (u * r, color));
    };
    p.circle_filled(at(0., -0.083), u * 0.24, INK);
    p.circle_filled(at(0., -0.083), u * 0.218, cloth);
    line(at(-0.18, -0.035), at(0.18, -0.035), 0.345, cloth);
    if cargo {
        let r = Rect::from_center_size(at(0., 0.35), vec2(0.32, 0.23) * u);
        p.rect_filled(r.expand(rim), u * 0.045, INK);
        p.rect_filled(r, u * 0.03, RED);
        p.rect_filled(
            Rect::from_center_size(r.center(), vec2(0.14, 0.056) * u),
            0.,
            PAPER,
        );
    }
    for sign in [-1., 1.] {
        let hand = at(
            sign * if cargo { 0.19 } else { 0.255 },
            reach - stride * sign,
        );
        let shoulder = at(sign * 0.215, -0.028);
        p.circle_filled(shoulder, u * 0.099, INK);
        line(shoulder, hand, 0.147, cloth);
        p.circle_filled(shoulder, u * 0.077, cloth);
        p.circle_filled(
            hand,
            u * 0.065,
            if cargo {
                MINT
            } else {
                C::from_rgb(204, 157, 119)
            },
        );
    }
    let head = at(0., 0.045);
    p.circle_filled(at(0., 0.119), u * 0.143, C::from_rgb(194, 144, 108));
    let h = if w.gown.is_default() {
        hair(w.id.0)
    } else {
        C::from_rgb(188, 212, 220)
    };
    if w.id.0 % 3 == 1 && w.gown.is_default() {
        p.circle_filled(at(0., -0.18), 0.094 * u, h);
    }
    p.circle_filled(head, u * 0.169, h);
    p.circle_stroke(head, u * 0.169, (rim, INK));
    if cell > 26. {
        for i in 0..3 {
            let offset = i as f32 * 0.042;
            p.line_segment(
                [at(0.035 + offset, -0.055), at(0.075 + offset, 0.037)],
                (rim * 0.65, C::from_black_alpha(65)),
            );
        }
        p.line_segment(
            [at(-0.09, -0.01), at(-0.03, -0.065)],
            (rim, C::from_white_alpha(58)),
        );
    }
    if waiting || w.recovery.is_some() {
        p.circle_filled(at(0.31, -0.24), 0.095 * u, INK);
        p.circle_filled(at(0.31, -0.24), 0.063 * u, COPPER);
    }
}

pub(crate) fn portrait(p: &Painter, r: Rect, w: &WorkerView) {
    let n = w.id.0;
    let a = |x, y| r.lerp_inside(vec2(x, y));
    let u = r.width();
    let skin = [
        C::from_rgb(187, 125, 88),
        C::from_rgb(235, 181, 135),
        C::from_rgb(224, 163, 115),
        C::from_rgb(240, 193, 156),
        C::from_rgb(174, 110, 73),
    ][n as usize % 5];
    let h = hair(n);
    p.rect_filled(r, 3., C::from_rgb(49, 73, 75));
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    p.circle_filled(a(0.48, 1.13), u * 0.43, coat(w));
    p.line_segment([a(0.48, 0.82), a(0.51, 1.0)], (u * 0.09, INK));
    if n % 3 == 1 {
        p.circle_filled(a(0.8, 0.34), u * 0.155, h);
    }
    p.rect_filled(
        Rect::from_two_pos(a(0.22, 0.06), a(0.8, if n % 4 == 2 { 0.86 } else { 0.66 })),
        u * 0.25,
        h,
    );
    p.circle_filled(a(0.47, 0.48), u * 0.25, skin);
    p.circle_filled(a(0.455, 0.6), u * 0.197, skin);
    p.circle_filled(a(0.704, 0.53), u * 0.066, skin);
    for (x, y, radius) in [(0.34, 0.23, 0.135), (0.54, 0.22, 0.165), (0.69, 0.32, 0.12)] {
        p.circle_filled(a(x, y), u * radius, h);
    }
    p.line_segment([a(0.39, 0.68), a(0.48, 0.67)], (u * 0.026, INK));
    for x in [0.32, 0.525] {
        p.line_segment([a(x - 0.06, 0.44), a(x + 0.048, 0.452)], (u * 0.04, h));
        p.circle_filled(a(x, 0.525), u * 0.032, INK);
        if n % 4 == 3 {
            p.circle_stroke(a(x, 0.527), u * 0.102, Stroke::new(u * 0.028, INK));
        }
    }
    if w.busy || w.moving {
        p.circle_filled(a(0.87, 0.87), u * 0.09, MINT);
    }
}
