use crate::theme::{SLATE_INPUT, TEXT_PRIMARY, WALL_OUTLINE};
use eframe::egui::{Color32, Painter, Rect, Stroke, pos2, vec2};
use sim_core::EquipmentArchetype;

const STEEL: Color32 = Color32::from_rgb(150, 170, 183);
const LIGHT_STEEL: Color32 = Color32::from_rgb(210, 224, 230);
const GLASS: Color32 = Color32::from_rgb(39, 65, 78);

fn area(deck: Rect, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(
        deck.lerp_inside(vec2(x0, y0)),
        deck.lerp_inside(vec2(x1, y1)),
    )
}

fn control_panel(p: &Painter, panel: Rect, accent: Color32) {
    p.rect_filled(panel, 1.5, SLATE_INPUT);
    p.rect_filled(area(panel, 0.15, 0.15, 0.85, 0.46), 1.0, accent);
    for x in [0.30, 0.68] {
        p.circle_filled(
            panel.lerp_inside(vec2(x, 0.74)),
            panel.width() * 0.09,
            STEEL,
        );
    }
}

fn cabinet(p: &Painter, deck: Rect, washer: bool, accent: Color32) {
    let door = area(deck, 0.08, 0.12, 0.71, 0.88);
    p.rect_filled(door, 2.5, STEEL);
    let window = area(door, 0.08, 0.08, 0.77, 0.9);
    p.rect_filled(window, 2.0, GLASS);
    p.rect_filled(area(door, 0.84, 0.35, 0.92, 0.72), 1.0, WALL_OUTLINE);
    for y in [0.42, 0.76] {
        p.rect_filled(area(window, 0.08, y, 0.92, y + 0.055), 0.0, LIGHT_STEEL);
        if washer {
            for x in [0.17, 0.40, 0.63] {
                p.line_segment(
                    [
                        window.lerp_inside(vec2(x, y - 0.19)),
                        window.lerp_inside(vec2(x + 0.08, y)),
                    ],
                    Stroke::new(1.0_f32, accent),
                );
            }
        } else {
            p.rect_filled(
                area(window, 0.14, y - 0.12, 0.52, y),
                1.0,
                accent.gamma_multiply(0.75),
            );
        }
    }
    control_panel(p, area(deck, 0.75, 0.24, 0.92, 0.70), accent);
}

fn sterilizer(p: &Painter, deck: Rect, accent: Color32) {
    let door = area(deck, 0.08, 0.09, 0.70, 0.91);
    let center = door.center();
    let radius = door.width().min(door.height()) * 0.47;
    p.rect_filled(door, 3.0, STEEL);
    p.circle_filled(center, radius, WALL_OUTLINE);
    p.circle_filled(center, radius * 0.81, LIGHT_STEEL);
    p.circle_filled(center, radius * 0.61, GLASS);
    for direction in [vec2(0.0, -1.0), vec2(0.86, 0.5), vec2(-0.86, 0.5)] {
        p.line_segment(
            [center, center + direction * radius * 0.59],
            Stroke::new((radius * 0.14).max(1.0), STEEL),
        );
    }
    p.circle_filled(center, radius * 0.17, accent);
    control_panel(p, area(deck, 0.74, 0.22, 0.92, 0.72), accent);
}

fn filtration_skid(p: &Painter, deck: Rect, accent: Color32) {
    for y in [0.19, 0.75] {
        p.rect_filled(area(deck, 0.08, y, 0.75, y + 0.07), 1.0, STEEL);
    }
    for x in [0.13, 0.32, 0.51] {
        p.rect_filled(area(deck, x, 0.24, x + 0.12, 0.73), 2.0, LIGHT_STEEL);
        p.rect_filled(area(deck, x + 0.075, 0.27, x + 0.12, 0.70), 1.0, STEEL);
        for y in [0.25, 0.64] {
            p.rect_filled(area(deck, x - 0.015, y, x + 0.135, y + 0.07), 1.0, accent);
        }
    }
    let pump = deck.lerp_inside(vec2(0.78, 0.74));
    let radius = deck.width().min(deck.height()) * 0.105;
    p.circle_filled(pump, radius, WALL_OUTLINE);
    p.circle_stroke(pump, radius * 0.72, Stroke::new(1.0_f32, STEEL));
    control_panel(p, area(deck, 0.72, 0.12, 0.92, 0.49), accent);
}

fn balance(p: &Painter, deck: Rect, accent: Color32) {
    p.rect_filled(area(deck, 0.12, 0.18, 0.87, 0.86), 2.0, STEEL);
    let shield = area(deck, 0.19, 0.14, 0.80, 0.65);
    p.rect_filled(shield, 1.0, GLASS);
    let pan = area(shield, 0.12, 0.51, 0.88, 0.82);
    p.add(eframe::egui::epaint::EllipseShape::filled(
        pan.center(),
        pan.size() * 0.5,
        LIGHT_STEEL,
    ));
    p.line_segment(
        [
            shield.left_top(),
            pos2(shield.left() + shield.width() * 0.14, pan.center().y),
        ],
        Stroke::new(1.0_f32, TEXT_PRIMARY),
    );
    p.rect_stroke(shield, 1.0, Stroke::new(1.0_f32, STEEL));
    p.rect_filled(area(deck, 0.31, 0.71, 0.67, 0.80), 1.0, SLATE_INPUT);
    p.rect_filled(area(deck, 0.35, 0.73, 0.54, 0.77), 0.0, accent);
}

pub(super) fn draw(p: &Painter, deck: Rect, kind: EquipmentArchetype, accent: Color32) {
    match kind {
        EquipmentArchetype::PilotBioreactor => draw_pilot_reactor(p, deck),
        EquipmentArchetype::MixingVessel | EquipmentArchetype::MobileVessel => {
            draw_vessel(p, deck, kind, accent)
        }
        EquipmentArchetype::DiskStackCentrifuge => draw_separator(p, deck, accent),
        EquipmentArchetype::ChromatographyColumn => draw_column(p, deck, accent),
        EquipmentArchetype::TrayRack
        | EquipmentArchetype::PartsBinRack
        | EquipmentArchetype::GlasswareRack
        | EquipmentArchetype::SupplyRack => draw_rack(p, deck, kind),
        EquipmentArchetype::MobileVesselCabinet => {
            p.rect_filled(area(deck, 0.07, 0.22, 0.79, 0.87), 3.0, LIGHT_STEEL);
            p.rect_filled(area(deck, 0.15, 0.28, 0.69, 0.65), 2.0, TEXT_PRIMARY);
            p.rect_stroke(
                area(deck, 0.07, 0.22, 0.79, 0.87),
                3.0,
                Stroke::new(1.2_f32, GLASS),
            );
            control_panel(p, area(deck, 0.73, 0.36, 0.96, 0.75), accent);
            for x in [0.19, 0.74] {
                p.circle_filled(
                    deck.lerp_inside(vec2(x, 0.90)),
                    deck.height() * 0.045,
                    GLASS,
                );
            }
        }
        EquipmentArchetype::DisposableCentrifuge => {
            let body = area(deck, 0.12, 0.28, 0.70, 0.84);
            p.rect_filled(body, body.width() * 0.19, STEEL);
            p.rect_filled(
                area(body, 0.17, 0.34, 0.82, 0.86),
                1.8,
                Color32::from_rgb(61, 91, 127),
            );
            let lid = area(deck, 0.09, 0.18, 0.74, 0.42);
            p.add(eframe::egui::epaint::EllipseShape::filled(
                lid.center(),
                lid.size() * 0.5,
                LIGHT_STEEL,
            ));
            p.rect_filled(area(deck, 0.37, 0.11, 0.43, 0.25), 1.0, GLASS);
            control_panel(p, area(deck, 0.75, 0.32, 0.95, 0.78), accent);
        }
        EquipmentArchetype::AnalyticalBench => draw_lab_bench(p, deck, accent),
        EquipmentArchetype::SinkBench => draw_sink(p, deck),
        EquipmentArchetype::Incubator => cabinet(p, deck, false, accent),
        EquipmentArchetype::PartsWasher => cabinet(p, deck, true, accent),
        EquipmentArchetype::SteamSterilizer => sterilizer(p, deck, accent),
        EquipmentArchetype::FiltrationSkid => filtration_skid(p, deck, accent),
        EquipmentArchetype::Balance => balance(p, deck, accent),
        _ => {}
    }
}

fn draw_vessel(p: &Painter, deck: Rect, kind: EquipmentArchetype, accent: Color32) {
    let fill = if kind == EquipmentArchetype::MobileVessel {
        TEXT_PRIMARY
    } else {
        STEEL
    };
    let body = area(deck, 0.10, 0.24, 0.67, 0.80);
    for x in [0.18, 0.57] {
        p.rect_filled(area(deck, x, 0.75, x + 0.05, 0.90), 1.0, LIGHT_STEEL);
        p.circle_filled(
            deck.lerp_inside(vec2(x + 0.025, 0.89)),
            deck.width().min(deck.height()) * 0.035,
            WALL_OUTLINE,
        );
    }
    p.rect_filled(body, body.width() * 0.13, fill);
    p.rect_filled(area(body, 0.11, 0.09, 0.22, 0.86), 2.0, LIGHT_STEEL);
    let lid = area(deck, 0.10, 0.15, 0.67, 0.38);
    p.add(eframe::egui::epaint::EllipseShape::filled(
        lid.center(),
        lid.size() * 0.5,
        LIGHT_STEEL,
    ));
    p.circle_stroke(
        lid.center(),
        lid.height() * 0.24,
        Stroke::new(1.2_f32, GLASS),
    );
    control_panel(p, area(deck, 0.74, 0.29, 0.95, 0.72), accent);
}

fn draw_pilot_reactor(p: &Painter, r: Rect) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let blue = Color32::from_rgb(47, 78, 143);
    let line = |a: (f32, f32), b: (f32, f32), width: f32, color| {
        p.line_segment(
            [point(a.0, a.1), point(b.0, b.1)],
            Stroke::new((r.height() * width).max(0.8), color),
        );
    };
    p.rect_filled(area(r, 0.04, 0.13, 0.18, 0.78), 1.5, STEEL);
    p.rect_filled(area(r, 0.21, 0.82, 0.52, 0.95), 1.5, GLASS);
    for x in [0.18, 0.50, 0.62] {
        line((x, 0.08), (x, 0.92), 0.024, LIGHT_STEEL);
        line((x, 0.12), (x + 0.12, 0.12), 0.022, STEEL);
    }
    for y in [0.20, 0.31, 0.43] {
        line((0.20, y), (0.63, y), 0.018, STEEL);
    }
    let tank = area(r, 0.21, 0.35, 0.49, 0.82);
    p.rect_filled(tank, tank.width() * 0.16, STEEL);
    p.rect_filled(area(tank, 0.12, 0.14, 0.24, 0.88), 1.0, LIGHT_STEEL);
    let lid = area(r, 0.21, 0.29, 0.49, 0.42);
    p.add(eframe::egui::epaint::EllipseShape::filled(
        lid.center(),
        lid.size() * 0.5,
        LIGHT_STEEL,
    ));
    for y in [0.42, 0.71, 0.79] {
        line((0.21, y), (0.49, y), 0.023, LIGHT_STEEL);
    }
    let glass = point(0.39, 0.55);
    p.circle_filled(glass, r.height() * 0.088, LIGHT_STEEL);
    p.circle_filled(glass, r.height() * 0.061, GLASS);
    p.rect_filled(area(r, 0.29, 0.18, 0.34, 0.33), 1.0, LIGHT_STEEL);
    p.rect_filled(area(r, 0.04, 0.80, 0.19, 0.88), 1.0, GLASS);
    for y in [0.52, 0.62, 0.72] {
        p.rect_filled(area(r, 0.04, y, 0.19, y + 0.075), 1.0, blue);
        line((0.05, y + 0.065), (0.18, y + 0.065), 0.012, STEEL);
    }
    p.rect_filled(
        area(r, 0.52, 0.66, 0.64, 0.77),
        1.0,
        Color32::from_rgb(226, 193, 69),
    );
    line((0.77, 0.41), (0.77, 0.91), 0.036, STEEL);
    let hmi = area(r, 0.63, 0.15, 0.94, 0.59);
    p.rect_filled(hmi, 2.0, LIGHT_STEEL);
    p.rect_filled(area(hmi, 0.06, 0.08, 0.94, 0.91), 1.0, blue);
    p.rect_filled(
        area(hmi, 0.17, 0.18, 0.82, 0.79),
        0.5,
        Color32::from_rgb(137, 164, 185),
    );
    let keys = area(r, 0.62, 0.67, 0.96, 0.82);
    p.rect_filled(keys, 1.5, LIGHT_STEEL);
    for row in 0..3 {
        for col in 0..9 {
            let x = 0.06 + col as f32 * 0.083;
            let y = 0.14 + row as f32 * 0.24;
            p.rect_filled(area(keys, x, y, x + 0.061, y + 0.16), 0.0, blue);
        }
    }
}

fn draw_separator(p: &Painter, deck: Rect, accent: Color32) {
    let base = area(deck, 0.09, 0.58, 0.72, 0.83);
    p.rect_filled(base, 3.0, STEEL);
    let point = |x, y| deck.lerp_inside(vec2(x, y));
    p.add(eframe::egui::Shape::convex_polygon(
        vec![
            point(0.10, 0.54),
            point(0.33, 0.23),
            point(0.48, 0.23),
            point(0.70, 0.54),
            point(0.60, 0.67),
            point(0.20, 0.67),
        ],
        LIGHT_STEEL,
        Stroke::new(1.2_f32, WALL_OUTLINE),
    ));
    p.line_segment(
        [point(0.14, 0.54), point(0.67, 0.54)],
        Stroke::new(2.0_f32, GLASS),
    );
    p.rect_filled(area(deck, 0.35, 0.10, 0.45, 0.25), 1.0, STEEL);
    control_panel(p, area(deck, 0.76, 0.36, 0.94, 0.73), accent);
}

fn draw_column(p: &Painter, deck: Rect, accent: Color32) {
    let point = |x, y| deck.lerp_inside(vec2(x, y));
    let radius = deck.width().min(deck.height()) * 0.06;
    let foot = point(0.50, 0.79);
    for x in [0.13, 0.49, 0.87] {
        let wheel = point(x, 0.93);
        p.line_segment([foot, wheel], Stroke::new(radius.max(1.0), GLASS));
        p.circle_filled(wheel, radius, GLASS);
    }
    let tube = area(deck, 0.29, 0.26, 0.71, 0.76);
    p.rect_filled(tube, radius, Color32::from_rgb(193, 210, 213));
    p.rect_stroke(tube, radius, Stroke::new(1.2_f32, GLASS));
    p.rect_filled(area(tube, 0.13, 0.08, 0.26, 0.86), radius, LIGHT_STEEL);
    p.rect_filled(area(deck, 0.46, 0.04, 0.53, 0.28), 0.7, STEEL);
    for (x, y) in [(0.19, 0.16), (0.79, 0.13)] {
        p.line_segment([point(0.5, 0.26), point(x, y)], Stroke::new(1.2_f32, GLASS));
        p.circle_filled(point(x, y), radius * 0.7, GLASS);
    }
    for y in [0.24, 0.73] {
        p.rect_filled(area(deck, 0.22, y, 0.78, y + 0.07), radius, GLASS);
    }
    p.rect_filled(area(deck, 0.39, 0.60, 0.60, 0.67), 0.8, accent);
}

fn draw_rack(p: &Painter, deck: Rect, kind: EquipmentArchetype) {
    for (row, color) in [
        (0.14, Color32::from_rgb(227, 191, 73)),
        (0.55, Color32::from_rgb(50, 102, 163)),
    ] {
        for x in [0.10, 0.36, 0.62] {
            let tray = area(deck, x, row, x + 0.22, row + 0.22);
            if kind == EquipmentArchetype::GlasswareRack {
                let glass = Color32::from_rgb(198, 221, 226);
                for col in [0.08, 0.40, 0.72] {
                    let jar = area(tray, col, 0.17, col + 0.21, 0.98);
                    p.rect_filled(jar, 1.5, glass);
                    p.rect_stroke(jar, 1.5, Stroke::new(0.8_f32, GLASS));
                    p.rect_filled(area(tray, col + 0.03, 0.06, col + 0.18, 0.2), 0.4, GLASS);
                }
                continue;
            }
            if kind == EquipmentArchetype::SupplyRack {
                p.rect_filled(tray, 2.5, if row < 0.5 { LIGHT_STEEL } else { STEEL });
                p.rect_filled(
                    area(tray, 0.08, 0.04, 0.92, 0.19),
                    0.5,
                    if row < 0.5 {
                        Color32::from_rgb(167, 65, 52)
                    } else {
                        GLASS
                    },
                );
                continue;
            }
            let color = if kind == EquipmentArchetype::PartsBinRack {
                Color32::from_rgb(47, 95, 157)
            } else {
                color
            };
            p.rect_filled(tray, 1.5, color);
            p.rect_filled(
                area(tray, 0.09, 0.08, 0.91, 0.55),
                1.0,
                color.gamma_multiply(0.64),
            );
        }
        p.rect_filled(
            area(deck, 0.05, row + 0.22, 0.93, row + 0.28),
            0.0,
            LIGHT_STEEL,
        );
    }
    for x in [0.04, 0.91] {
        p.rect_filled(area(deck, x, 0.06, x + 0.035, 0.93), 0.0, STEEL);
    }
}

fn draw_lab_bench(p: &Painter, deck: Rect, accent: Color32) {
    let top = Color32::from_rgb(210, 210, 200);
    p.rect_filled(area(deck, 0.01, 0.08, 0.99, 0.94), 2.0, top);
    let bays = (deck.width() / deck.height() * 1.25)
        .round()
        .clamp(3.0, 13.0) as usize;
    for i in 0..bays {
        let x = (i as f32 + 0.08) / bays as f32;
        let bay = area(deck, x, 0.12, (i as f32 + 0.93) / bays as f32, 0.91);
        if i % 3 != 1 {
            p.rect_filled(area(bay, 0.02, 0.71, 0.98, 0.98), 0.6, LIGHT_STEEL);
            p.rect_filled(area(bay, 0.25, 0.74, 0.62, 0.78), 0.4, GLASS);
        }
        let device = area(
            bay,
            0.12,
            if i % 2 == 0 { 0.07 } else { 0.47 },
            0.75,
            if i % 2 == 0 { 0.40 } else { 0.73 },
        );
        p.rect_filled(device, 1.5, if i % 3 == 0 { GLASS } else { STEEL });
        p.rect_filled(area(device, 0.18, 0.18, 0.71, 0.53), 0.5, accent);
        p.rect_filled(area(bay, 0.05, 0.36, 0.10, 0.53), 0.2, GLASS);
    }
    p.rect_filled(area(deck, 0.03, 0.40, 0.93, 0.45), 0.5, STEEL);
    p.rect_filled(area(deck, 0.945, 0.19, 0.985, 0.60), 0.8, GLASS);
}

fn draw_sink(p: &Painter, deck: Rect) {
    p.rect_filled(area(deck, 0.04, 0.14, 0.96, 0.86), 2.0, LIGHT_STEEL);
    p.rect_filled(area(deck, 0.12, 0.25, 0.54, 0.78), 2.0, GLASS);
    for x in [0.63, 0.72, 0.81] {
        p.rect_filled(area(deck, x, 0.32, x + 0.025, 0.70), 0.0, STEEL);
    }
    p.rect_filled(area(deck, 0.33, 0.14, 0.38, 0.41), 1.0, STEEL);
}
