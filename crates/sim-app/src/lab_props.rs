use crate::sprites::{CanvasXform, hex_rgba};
use eframe::egui::{self, Align2, Color32, FontId, Rounding, Stroke};
use sim_core::scenario::StationKind;
use sim_core::spatial::TileKind;
use sim_core::view::WorldView;
use std::collections::BTreeSet;

fn compute_blocked_prop_tiles(view: &WorldView) -> BTreeSet<(u16, u16)> {
    let mut blocked = BTreeSet::new();
    let w = view.map.width as usize;
    let h = view.map.height as usize;

    for st in &view.stations {
        for p in &st.footprint {
            blocked.insert((p.x, p.y));
        }
        blocked.insert((st.entry_pos.x, st.entry_pos.y));
    }

    for y in 0..h {
        for x in 0..w {
            let t = view.map.tiles[y * w + x];
            if matches!(t, TileKind::Door | TileKind::Wall | TileKind::Outdoor) {
                blocked.insert((x as u16, y as u16));
                if t == TileKind::Door {
                    for (dx, dy) in [(0i32, -1i32), (1, 0), (0, 1), (-1, 0)] {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 {
                            blocked.insert((nx as u16, ny as u16));
                        }
                    }
                }
            }
        }
    }
    blocked
}

fn tile_free(blocked: &BTreeSet<(u16, u16)>, x: u16, y: u16, w: u16, h: u16) -> bool {
    for dy in 0..h {
        for dx in 0..w {
            if blocked.contains(&(x + dx, y + dy)) {
                return false;
            }
        }
    }
    true
}

pub fn draw_room_props(
    painter: &egui::Painter,
    xf: CanvasXform,
    view: &WorldView,
    tile_px: f32,
    anim_phase: f32,
) {
    let blocked = compute_blocked_prop_tiles(view);

    for room in &view.map.rooms {
        let role = room.role_kind.as_deref().unwrap_or(room.room_id.as_str());
        let rx = room.x;
        let ry = room.y;
        let rw = room.width;
        let rh = room.height;
        if rw == 0 || rh == 0 {
            continue;
        }

        match role {
            "materials_room" | "cold_storage" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_ult_freezer_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 4.0,
                        (ry as f32) * tile_px + 4.0,
                        tile_px - 8.0,
                        anim_phase,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry, 1, 1) {
                    draw_buffer_tank_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 5.0,
                        (ry as f32) * tile_px + 5.0,
                        tile_px - 10.0,
                    );
                }
                if tile_free(&blocked, rx, ry + rh - 1, 1, 1) {
                    draw_ln2_dewar_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 6.0,
                        ((ry + rh - 1) as f32) * tile_px + 6.0,
                        tile_px - 12.0,
                    );
                }
            }
            "prep_room" | "prep_lab" => {
                if rw >= 5 && tile_free(&blocked, rx + rw - 2, ry, 2, 1) {
                    draw_biosafety_hood_prop(
                        painter,
                        xf,
                        ((rx + rw - 2) as f32) * tile_px + 3.0,
                        (ry as f32) * tile_px + 3.0,
                        tile_px * 2.0 - 6.0,
                        tile_px - 6.0,
                    );
                } else if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_bench_centrifuge_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 6.0,
                        (ry as f32) * tile_px + 6.0,
                        tile_px - 12.0,
                    );
                }
                if tile_free(&blocked, rx, ry + rh - 1, 1, 1) {
                    draw_lab_stool_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 10.0,
                        ((ry + rh - 1) as f32) * tile_px + 10.0,
                        tile_px - 20.0,
                    );
                }
            }
            "chrom_room" | "purification_lab" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_mobile_phase_rack_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 4.0,
                        (ry as f32) * tile_px + 4.0,
                        tile_px - 8.0,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry, 1, 1) {
                    draw_waste_carboy_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 6.0,
                        (ry as f32) * tile_px + 5.0,
                        tile_px - 12.0,
                    );
                }
            }
            "analytics_room" | "analytics_lab" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_nitrogen_tower_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 5.0,
                        (ry as f32) * tile_px + 4.0,
                        tile_px - 10.0,
                        anim_phase,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry + rh - 1, 1, 1) {
                    draw_eln_desk_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 4.0,
                        ((ry + rh - 1) as f32) * tile_px + 5.0,
                        tile_px - 8.0,
                    );
                }
            }
            "archive_room" => {
                if tile_free(&blocked, rx + rw - 1, ry, 1, 1) {
                    draw_eln_desk_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 4.0,
                        (ry as f32) * tile_px + 5.0,
                        tile_px - 8.0,
                    );
                }
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_ln2_dewar_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 6.0,
                        (ry as f32) * tile_px + 6.0,
                        tile_px - 12.0,
                    );
                }
            }
            "cleaning_room" => {
                if tile_free(&blocked, rx, ry + rh - 1, 1, 1) {
                    draw_autoclave_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 3.0,
                        ((ry + rh - 1) as f32) * tile_px + 3.0,
                        tile_px - 6.0,
                        anim_phase,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry + rh - 1, 1, 1) {
                    draw_milli_q_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 5.0,
                        ((ry + rh - 1) as f32) * tile_px + 4.0,
                        tile_px - 10.0,
                    );
                }
            }
            "cafeteria_room" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_potted_plant_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 7.0,
                        (ry as f32) * tile_px + 7.0,
                        tile_px - 14.0,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry, 1, 1) {
                    draw_water_cooler_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 7.0,
                        (ry as f32) * tile_px + 5.0,
                        tile_px - 14.0,
                    );
                }
            }
            "lounge_room" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_bookshelf_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 4.0,
                        (ry as f32) * tile_px + 4.0,
                        tile_px - 8.0,
                    );
                }
                if tile_free(&blocked, rx + rw - 1, ry, 1, 1) {
                    draw_potted_plant_prop(
                        painter,
                        xf,
                        ((rx + rw - 1) as f32) * tile_px + 7.0,
                        (ry as f32) * tile_px + 7.0,
                        tile_px - 14.0,
                    );
                }
            }
            "lobby_room" => {
                if tile_free(&blocked, rx, ry, 1, 1) {
                    draw_potted_plant_prop(
                        painter,
                        xf,
                        (rx as f32) * tile_px + 7.0,
                        (ry as f32) * tile_px + 7.0,
                        tile_px - 14.0,
                    );
                }
            }
            "corridor" if xf.zoom >= 0.45 => {
                let badge = xf.rect(
                    ((rx + 1) as f32) * tile_px,
                    (ry as f32) * tile_px + 3.0,
                    58.0,
                    12.0,
                );
                painter.rect_filled(badge, Rounding::same(xf.s(2.0)), hex_rgba(15, 23, 32, 115));
                painter.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    "+15 Pa CLEAN",
                    FontId::monospace((xf.s(7.5)).clamp(6.0, 11.0)),
                    Color32::from_rgb(0x86, 0xef, 0xac),
                );
                if rw >= 4 {
                    let mid_y = ((ry as f32) + (rh as f32) * 0.5) * tile_px;
                    painter.text(
                        xf.pt(((rx + rw - 3) as f32) * tile_px + 6.0, mid_y),
                        Align2::LEFT_CENTER,
                        "FLOW >>",
                        FontId::monospace((xf.s(9.0)).clamp(6.5, 13.0)),
                        hex_rgba(255, 255, 255, 42),
                    );
                }
            }
            _ => {}
        }
    }

    for st in &view.stations {
        if !matches!(
            st.kind,
            StationKind::BufferPrep | StationKind::Prep | StationKind::Analytics
        ) {
            continue;
        }
        let sx = (st.entry_pos.x as f32) * tile_px + tile_px - 12.0;
        let sy = (st.entry_pos.y as f32) * tile_px + tile_px - 12.0;
        let pt = xf.pt(sx, sy);
        painter.circle_filled(pt, xf.s(4.5), hex_rgba(51, 65, 85, 128));
        painter.circle_stroke(
            pt,
            xf.s(4.5),
            Stroke::new(xf.s(1.0).max(0.7), hex_rgba(148, 163, 184, 140)),
        );
    }
}

fn draw_ult_freezer_prop(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    s: f32,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x + 2.0, y + 3.0, s, s),
        Rounding::same(xf.s(4.0)),
        hex_rgba(15, 23, 32, 72),
    );
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0xd9, 0xe2, 0xea),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(4.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x4b, 0x5a, 0x67)),
    );
    let led = xf.rect(x + 4.0, y + 4.0, s - 8.0, 7.0);
    painter.rect_filled(led, 0.0, Color32::from_rgb(0x16, 0x20, 0x2a));
    if xf.zoom >= 0.45 {
        painter.text(
            led.center(),
            Align2::CENTER_CENTER,
            "-80C",
            FontId::monospace((xf.s(6.5)).clamp(5.5, 10.0)),
            if (anim_phase * 2.0).sin() > -0.7 {
                Color32::from_rgb(0x4a, 0xde, 0x80)
            } else {
                Color32::from_rgb(0x22, 0xc5, 0x5e)
            },
        );
    }
    painter.rect_filled(
        xf.rect(x + s - 7.0, y + 14.0, 3.0, (s - 19.0).max(2.0)),
        0.0,
        Color32::from_rgb(0x64, 0x74, 0x8b),
    );
}

fn draw_buffer_tank_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = s * 0.5;
    let cx = x + r;
    let cy = y + r;
    painter.circle_filled(xf.pt(cx + 2.0, cy + 3.0), xf.s(r), hex_rgba(15, 23, 32, 66));
    let c = xf.pt(cx, cy);
    painter.circle_filled(c, xf.s(r), Color32::from_rgb(0xcb, 0xd5, 0xe1));
    painter.circle_stroke(
        c,
        xf.s(r),
        Stroke::new(xf.s(1.3).max(0.8), Color32::from_rgb(0x47, 0x55, 0x69)),
    );
    painter.circle_filled(c, xf.s(r * 0.56), Color32::from_rgb(0x7d, 0xd3, 0xfc));
    painter.circle_filled(c, xf.s(r * 0.2), Color32::from_rgb(0x1e, 0x29, 0x3b));
}

fn draw_ln2_dewar_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = s * 0.5;
    let c = xf.pt(x + r, y + r);
    painter.circle_filled(c, xf.s(r), Color32::from_rgb(0x94, 0xa3, 0xb8));
    painter.circle_stroke(
        c,
        xf.s(r),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x33, 0x41, 0x55)),
    );
    painter.circle_filled(c, xf.s(r * 0.42), Color32::from_rgb(0x02, 0x84, 0xc7));
}

fn draw_biosafety_hood_prop(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    painter.rect_filled(
        xf.rect(x + 2.0, y + 3.0, w, h),
        Rounding::same(xf.s(4.0)),
        hex_rgba(15, 23, 32, 72),
    );
    let r = xf.rect(x, y, w, h);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0xcb, 0xd5, 0xe1),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(4.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x47, 0x55, 0x69)),
    );
    painter.rect_filled(
        xf.rect(x + 5.0, y + 5.0, w - 10.0, h - 11.0),
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0xdb, 0xea, 0xfe),
    );
    painter.rect_filled(
        xf.rect(x + 8.0, y + 7.0, w - 16.0, 2.5),
        0.0,
        Color32::from_rgb(0x38, 0xbd, 0xf8),
    );
    if xf.zoom >= 0.48 {
        painter.text(
            xf.pt(x + w * 0.5, y + h - 7.0),
            Align2::CENTER_CENTER,
            "BSC-II",
            FontId::monospace((xf.s(7.0)).clamp(6.0, 11.0)),
            Color32::from_rgb(0x1e, 0x29, 0x3b),
        );
    }
}

fn draw_bench_centrifuge_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0xdc, 0xe4, 0xec),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(4.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x52, 0x60, 0x6c)),
    );
    painter.circle_filled(
        xf.pt(x + s * 0.5, y + s * 0.5),
        xf.s(s * 0.28),
        Color32::from_rgb(0x33, 0x41, 0x55),
    );
}

fn draw_mobile_phase_rack_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    painter.rect_filled(
        xf.rect(x, y, s, s),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x64, 0x74, 0x8b),
    );
    let cols = [
        Color32::from_rgb(0xba, 0xe6, 0xfd),
        Color32::from_rgb(0xfd, 0xe6, 0x8a),
        Color32::from_rgb(0xa7, 0xf3, 0xd0),
        Color32::from_rgb(0xfe, 0xcd, 0xd3),
    ];
    for (i, col) in cols.into_iter().enumerate() {
        let bx = x + 4.0 + ((i % 2) as f32) * (s * 0.44);
        let by = y + 4.0 + ((i / 2) as f32) * (s * 0.44);
        let bp = xf.pt(bx + 5.0, by + 5.0);
        painter.circle_filled(bp, xf.s(4.5), col);
        painter.circle_filled(bp, xf.s(1.8), Color32::from_rgb(0x1e, 0x29, 0x3b));
    }
}

fn draw_waste_carboy_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0xe2, 0xe8, 0xf0),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(4.0)),
        Stroke::new(xf.s(1.4).max(0.9), Color32::from_rgb(0xb4, 0x53, 0x09)),
    );
    painter.rect_filled(
        xf.rect(x + 4.0, y + s * 0.48, s - 8.0, s * 0.36),
        0.0,
        Color32::from_rgb(0xf5, 0x9e, 0x0b),
    );
}

fn draw_nitrogen_tower_prop(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    s: f32,
    anim_phase: f32,
) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x47, 0x55, 0x69),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(3.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x1e, 0x29, 0x3b)),
    );
    painter.circle_filled(
        xf.pt(x + s * 0.35, y + s * 0.35),
        xf.s(3.0),
        if (anim_phase * 3.0).sin() > 0.0 {
            Color32::from_rgb(0x38, 0xbd, 0xf8)
        } else {
            Color32::from_rgb(0x0e, 0xa5, 0xe9)
        },
    );
    painter.rect_filled(
        xf.rect(x + 4.0, y + s - 7.0, s - 8.0, 3.0),
        0.0,
        Color32::from_rgb(0xe2, 0xe8, 0xf0),
    );
}

fn draw_eln_desk_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s * 0.72);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0xa8, 0x9f, 0x91),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(2.0)),
        Stroke::new(xf.s(1.1).max(0.8), Color32::from_rgb(0x57, 0x53, 0x4e)),
    );
    painter.rect_filled(
        xf.rect(x + 3.0, y + 3.0, s * 0.4, 7.0),
        0.0,
        Color32::from_rgb(0x0f, 0x17, 0x2a),
    );
    painter.rect_filled(
        xf.rect(x + s * 0.52, y + 3.0, s * 0.4, 7.0),
        0.0,
        Color32::from_rgb(0x0f, 0x17, 0x2a),
    );
    painter.rect_filled(
        xf.rect(x + 4.0, y + 5.0, s * 0.32, 2.0),
        0.0,
        Color32::from_rgb(0x38, 0xbd, 0xf8),
    );
    painter.rect_filled(
        xf.rect(x + s * 0.56, y + 5.0, s * 0.32, 2.0),
        0.0,
        Color32::from_rgb(0x34, 0xd3, 0x99),
    );
}

fn draw_autoclave_prop(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    s: f32,
    anim_phase: f32,
) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0xcb, 0xd5, 0xe1),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(4.0)),
        Stroke::new(xf.s(1.3).max(0.8), Color32::from_rgb(0x47, 0x55, 0x69)),
    );
    painter.circle_filled(
        xf.pt(x + s * 0.5, y + s * 0.5),
        xf.s(s * 0.3),
        Color32::from_rgb(0x64, 0x74, 0x8b),
    );
    painter.line_segment(
        [
            xf.pt(x + s * 0.3, y + s * 0.5),
            xf.pt(x + s * 0.7, y + s * 0.5),
        ],
        Stroke::new(xf.s(1.4).max(0.9), Color32::from_rgb(0xe2, 0xe8, 0xf0)),
    );
    painter.circle_filled(
        xf.pt(x + 6.0, y + 6.0),
        xf.s(2.2),
        if (anim_phase * 2.5).sin() > 0.0 {
            Color32::from_rgb(0xf5, 0x9e, 0x0b)
        } else {
            Color32::from_rgb(0x92, 0x40, 0x0e)
        },
    );
}

fn draw_milli_q_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0xe0, 0xf2, 0xfe),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(3.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x03, 0x69, 0xa1)),
    );
    painter.rect_filled(
        xf.rect(x + 4.0, y + 4.0, s - 8.0, 5.0),
        0.0,
        Color32::from_rgb(0x0e, 0xa5, 0xe9),
    );
}

fn draw_potted_plant_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = s * 0.5;
    let cx = x + r;
    let cy = y + r;
    painter.circle_filled(
        xf.pt(cx, cy),
        xf.s(r * 0.78),
        Color32::from_rgb(0x92, 0x40, 0x0e),
    );
    for i in 0..5 {
        let a = (i as f32) * std::f32::consts::TAU / 5.0;
        painter.circle_filled(
            xf.pt(cx + a.cos() * r * 0.42, cy + a.sin() * r * 0.42),
            xf.s(r * 0.44),
            Color32::from_rgb(0x16, 0xa3, 0x4a),
        );
    }
    painter.circle_filled(
        xf.pt(cx, cy),
        xf.s(r * 0.32),
        Color32::from_rgb(0x4a, 0xde, 0x80),
    );
}

fn draw_water_cooler_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0xe2, 0xe8, 0xf0),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(3.0)),
        Stroke::new(xf.s(1.1).max(0.8), Color32::from_rgb(0x47, 0x55, 0x69)),
    );
    painter.circle_filled(
        xf.pt(x + s * 0.5, y + s * 0.5),
        xf.s(s * 0.28),
        Color32::from_rgb(0x38, 0xbd, 0xf8),
    );
}

fn draw_bookshelf_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let r = xf.rect(x, y, s, s * 0.75);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x78, 0x35, 0x0f),
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(2.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x45, 0x1a, 0x03)),
    );
    let spines = [
        Color32::from_rgb(0x60, 0xa5, 0xfa),
        Color32::from_rgb(0xf5, 0x9e, 0x0b),
        Color32::from_rgb(0x34, 0xd3, 0x99),
        Color32::from_rgb(0xf4, 0x72, 0xb6),
    ];
    for (i, col) in spines.into_iter().enumerate() {
        painter.rect_filled(
            xf.rect(
                x + 3.0 + (i as f32) * ((s - 6.0) * 0.25),
                y + 3.0,
                4.0,
                s * 0.52,
            ),
            0.0,
            col,
        );
    }
}

fn draw_lab_stool_prop(painter: &egui::Painter, xf: CanvasXform, x: f32, y: f32, s: f32) {
    let c = xf.pt(x + s * 0.5, y + s * 0.5);
    painter.circle_filled(c, xf.s(s * 0.45), Color32::from_rgb(0x33, 0x41, 0x55));
    painter.circle_stroke(
        c,
        xf.s(s * 0.45),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x94, 0xa3, 0xb8)),
    );
}
