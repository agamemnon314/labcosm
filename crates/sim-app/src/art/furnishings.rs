use eframe::egui::{Color32, Painter, Rect, Stroke, vec2};
use sim_core::FurnitureKind;

const STEEL: Color32 = Color32::from_rgb(174, 188, 194);
const PALE: Color32 = Color32::from_rgb(220, 223, 217);
const BLACK: Color32 = Color32::from_rgb(43, 50, 56);
const RIM: Color32 = Color32::from_rgb(76, 90, 98);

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
            p.circle_filled(c, rad, BLACK);
            p.circle_stroke(c, rad, Stroke::new(1.0_f32, STEEL));
            if kind == FurnitureKind::Chair {
                p.rect_filled(area(r, 0.13, 0.08, 0.87, 0.28), rad * 0.28, BLACK);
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
                Color32::from_rgb(210, 174, 62),
            );
            p.rect_filled(
                area(r, 0.16, 0.07, 0.84, 0.34),
                2.0,
                Color32::from_rgb(75, 116, 99),
            );
        }
        _ => draw_table(p, r, kind),
    }
}

fn draw_table(p: &Painter, r: Rect, kind: FurnitureKind) {
    let dark = kind == FurnitureKind::Console;
    let top = area(r, 0.02, 0.04, 0.98, 0.67);
    let closed = matches!(
        kind,
        FurnitureKind::Counter | FurnitureKind::Cabinet | FurnitureKind::Console
    );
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
    if kind == FurnitureKind::Cabinet {
        p.rect_stroke(front, 1.0, Stroke::new(1.0_f32, RIM));
    }
}
