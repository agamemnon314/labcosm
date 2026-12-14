use super::{BONE, INK, LIT, TEAL, part, plate};
use eframe::egui::{Color32, Painter, Rect, Stroke, vec2};
use sim_core::FurnitureKind;

const STEEL: Color32 = Color32::from_rgb(179, 209, 225);
const PALE: Color32 = Color32::from_rgb(235, 248, 253);
const BLACK: Color32 = Color32::from_rgb(35, 61, 84);
const RIM: Color32 = Color32::from_rgb(62, 101, 128);

fn area(r: Rect, l: f32, t: f32, right: f32, b: f32) -> Rect {
    Rect::from_min_max(r.lerp_inside(vec2(l, t)), r.lerp_inside(vec2(right, b)))
}

pub(super) fn draw(p: &Painter, rect: Rect, kind: FurnitureKind) {
    let r = rect.shrink(rect.width().min(rect.height()) * 0.06);
    if !p.clip_rect().intersects(r) {
        return;
    }
    match kind {
        FurnitureKind::Chair | FurnitureKind::Stool => {
            let c = r.center();
            let rad = r.width().min(r.height()) * 0.30;
            p.add(eframe::egui::Shape::ellipse_filled(
                c + vec2(0.12, 0.42) * rad,
                vec2(1.2, 0.9) * rad,
                Color32::from_black_alpha(66),
            ));
            for (x, y) in [
                (0.0, -0.44),
                (0.41, -0.12),
                (0.28, 0.37),
                (-0.28, 0.37),
                (-0.41, -0.12),
            ] {
                let tip = c + vec2(x * r.width(), y * r.height());
                p.line_segment([c, tip], Stroke::new((rad * 0.20).max(0.8), RIM));
                p.circle_filled(tip, (rad * 0.11).max(0.6), BLACK);
            }
            if kind == FurnitureKind::Chair {
                plate(p, area(r, 0.18, 0.24, 0.82, 0.82), BLACK);
                plate(
                    p,
                    area(r, 0.20, 0.21, 0.80, 0.71),
                    Color32::from_rgb(51, 106, 151),
                );
                plate(
                    p,
                    area(r, 0.13, 0.06, 0.87, 0.32),
                    Color32::from_rgb(78, 147, 187),
                );
            } else {
                p.circle(c, rad, BLACK, (rad * 0.13, INK));
                p.circle(
                    c - vec2(0., 0.18) * rad,
                    rad * 0.90,
                    TEAL,
                    (rad * 0.096, STEEL),
                );
            }
        }
        FurnitureKind::Whiteboard | FurnitureKind::Display => {
            let white = kind == FurnitureKind::Whiteboard;
            for x in [0.20, 0.80] {
                p.rect_filled(area(r, x - 0.025, 0.48, x + 0.025, 0.94), 1.0, RIM);
                p.rect_filled(area(r, x - 0.10, 0.88, x + 0.10, 0.96), 1.0, BLACK);
            }
            let face = area(r, 0.01, 0.04, 0.99, 0.67);
            p.rect_filled(face, 1.3, if white { PALE } else { BLACK });
            p.rect_stroke(face, 1.3, Stroke::new(1.3_f32, STEEL));
            if white {
                p.rect_filled(area(r, 0.45, 0.66, 0.73, 0.71), 0.5, RIM);
            }
        }
        FurnitureKind::Bin => {
            p.rect_filled(
                area(r, 0.21, 0.12, 0.80, 0.93),
                2.0,
                Color32::from_rgb(191, 222, 234),
            );
            p.rect_filled(
                area(r, 0.16, 0.07, 0.84, 0.34),
                2.0,
                Color32::from_rgb(35, 118, 135),
            );
        }
        FurnitureKind::Cart | FurnitureKind::Console => draw_table(p, r, kind),
        FurnitureKind::Cabinet => draw_shelves(p, r),
        FurnitureKind::Counter | FurnitureKind::Worktable => draw_worktop(p, r, kind),
    }
}

fn draw_shelves(p: &Painter, r: Rect) {
    let u = r.width().min(r.height());
    plate(p, r, BLACK);
    let cols = (r.width() / u).round().max(1.) as i32;
    let rows = (r.height() / u * 1.55).round().max(1.) as i32;
    let w = 1. / cols as f32;
    let h = 1. / rows as f32;
    for j in 0..rows {
        for i in 0..cols {
            let door = part(r, i as f32 * w, j as f32 * h, w, h).shrink(u * 0.035);
            let tint = if j % 2 == 0 {
                Color32::from_rgb(177, 210, 228)
            } else {
                Color32::from_rgb(130, 176, 201)
            };
            plate(p, door, tint);
            if u > 28. {
                p.rect_filled(part(door, 0.06, 0.06, 0.88, 0.044), 0., STEEL);
                for y in [0.54, 0.65, 0.76] {
                    p.rect_filled(part(door, 0.62, y, 0.24, 0.04), 0., BLACK);
                }
            }
            p.rect_filled(part(door, 0.36, 0.17, 0.28, 0.14), 0., INK);
            p.rect_filled(part(door, 0.14, 0.56, 0.26, 0.21), 0., BONE);
        }
    }
}

fn draw_worktop(p: &Painter, r: Rect, kind: FurnitureKind) {
    let u = r.width().min(r.height());
    let worktable = kind == FurnitureKind::Worktable;
    plate(
        p,
        r,
        if worktable {
            Color32::from_rgb(53, 108, 145)
        } else {
            TEAL
        },
    );
    let r = part(r, 0., 0., 1., 1. - 0.17 * u / r.height());
    plate(
        p,
        r,
        if worktable {
            Color32::from_rgb(233, 247, 252)
        } else {
            Color32::from_rgb(185, 215, 223)
        },
    );
    if worktable && u > 26. {
        for y in [0.32, 0.68] {
            p.rect_filled(
                part(r, 0.015, y, 0.97, 0.016),
                0.,
                Color32::from_black_alpha(62),
            );
        }
    }
    if r.width() < u * 1.4 {
        for i in 0..(r.height() / u).round() as i32 {
            let box_r = Rect::from_min_size(
                r.min + vec2(0.14, i as f32 + 0.15) * u,
                vec2(0.65, 0.55) * u,
            );
            plate(p, box_r, if i % 2 == 0 { RIM } else { BONE });
            p.rect_filled(part(box_r, 0.25, 0.08, 0.5, 0.13), 0., BLACK);
        }
        return;
    }
    if worktable {
        for i in 0..3 {
            let sheet = part(
                r,
                0.13 + 0.048 * i as f32,
                0.12 + 0.09 * i as f32,
                0.16,
                0.52,
            );
            plate(p, sheet, BONE);
            for y in [0.3, 0.52] {
                p.rect_filled(part(sheet, 0.16, y, 0.65, 0.05), 0., RIM);
            }
        }

        let cup = r.lerp_inside(vec2(0.52, 0.62));
        p.circle_filled(cup, 0.119 * u, BONE);
        p.circle_filled(cup, 0.084 * u, INK);
    } else {
        for i in 0..3 {
            let jar = part(r, 0.07 + i as f32 * 0.1, 0.18, 0.075, 0.44);
            plate(p, jar, [BONE, RIM, TEAL][i]);
            p.rect_filled(part(jar, 0.15, -0.09, 0.7, 0.22), 0., INK);
            p.rect_filled(part(jar, 0.1, 0.46, 0.8, 0.29), 0., PALE);
        }
        plate(p, part(r, 0.42, 0.26, 0.16, 0.5), STEEL);
    }
    plate(p, part(r, 0.65, 0.17, 0.26, 0.53), TEAL);
    for i in 0..4 {
        for y in [0.33, 0.55] {
            p.circle_filled(
                r.lerp_inside(vec2(0.70 + i as f32 * 0.054, y)),
                u * 0.047,
                LIT,
            );
        }
    }
}

fn draw_table(p: &Painter, r: Rect, kind: FurnitureKind) {
    let dark = kind == FurnitureKind::Console;
    let top = area(r, 0.02, 0.04, 0.98, 0.67);
    let closed = dark;
    let front = area(r, 0.05, 0.5, 0.95, 0.89);
    if closed {
        p.rect_filled(front, 1.0, STEEL);
    } else {
        for x in [0.08, 0.87] {
            p.rect_filled(area(r, x, 0.55, x + 0.035, 0.96), 1.0, RIM);
            if kind == FurnitureKind::Cart {
                p.circle_filled(
                    r.lerp_inside(vec2(x, 0.93)),
                    r.height().min(r.width()) * 0.065,
                    BLACK,
                );
            }
        }
        if kind == FurnitureKind::Cart {
            p.rect_filled(area(r, 0.08, 0.76, 0.91, 0.84), 1.0, STEEL);
        }
    }
    p.rect_filled(
        top,
        1.0,
        if kind == FurnitureKind::Cart {
            STEEL
        } else {
            PALE
        },
    );
    p.rect_stroke(top, 1.0, Stroke::new(1.1_f32, RIM));
    if closed {
        let bays = (r.width() / r.height()).round().clamp(1.0, 9.0) as usize;
        for i in 0..bays {
            let x = (i as f32 + 0.5) / bays as f32;
            p.rect_filled(
                area(
                    r,
                    x - 0.09 / bays as f32,
                    0.72,
                    x + 0.09 / bays as f32,
                    0.77,
                ),
                0.5,
                RIM,
            );
            if dark {
                p.rect_filled(
                    area(
                        r,
                        x - 0.36 / bays as f32,
                        0.08,
                        x + 0.36 / bays as f32,
                        0.42,
                    ),
                    1.3,
                    BLACK,
                );
                p.rect_filled(
                    area(
                        r,
                        x - 0.25 / bays as f32,
                        0.48,
                        x + 0.25 / bays as f32,
                        0.56,
                    ),
                    0.3,
                    RIM,
                );
            }
        }
    }
}
