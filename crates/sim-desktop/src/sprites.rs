use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke,
    epaint::{CubicBezierShape, EllipseShape, PathShape, QuadraticBezierShape},
};
use sim_core::scenario::StationKind;
use sim_core::spatial::Orientation;
use sim_core::view::{StationView, ToolView, WorkerView};

#[derive(Clone, Copy)]
pub struct CanvasXform {
    pub origin: Pos2,
    pub zoom: f32,
}

impl CanvasXform {
    pub fn pt(self, wx: f32, wy: f32) -> Pos2 {
        egui::pos2(
            self.origin.x + wx * self.zoom,
            self.origin.y + wy * self.zoom,
        )
    }

    pub fn rect(self, wx: f32, wy: f32, ww: f32, wh: f32) -> Rect {
        Rect::from_min_size(self.pt(wx, wy), egui::vec2(ww * self.zoom, wh * self.zoom))
    }

    pub fn s(self, v: f32) -> f32 {
        v * self.zoom
    }
}

pub fn hex_rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn draw_dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke, dash: f32, gap: f32) {
    let pts = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for seg in pts.windows(2) {
        painter.add(egui::Shape::dashed_line(seg, stroke, dash, gap));
    }
}

pub fn draw_dashed_line(
    painter: &egui::Painter,
    pts: &[Pos2],
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    painter.add(egui::Shape::dashed_line(pts, stroke, dash, gap));
}

pub fn draw_bevel_wall_tile(
    painter: &egui::Painter,
    xf: CanvasXform,
    px: f32,
    py: f32,
    size: f32,
    wall_below: bool,
) {
    let base = xf.rect(px, py, size, size);
    painter.rect_filled(base, 0.0, Color32::from_rgb(0x8d, 0x9a, 0xa4));

    // Top + left light bevels
    painter.rect_filled(
        xf.rect(px, py, size, 3.0),
        0.0,
        Color32::from_rgb(0xac, 0xb7, 0xc0),
    );
    painter.rect_filled(
        xf.rect(px, py, 3.0, size),
        0.0,
        Color32::from_rgb(0xac, 0xb7, 0xc0),
    );

    // Right shadow
    painter.rect_filled(
        xf.rect(px + size - 3.0, py, 3.0, size),
        0.0,
        Color32::from_rgb(0x6c, 0x79, 0x83),
    );

    // Front baseboard (2.5D depth)
    let skirt_h = if wall_below {
        4.0
    } else {
        (size * 0.24).round().max(8.0)
    };
    let skirt_col = if wall_below {
        Color32::from_rgb(0x74, 0x81, 0x8c)
    } else {
        Color32::from_rgb(0x56, 0x63, 0x6e)
    };
    painter.rect_filled(
        xf.rect(px, py + size - skirt_h, size, skirt_h),
        0.0,
        skirt_col,
    );

    painter.rect_stroke(
        base,
        0.0,
        Stroke::new(xf.s(1.0).max(0.75), Color32::from_rgb(0x46, 0x52, 0x5c)),
    );
}

pub fn draw_sliding_door_tile(
    painter: &egui::Painter,
    xf: CanvasXform,
    px: f32,
    py: f32,
    size: f32,
    horizontal_wall: bool,
    open_ratio: f32,
) {
    let floor = xf.rect(px, py, size, size);
    painter.rect_filled(floor, 0.0, Color32::from_rgb(0x95, 0xa3, 0xad));
    painter.rect_stroke(floor, 0.0, Stroke::new(0.8_f32, hex_rgba(30, 41, 59, 72)));

    let clamped = open_ratio.clamp(0.0, 1.0);
    let glass = hex_rgba(213, 234, 246, 200);
    let leaf_stroke = Stroke::new(xf.s(1.1).max(0.8), Color32::from_rgb(0x5b, 0x74, 0x87));
    let led_col = if clamped > 0.2 {
        Color32::from_rgb(0x4a, 0xde, 0x80)
    } else {
        Color32::from_rgb(0x38, 0xbd, 0xf8)
    };

    if horizontal_wall {
        painter.rect_filled(
            xf.rect(px + 4.0, py + size * 0.46, size - 8.0, 3.0),
            0.0,
            Color32::from_rgb(0x64, 0x74, 0x8b),
        );
        painter.rect_filled(
            xf.rect(px, py + 4.0, 5.0, size - 8.0),
            0.0,
            Color32::from_rgb(0x4b, 0x58, 0x63),
        );
        painter.rect_filled(
            xf.rect(px + size - 5.0, py + 4.0, 5.0, size - 8.0),
            0.0,
            Color32::from_rgb(0x4b, 0x58, 0x63),
        );

        let full_span = size - 10.0;
        let leaf_w = ((full_span / 2.0) * (1.0 - clamped * 0.78)).max(3.0);
        let l1 = xf.rect(px + 5.0, py + size * 0.32, leaf_w, size * 0.36);
        let l2 = xf.rect(
            px + size - 5.0 - leaf_w,
            py + size * 0.32,
            leaf_w,
            size * 0.36,
        );
        painter.rect_filled(l1, 0.0, glass);
        painter.rect_filled(l2, 0.0, glass);
        painter.rect_stroke(l1, 0.0, leaf_stroke);
        painter.rect_stroke(l2, 0.0, leaf_stroke);
        painter.rect_filled(
            xf.rect(px + size * 0.5 - 2.0, py + 2.0, 4.0, 2.5),
            0.0,
            led_col,
        );
    } else {
        painter.rect_filled(
            xf.rect(px + size * 0.46, py + 4.0, 3.0, size - 8.0),
            0.0,
            Color32::from_rgb(0x64, 0x74, 0x8b),
        );
        painter.rect_filled(
            xf.rect(px + 4.0, py, size - 8.0, 5.0),
            0.0,
            Color32::from_rgb(0x4b, 0x58, 0x63),
        );
        painter.rect_filled(
            xf.rect(px + 4.0, py + size - 5.0, size - 8.0, 5.0),
            0.0,
            Color32::from_rgb(0x4b, 0x58, 0x63),
        );

        let full_span = size - 10.0;
        let leaf_h = ((full_span / 2.0) * (1.0 - clamped * 0.78)).max(3.0);
        let l1 = xf.rect(px + size * 0.32, py + 5.0, size * 0.36, leaf_h);
        let l2 = xf.rect(
            px + size * 0.32,
            py + size - 5.0 - leaf_h,
            size * 0.36,
            leaf_h,
        );
        painter.rect_filled(l1, 0.0, glass);
        painter.rect_filled(l2, 0.0, glass);
        painter.rect_stroke(l1, 0.0, leaf_stroke);
        painter.rect_stroke(l2, 0.0, leaf_stroke);
        painter.rect_filled(
            xf.rect(px + 2.0, py + size * 0.5 - 2.0, 2.5, 4.0),
            0.0,
            led_col,
        );
    }
}

pub fn draw_nameplate(
    painter: &egui::Painter,
    xf: CanvasXform,
    cx: f32,
    cy: f32,
    text: &str,
    bg_color: Color32,
) {
    if xf.zoom < 0.36 {
        return;
    }
    let char_w = text
        .chars()
        .map(|c| if c.is_ascii() { 6.2 } else { 10.2 })
        .sum::<f32>();
    let w = (char_w + 14.0).max(36.0);
    let h = 16.0;
    let r = xf.rect(cx - w * 0.5, cy - h * 0.5, w, h);
    painter.rect_filled(r, Rounding::same(xf.s(2.0).max(1.0)), bg_color);
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(2.0).max(1.0)),
        Stroke::new(xf.s(1.0).max(0.75), hex_rgba(255, 255, 255, 56)),
    );
    painter.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional((xf.s(10.5)).clamp(7.5, 16.0)),
        Color32::from_rgb(0xf8, 0xfa, 0xfc),
    );
}

pub fn draw_pill_tag(
    painter: &egui::Painter,
    xf: CanvasXform,
    cx: f32,
    cy: f32,
    text: &str,
    bg: Color32,
    fg: Color32,
) {
    let char_w = text
        .chars()
        .map(|c| if c.is_ascii() { 5.8 } else { 9.5 })
        .sum::<f32>();
    let w = char_w + 12.0;
    let r = xf.rect(cx - w * 0.5, cy - 8.0, w, 15.0);
    painter.rect_filled(r, Rounding::same(xf.s(2.0).max(1.0)), bg);
    painter.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional((xf.s(9.5)).clamp(7.5, 14.0)),
        fg,
    );
}

fn is_processing_kind(k: StationKind) -> bool {
    matches!(
        k,
        StationKind::BufferPrep
            | StationKind::Prep
            | StationKind::Centrifuge
            | StationKind::Chromatography
            | StationKind::Tff
            | StationKind::Analytics
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_station_sprite(
    painter: &egui::Painter,
    xf: CanvasXform,
    st: &StationView,
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    is_selected: bool,
    is_kind_highlighted: bool,
    shelf_ratio: f32,
    tools: &[ToolView],
    anim_phase: f32,
) {
    let alpha_scale: f32 = if st.availability == sim_core::scenario::StationAvailability::Standby {
        0.84
    } else {
        1.0
    };
    let tint = |c: Color32| {
        if alpha_scale >= 0.99 {
            c
        } else {
            Color32::from_rgba_unmultiplied(
                c.r(),
                c.g(),
                c.b(),
                ((c.a() as f32) * alpha_scale) as u8,
            )
        }
    };

    // Drop shadow
    painter.rect_filled(
        xf.rect(bx + 2.0, by + 5.0, bw, bh),
        Rounding::same(xf.s(7.0)),
        hex_rgba(15, 23, 32, 72),
    );

    let front_lip = (bh * 0.14).round().max(6.0);
    let chassis_fill = if st.faulted {
        Color32::from_rgb(0x5b, 0x3b, 0x3d)
    } else if st.availability == sim_core::scenario::StationAvailability::Draining {
        Color32::from_rgb(0x8e, 0x96, 0x9e)
    } else if matches!(st.kind, StationKind::Cafeteria | StationKind::Lounge) {
        Color32::from_rgb(0xd9, 0xd2, 0xc5)
    } else {
        Color32::from_rgb(0xcf, 0xd8, 0xdf)
    };
    let front_fill = if st.faulted {
        Color32::from_rgb(0x42, 0x27, 0x28)
    } else if st.availability == sim_core::scenario::StationAvailability::Draining {
        Color32::from_rgb(0x63, 0x6c, 0x74)
    } else if matches!(st.kind, StationKind::Cafeteria | StationKind::Lounge) {
        Color32::from_rgb(0x8f, 0x83, 0x70)
    } else {
        Color32::from_rgb(0x7b, 0x89, 0x94)
    };

    let outer_rect = xf.rect(bx, by, bw, bh);
    painter.rect_filled(outer_rect, Rounding::same(xf.s(6.0)), tint(front_fill));
    painter.rect_filled(
        xf.rect(bx + 1.0, by + 1.0, bw - 2.0, bh - front_lip),
        Rounding::same(xf.s(5.0)),
        tint(chassis_fill),
    );

    let border_col = if is_selected {
        Color32::from_rgb(0xfa, 0xcc, 0x15)
    } else if is_kind_highlighted {
        Color32::from_rgb(0x38, 0xbd, 0xf8)
    } else {
        Color32::from_rgb(0x56, 0x63, 0x6e)
    };
    let border_w = xf.s(if is_selected {
        2.6
    } else if is_kind_highlighted {
        2.0
    } else {
        1.3
    });
    if st.availability == sim_core::scenario::StationAvailability::Draining {
        draw_dashed_rect(
            painter,
            outer_rect,
            Stroke::new(border_w, tint(border_col)),
            xf.s(5.0).max(2.0),
            xf.s(3.0).max(2.0),
        );
    } else {
        painter.rect_stroke(
            outer_rect,
            Rounding::same(xf.s(6.0)),
            Stroke::new(border_w, tint(border_col)),
        );
    }

    let ix = bx + 6.0;
    let iy = by + 6.0;
    let iw = bw - 12.0;
    let ih = (bh - front_lip - 10.0).max(6.0);
    let active_run = matches!(st.slot_kind.as_str(), "manual_loading" | "auto_running");

    match st.kind {
        StationKind::Storage => draw_storage_interior(painter, xf, ix, iy, iw, ih, shelf_ratio),
        StationKind::BufferPrep => {
            draw_buffer_prep_interior(painter, xf, ix, iy, iw, ih, active_run, anim_phase)
        }
        StationKind::Prep => draw_prep_interior(
            painter,
            xf,
            ix,
            iy,
            iw,
            ih,
            st.slot_kind == "manual_loading",
            active_run,
            anim_phase,
        ),
        StationKind::Centrifuge => {
            draw_centrifuge_interior(painter, xf, ix, iy, iw, ih, active_run, anim_phase)
        }
        StationKind::Chromatography => {
            draw_chrom_interior(painter, xf, ix, iy, iw, ih, active_run, anim_phase)
        }
        StationKind::Tff => draw_tff_interior(painter, xf, ix, iy, iw, ih, active_run, anim_phase),
        StationKind::Analytics => {
            draw_analytics_interior(painter, xf, ix, iy, iw, ih, active_run, anim_phase)
        }
        StationKind::Archive => {
            draw_archive_interior(painter, xf, ix, iy, iw, ih, st.archived_count)
        }
        StationKind::ToolDock => draw_cleaning_dock_interior(painter, xf, ix, iy, iw, ih, tools),
        StationKind::CampusGate => {
            draw_campus_gate_interior(painter, xf, ix, iy, iw, ih, anim_phase)
        }
        StationKind::Timeclock => draw_timeclock_interior(
            painter,
            xf,
            ix,
            iy,
            iw,
            ih,
            !st.facility_occupants.is_empty(),
            anim_phase,
        ),
        StationKind::Cafeteria => draw_cafeteria_interior(
            painter,
            xf,
            ix,
            iy,
            iw,
            ih,
            !st.facility_occupants.is_empty(),
            anim_phase,
        ),
        StationKind::Lounge => draw_lounge_interior(
            painter,
            xf,
            ix,
            iy,
            iw,
            ih,
            !st.facility_occupants.is_empty(),
            anim_phase,
        ),
        StationKind::Restroom => {
            draw_restroom_interior(painter, xf, ix, iy, iw, ih, st.facility_occupants.len())
        }
    }

    // Dirty bio-residue speckles & soap suds
    if matches!(
        st.cleanliness_kind.as_str(),
        "dirty" | "waiting_tool_return"
    ) {
        let stain = hex_rgba(120, 78, 32, 112);
        painter.circle_filled(xf.pt(bx + bw * 0.28, by + bh * 0.42), xf.s(6.0), stain);
        painter.circle_filled(xf.pt(bx + bw * 0.65, by + bh * 0.56), xf.s(4.5), stain);
        painter.circle_filled(xf.pt(bx + bw * 0.48, by + bh * 0.30), xf.s(3.5), stain);
    } else if st.cleanliness_kind == "cleaning_in_progress" {
        let sud = hex_rgba(224, 242, 254, 217);
        for i in 0..4 {
            let fi = i as f32;
            let ox = bx + bw * (0.25 + fi * 0.16) + (anim_phase * 4.0 + fi).sin() * 3.0;
            let oy = by + bh * 0.4 + (anim_phase * 3.0 + fi * 2.0).cos() * 3.0;
            painter.circle_filled(xf.pt(ox, oy), xf.s(2.8 + ((i % 2) as f32)), sud);
        }
    }

    if is_processing_kind(st.kind) {
        draw_factorio_lamp(painter, xf, bx + 11.0, by + 11.0, st);
        draw_factorio_output_hopper(painter, xf, bx + bw - 20.0, by + bh - front_lip - 20.0, st);
    }

    if matches!(
        st.availability,
        sim_core::scenario::StationAvailability::Standby
            | sim_core::scenario::StationAvailability::Draining
    ) {
        let tag = if st.availability == sim_core::scenario::StationAvailability::Standby {
            "备用"
        } else {
            "停接"
        };
        let tr = xf.rect(bx + bw - 34.0, by - 14.0, 32.0, 15.0);
        painter.rect_filled(tr, Rounding::same(xf.s(2.0)), hex_rgba(30, 41, 59, 224));
        painter.text(
            tr.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::proportional((xf.s(9.5)).clamp(7.5, 13.0)),
            if st.availability == sim_core::scenario::StationAvailability::Standby {
                Color32::from_rgb(0xcb, 0xd5, 0xe1)
            } else {
                Color32::from_rgb(0xfb, 0xbf, 0x24)
            },
        );
    }

    let plate_bg = if is_selected {
        Color32::from_rgb(0x03, 0x69, 0xa1)
    } else {
        Color32::from_rgb(0x3a, 0x48, 0x54)
    };
    draw_nameplate(
        painter,
        xf,
        bx + bw * 0.5,
        by + bh + 12.0,
        &st.name_zh,
        plate_bg,
    );
}

fn draw_storage_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    shelf_ratio: f32,
) {
    painter.rect_filled(
        xf.rect(x, y, w, h),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x52, 0x60, 0x6c),
    );
    let colors = [
        Color32::from_rgb(0xd9, 0x9b, 0x52),
        Color32::from_rgb(0x8e, 0xc5, 0xd6),
        Color32::from_rgb(0xe6, 0xc4, 0x7a),
        Color32::from_rgb(0x78, 0xb5, 0x9a),
        Color32::from_rgb(0x8e, 0xc5, 0xd6),
        Color32::from_rgb(0xe6, 0xc4, 0x7a),
        Color32::from_rgb(0xd9, 0x9b, 0x52),
        Color32::from_rgb(0x78, 0xb5, 0x9a),
    ];
    let cols = 4usize;
    let rows = 2usize;
    let gap = 4.0;
    let cell_w = ((w - gap * ((cols + 1) as f32)) / (cols as f32)).max(2.0);
    let cell_h = ((h - gap * ((rows + 1) as f32)) / (rows as f32)).max(2.0);
    let lit = ((shelf_ratio * 8.0).round() as i32).clamp(0, 8) as usize;

    let mut idx = 0usize;
    for r in 0..rows {
        for c in 0..cols {
            let cx = x + gap + (c as f32) * (cell_w + gap);
            let cy = y + gap + (r as f32) * (cell_h + gap);
            let has_stock = idx < lit;
            let fill = if has_stock {
                colors[idx % colors.len()]
            } else {
                Color32::from_rgb(0x3e, 0x4a, 0x54)
            };
            painter.rect_filled(
                xf.rect(cx, cy, cell_w, cell_h),
                Rounding::same(xf.s(2.0)),
                fill,
            );
            if has_stock && cell_w > 6.0 {
                painter.rect_filled(
                    xf.rect(cx + 2.0, cy + 2.0, cell_w - 4.0, 3.0),
                    0.0,
                    hex_rgba(255, 255, 255, 56),
                );
            }
            idx += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_buffer_prep_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    anim_phase: f32,
) {
    let sash = xf.rect(x + 2.0, y + 2.0, w * 0.56, h - 4.0);
    painter.rect_filled(
        sash,
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0xe0, 0xf2, 0xfe),
    );
    painter.rect_stroke(
        sash,
        Rounding::same(xf.s(3.0)),
        Stroke::new(xf.s(1.0), Color32::from_rgb(0x7d, 0xd3, 0xfc)),
    );

    let sx = x + w * 0.3;
    let sy = y + h * 0.54;
    painter.circle_filled(
        xf.pt(sx, sy),
        xf.s(w.min(h) * 0.25),
        if active {
            Color32::from_rgb(0xba, 0xe6, 0xfd)
        } else {
            Color32::from_rgb(0xcb, 0xd5, 0xe1)
        },
    );
    let ang = if active { anim_phase * 8.0 } else { 0.4 };
    painter.line_segment(
        [
            xf.pt(sx - ang.cos() * 5.0, sy - ang.sin() * 5.0),
            xf.pt(sx + ang.cos() * 5.0, sy + ang.sin() * 5.0),
        ],
        Stroke::new(xf.s(2.2), Color32::from_rgb(0x03, 0x69, 0xa1)),
    );

    let ph_rect = xf.rect(x + w * 0.64, y + 3.0, w * 0.33, h * 0.44);
    painter.rect_filled(
        ph_rect,
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x20, 0x2b, 0x36),
    );
    if xf.zoom >= 0.48 {
        painter.text(
            ph_rect.center(),
            Align2::CENTER_CENTER,
            "pH7.4",
            FontId::monospace((xf.s(7.0)).clamp(6.0, 12.0)),
            Color32::from_rgb(0x4a, 0xde, 0x80),
        );
    }
    painter.circle_filled(
        xf.pt(x + w * 0.74, y + h * 0.72),
        xf.s(4.5),
        Color32::from_rgb(0xf5, 0x9e, 0x0b),
    );
    painter.circle_filled(
        xf.pt(x + w * 0.88, y + h * 0.72),
        xf.s(4.5),
        Color32::from_rgb(0x38, 0xbd, 0xf8),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_prep_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    manual_loading: bool,
    active: bool,
    anim_phase: f32,
) {
    let mat_w = w * 0.46;
    let mat = xf.rect(x + 2.0, y + 2.0, mat_w, h - 4.0);
    painter.rect_filled(
        mat,
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0xee, 0xf4, 0xf7),
    );
    painter.rect_stroke(
        mat,
        Rounding::same(xf.s(3.0)),
        Stroke::new(xf.s(1.0), Color32::from_rgb(0xb9, 0xc7, 0xd1)),
    );

    let dish_r = mat_w.min(h) * 0.28;
    let dish_pt = xf.pt(x + 2.0 + mat_w * 0.5, y + h * 0.5);
    painter.circle_filled(
        dish_pt,
        xf.s(dish_r),
        if active {
            Color32::from_rgb(0xbb, 0xf7, 0xd0)
        } else {
            Color32::from_rgb(0xdb, 0xe7, 0xee)
        },
    );
    painter.circle_stroke(
        dish_pt,
        xf.s(dish_r),
        Stroke::new(xf.s(1.0), Color32::from_rgb(0x7c, 0x94, 0xa6)),
    );

    let pip_shift = if manual_loading {
        (anim_phase * 6.0).sin() * 4.0
    } else {
        0.0
    };
    painter.line_segment(
        [
            xf.pt(x + mat_w + 10.0 + pip_shift, y + 6.0),
            xf.pt(x + mat_w + 4.0 + pip_shift * 0.4, y + h - 8.0),
        ],
        Stroke::new(xf.s(2.6), Color32::from_rgb(0x33, 0x41, 0x55)),
    );

    let rack_x = x + w * 0.68;
    let rack_w = w * 0.28;
    painter.rect_filled(
        xf.rect(rack_x, y + 4.0, rack_w, h * 0.54),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x48, 0x58, 0x66),
    );
    let tube_cols = [
        Color32::from_rgb(0x38, 0xbd, 0xf8),
        Color32::from_rgb(0xf5, 0x9e, 0x0b),
        Color32::from_rgb(0x34, 0xd3, 0x99),
    ];
    let tube_w = ((rack_w - 8.0) / 3.0).max(3.0);
    for (i, col) in tube_cols.into_iter().enumerate() {
        painter.rect_filled(
            xf.rect(
                rack_x + 3.0 + (i as f32) * (tube_w + 1.5),
                y + 6.0,
                (tube_w - 1.0).max(1.5),
                h * 0.42,
            ),
            0.0,
            col,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_centrifuge_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    anim_phase: f32,
) {
    let cx = x + w * 0.4;
    let cy = y + h * 0.5;
    let r = (w * 0.34).min(h * 0.45);

    painter.circle_filled(
        xf.pt(cx, cy),
        xf.s(r + 2.0),
        Color32::from_rgb(0x33, 0x41, 0x55),
    );
    painter.circle_filled(
        xf.pt(cx, cy),
        xf.s((r - 1.0).max(2.0)),
        if active {
            Color32::from_rgb(0x1e, 0x3a, 0x5f)
        } else {
            Color32::from_rgb(0x47, 0x55, 0x69)
        },
    );

    let spin = if active { anim_phase * 9.0 } else { 0.0 };
    for i in 0..6 {
        let a = spin + (i as f32) * std::f32::consts::PI / 3.0;
        let bx = cx + a.cos() * (r * 0.56);
        let by = cy + a.sin() * (r * 0.56);
        painter.circle_filled(
            xf.pt(bx, by),
            xf.s(2.7),
            if i % 2 == 0 {
                Color32::from_rgb(0x38, 0xbd, 0xf8)
            } else {
                Color32::from_rgb(0xe2, 0xe8, 0xf0)
            },
        );
    }

    let rpm_r = xf.rect(x + w * 0.72, y + 4.0, w * 0.24, h * 0.48);
    painter.rect_filled(
        rpm_r,
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x17, 0x21, 0x2b),
    );
    if xf.zoom >= 0.48 {
        painter.text(
            rpm_r.center(),
            Align2::CENTER_CENTER,
            if active { "12k" } else { "0k" },
            FontId::monospace((xf.s(7.5)).clamp(6.0, 12.0)),
            if active {
                Color32::from_rgb(0x4a, 0xde, 0x80)
            } else {
                Color32::from_rgb(0x94, 0xa3, 0xb8)
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_chrom_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    anim_phase: f32,
) {
    let mon_w = w * 0.34;
    painter.rect_filled(
        xf.rect(x + 2.0, y + 2.0, mon_w, h * 0.62),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x20, 0x2b, 0x36),
    );

    let plot_y = y + h * 0.44;
    let peak_shift = if active {
        (anim_phase * 3.0).sin() * 3.5
    } else {
        0.0
    };
    let curve_col = if active {
        Color32::from_rgb(0x34, 0xd3, 0x99)
    } else {
        Color32::from_rgb(0x38, 0xbd, 0xf8)
    };
    let curve_stroke = Stroke::new(xf.s(1.5).max(1.0), curve_col);
    painter.add(CubicBezierShape::from_points_stroke(
        [
            xf.pt(x + 5.0, plot_y),
            xf.pt(x + mon_w * 0.35, plot_y),
            xf.pt(x + mon_w * 0.45, y + 7.0 + peak_shift),
            xf.pt(x + mon_w * 0.62, y + 8.0 + peak_shift),
        ],
        false,
        Color32::TRANSPARENT,
        curve_stroke,
    ));
    painter.add(CubicBezierShape::from_points_stroke(
        [
            xf.pt(x + mon_w * 0.62, y + 8.0 + peak_shift),
            xf.pt(x + mon_w * 0.78, y + 9.0 + peak_shift),
            xf.pt(x + mon_w * 0.80, plot_y),
            xf.pt(x + mon_w - 3.0, plot_y),
        ],
        false,
        Color32::TRANSPARENT,
        curve_stroke,
    ));

    for i in 0..2 {
        let px = x + 10.0 + (i as f32) * 14.0;
        let py = y + h * 0.8;
        painter.circle_filled(
            xf.pt(px, py),
            xf.s(5.0),
            Color32::from_rgb(0x33, 0x41, 0x55),
        );
        let rot = if active {
            anim_phase * 5.0 + (i as f32)
        } else {
            0.0
        };
        painter.line_segment(
            [
                xf.pt(px - rot.cos() * 3.5, py - rot.sin() * 3.5),
                xf.pt(px + rot.cos() * 3.5, py + rot.sin() * 3.5),
            ],
            Stroke::new(
                xf.s(1.4).max(1.0),
                if active {
                    Color32::from_rgb(0x4a, 0xde, 0x80)
                } else {
                    Color32::from_rgb(0x94, 0xa3, 0xb8)
                },
            ),
        );
    }

    painter.line_segment(
        [
            xf.pt(x + mon_w, y + h * 0.75),
            xf.pt(x + mon_w + 8.0, y + h * 0.25),
        ],
        Stroke::new(
            xf.s(1.4).max(1.0),
            if active {
                Color32::from_rgb(0x38, 0xbd, 0xf8)
            } else {
                Color32::from_rgb(0x64, 0x74, 0x8b)
            },
        ),
    );

    let cols_x = x + mon_w + 8.0;
    let cols_w = w - mon_w - 12.0;
    let col_w = ((cols_w - 10.0) / 3.0).max(7.0);
    for i in 0..3 {
        let cx = cols_x + (i as f32) * (col_w + 5.0);
        painter.rect_filled(
            xf.rect(cx, y + 2.0, col_w, h - 4.0),
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0x5d, 0x71, 0x82),
        );
        painter.rect_filled(
            xf.rect(
                cx + 2.0,
                y + 7.0,
                (col_w - 4.0).max(2.0),
                (h - 14.0).max(2.0),
            ),
            0.0,
            Color32::from_rgb(0xe6, 0xf2, 0xf8),
        );
        let fill_h = ((h - 16.0) * (0.52 + 0.1 * (i as f32))).round().max(2.0);
        painter.rect_filled(
            xf.rect(
                cx + 2.0,
                y + h - 7.0 - fill_h,
                (col_w - 4.0).max(2.0),
                fill_h,
            ),
            0.0,
            if active {
                Color32::from_rgb(0x38, 0xbd, 0xf8)
            } else {
                Color32::from_rgb(0x6e, 0xa8, 0xbe)
            },
        );
        if active && i == 1 {
            let band_t = (anim_phase * 0.45) % 1.0;
            let band_y = y + 8.0 + band_t * (h - 20.0).max(2.0);
            painter.rect_filled(
                xf.rect(cx + 2.0, band_y, (col_w - 4.0).max(2.0), 4.0),
                0.0,
                Color32::from_rgb(0xf4, 0x72, 0xb6),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tff_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x + 3.0, y + 4.0, w * 0.26, h - 8.0),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x33, 0x41, 0x55),
    );
    painter.rect_filled(
        xf.rect(x + 5.0, y + h * 0.38, (w * 0.26 - 4.0).max(2.0), h * 0.45),
        0.0,
        if active {
            Color32::from_rgb(0x38, 0xbd, 0xf8)
        } else {
            Color32::from_rgb(0x64, 0x74, 0x8b)
        },
    );

    let loop_r = xf.rect(x + w * 0.32, y + 7.0, w * 0.42, (h - 14.0).max(4.0));
    painter.rect_stroke(
        loop_r,
        0.0,
        Stroke::new(
            xf.s(2.0).max(1.0),
            if active {
                Color32::from_rgb(0x38, 0xbd, 0xf8)
            } else {
                Color32::from_rgb(0x64, 0x74, 0x8b)
            },
        ),
    );

    let cas_r = xf.rect(x + w * 0.36, y + 4.0, w * 0.28, (h - 8.0).max(4.0));
    painter.rect_filled(
        cas_r,
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x60, 0xa5, 0xfa),
    );
    painter.rect_stroke(
        cas_r,
        Rounding::same(xf.s(2.0)),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x1e, 0x3a, 0x8a)),
    );

    if active {
        let pulse_x = x + w * 0.32 + ((anim_phase * 32.0) % (w * 0.42).max(1.0));
        painter.circle_filled(
            xf.pt(pulse_x, y + 7.0),
            xf.s(2.4),
            Color32::from_rgb(0xfd, 0xe0, 0x47),
        );
    }

    for i in 0..2 {
        let gx = x + w * 0.85;
        let gy = y + 11.0 + (i as f32) * 16.0;
        let gp = xf.pt(gx, gy);
        painter.circle_filled(gp, xf.s(5.5), Color32::from_rgb(0xf8, 0xfa, 0xfc));
        painter.circle_stroke(
            gp,
            xf.s(5.5),
            Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x33, 0x41, 0x55)),
        );
        let ang = if active {
            -0.4 + (anim_phase * 3.0 + (i as f32)).sin() * 0.3
        } else {
            -1.2
        };
        painter.line_segment(
            [gp, xf.pt(gx + ang.cos() * 4.0, gy + ang.sin() * 4.0)],
            Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0xdc, 0x26, 0x26)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_analytics_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    anim_phase: f32,
) {
    let scr_w = w * 0.42;
    painter.rect_filled(
        xf.rect(x + 2.0, y + 2.0, scr_w, h * 0.66),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x1d, 0x27, 0x31),
    );

    let base = y + h * 0.44;
    let mut pts = Vec::with_capacity(11);
    for s in 0..=10 {
        let fs = s as f32;
        let sx = x + 4.0 + (fs / 10.0) * (scr_w - 8.0);
        let wave = if s == 4 || s == 7 {
            -(h * 0.24).max(4.0)
                + if active {
                    (anim_phase * 4.0 + fs).sin() * 2.5
                } else {
                    0.0
                }
        } else {
            0.0
        };
        pts.push(xf.pt(sx, base + wave));
    }
    painter.add(egui::Shape::line(
        pts,
        Stroke::new(
            xf.s(1.4).max(1.0),
            if active {
                Color32::from_rgb(0x38, 0xbd, 0xf8)
            } else {
                Color32::from_rgb(0x64, 0x74, 0x8b)
            },
        ),
    ));

    for i in 0..5 {
        painter.rect_filled(
            xf.rect(x + 5.0 + (i as f32) * 6.0, y + h * 0.78, 3.0, 5.0),
            0.0,
            Color32::from_rgb(0x51, 0x61, 0x6e),
        );
    }

    let tray_x = x + scr_w + 8.0;
    let tray_w = (w - scr_w - 10.0).max(8.0);
    painter.rect_filled(
        xf.rect(tray_x, y + 2.0, tray_w, h - 4.0),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0xae, 0xbb, 0xc5),
    );

    for r in 0..2 {
        for c in 0..4 {
            let vx = tray_x + 6.0 + (c as f32) * ((tray_w - 12.0) / 3.4);
            let vy = y + 9.0 + (r as f32) * ((h - 18.0).max(4.0) / 1.4);
            painter.circle_filled(
                xf.pt(vx, vy),
                xf.s(2.8),
                if active && r == 0 && c == 1 {
                    Color32::from_rgb(0xec, 0x48, 0x99)
                } else {
                    Color32::from_rgb(0x64, 0x74, 0x8b)
                },
            );
        }
    }

    if active {
        let arm_x = tray_x + 6.0 + (((anim_phase * 2.0).sin() + 1.0) * 0.5) * (tray_w - 12.0);
        painter.line_segment(
            [xf.pt(arm_x, y + 2.0), xf.pt(arm_x, y + h - 4.0)],
            Stroke::new(xf.s(1.8).max(1.0), Color32::from_rgb(0x0f, 0x17, 0x2a)),
        );
    }
}

fn draw_archive_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    archived_count: usize,
) {
    painter.rect_filled(
        xf.rect(x, y, w, h),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x4c, 0x59, 0x64),
    );
    let palette = [
        Color32::from_rgb(0x5e, 0xa8, 0xd4),
        Color32::from_rgb(0xd9, 0x78, 0x96),
        Color32::from_rgb(0x64, 0xb6, 0xac),
        Color32::from_rgb(0xe0, 0xb3, 0x54),
        Color32::from_rgb(0x5e, 0xa8, 0xd4),
        Color32::from_rgb(0x64, 0xb6, 0xac),
        Color32::from_rgb(0xd9, 0x78, 0x96),
        Color32::from_rgb(0xe0, 0xb3, 0x54),
    ];
    let gap = 4.0;
    let cell_w = ((w - gap * 5.0) / 4.0).max(2.0);
    let cell_h = ((h - gap * 3.0) / 2.0).max(2.0);
    let mut idx = 0usize;
    for r in 0..2 {
        for c in 0..4 {
            let cx = x + gap + (c as f32) * (cell_w + gap);
            let cy = y + gap + (r as f32) * (cell_h + gap);
            let filled = idx < archived_count;
            let fill = if filled {
                palette[idx % palette.len()]
            } else {
                hex_rgba(0x63, 0x72, 0x7f, 115)
            };
            painter.rect_filled(
                xf.rect(cx, cy, cell_w, cell_h),
                Rounding::same(xf.s(2.0)),
                fill,
            );
            idx += 1;
        }
    }
}

fn draw_cleaning_dock_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tools: &[ToolView],
) {
    let sink_w = w * 0.34;
    let sink_h = h * 0.68;
    for i in 0..2 {
        let sx = x + 6.0 + (i as f32) * (sink_w + 8.0);
        let sy = y + h * 0.22;
        painter.rect_filled(
            xf.rect(sx, sy, sink_w, sink_h),
            Rounding::same(xf.s(4.0)),
            Color32::from_rgb(0x4b, 0x5a, 0x66),
        );
        painter.rect_filled(
            xf.rect(
                sx + 3.0,
                sy + 3.0,
                (sink_w - 6.0).max(2.0),
                (sink_h - 6.0).max(2.0),
            ),
            Rounding::same(xf.s(3.0)),
            Color32::from_rgb(0x32, 0x3f, 0x49),
        );
        // Curved faucet arc at top of sink
        let fx = sx + sink_w * 0.5;
        let fy = sy - 1.0;
        let mut arc = Vec::with_capacity(9);
        for k in 0..=8 {
            let a = std::f32::consts::PI + (k as f32 / 8.0) * std::f32::consts::PI;
            arc.push(xf.pt(fx + a.cos() * 5.0, fy + a.sin() * 5.0));
        }
        painter.add(egui::Shape::line(
            arc,
            Stroke::new(xf.s(2.4).max(1.2), Color32::from_rgb(0xf1, 0xf5, 0xf9)),
        ));
    }

    let tool_x = x + w * 0.81;
    let tool_y = y + h * 0.28;
    let tool_r = xf.rect(tool_x, tool_y, 13.0, 18.0);
    if let Some(docked) = tools.iter().find(|t| t.state_kind == "docked") {
        painter.rect_filled(
            tool_r,
            Rounding::same(xf.s(3.0)),
            if docked.accepting_reservations {
                Color32::from_rgb(0x22, 0xc5, 0x5e)
            } else {
                Color32::from_rgb(0x94, 0xa3, 0xb8)
            },
        );
        painter.rect_filled(
            xf.rect(tool_x + 3.0, tool_y - 3.0, 7.0, 4.0),
            0.0,
            Color32::from_rgb(0xdc, 0xfc, 0xe7),
        );
    } else {
        draw_dashed_rect(
            painter,
            tool_r,
            Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x94, 0xa3, 0xb8)),
            xf.s(3.0).max(2.0),
            xf.s(2.0).max(1.5),
        );
    }
}

fn draw_campus_gate_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x, y, w, h),
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x1f, 0x29, 0x37),
    );
    painter.rect_filled(
        xf.rect(x + 4.0, y + h * 0.35, (w - 8.0).max(2.0), 3.0),
        0.0,
        Color32::from_rgb(0x38, 0xbd, 0xf8),
    );
    painter.circle_filled(
        xf.pt(x + w - 7.0, y + h * 0.5),
        xf.s(2.5),
        if (anim_phase * 2.0).sin() > 0.0 {
            Color32::from_rgb(0x4a, 0xde, 0x80)
        } else {
            Color32::from_rgb(0x02, 0x84, 0xc7)
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_timeclock_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    occupied: bool,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x, y, w, h),
        Rounding::same(xf.s(2.0)),
        Color32::from_rgb(0x16, 0x20, 0x2a),
    );
    painter.rect_filled(
        xf.rect(x + 3.0, y + 3.0, (w - 6.0).max(4.0), (h * 0.45).max(4.0)),
        0.0,
        if occupied {
            Color32::from_rgb(0x4a, 0xde, 0x80)
        } else if (anim_phase * 2.0).sin() > 0.0 {
            Color32::from_rgb(0x38, 0xbd, 0xf8)
        } else {
            Color32::from_rgb(0x02, 0x84, 0xc7)
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_cafeteria_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    occupied: bool,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x, y, w, h),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x78, 0x71, 0x6c),
    );
    let tray_cols = [
        Color32::from_rgb(0xfe, 0xf0, 0x8a),
        Color32::from_rgb(0xfd, 0xba, 0x74),
        Color32::from_rgb(0x86, 0xef, 0xac),
    ];
    let tray_w = ((w - 16.0) / 3.0).max(10.0);
    for (i, col) in tray_cols.into_iter().enumerate() {
        let tx = x + 4.0 + (i as f32) * (tray_w + 4.0);
        painter.rect_filled(
            xf.rect(tx, y + 4.0, tray_w, (h - 8.0).max(4.0)),
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0xe7, 0xe5, 0xe4),
        );
        painter.circle_filled(
            xf.pt(tx + tray_w * 0.5, y + h * 0.5),
            xf.s(tray_w.min(h) * 0.25),
            col,
        );
    }
    if occupied && (anim_phase * 4.0).sin() > 0.0 {
        painter.circle_filled(
            xf.pt(x + w * 0.5, y + 4.0),
            xf.s(3.0),
            hex_rgba(255, 255, 255, 102),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_lounge_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    occupied: bool,
    anim_phase: f32,
) {
    painter.rect_filled(
        xf.rect(x + 2.0, y + 2.0, w * 0.56, (h - 4.0).max(4.0)),
        Rounding::same(xf.s(4.0)),
        Color32::from_rgb(0x33, 0x41, 0x55),
    );
    painter.rect_filled(
        xf.rect(
            x + 6.0,
            y + 6.0,
            (w * 0.56 - 8.0).max(2.0),
            (h - 12.0).max(2.0),
        ),
        0.0,
        Color32::from_rgb(0x47, 0x55, 0x69),
    );
    painter.rect_filled(
        xf.rect(x + w * 0.65, y + 3.0, w * 0.32, (h - 6.0).max(4.0)),
        Rounding::same(xf.s(3.0)),
        Color32::from_rgb(0x1c, 0x19, 0x17),
    );
    painter.circle_filled(
        xf.pt(x + w * 0.81, y + h * 0.35),
        xf.s(3.5),
        if occupied && (anim_phase * 4.0).sin() > 0.0 {
            Color32::from_rgb(0xf5, 0x9e, 0x0b)
        } else {
            Color32::from_rgb(0xb4, 0x53, 0x09)
        },
    );
}

fn draw_restroom_interior(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    occupants: usize,
) {
    let stall_w = ((w - 6.0) * 0.5).max(3.0);
    for i in 0..2 {
        let sx = x + 2.0 + (i as f32) * (stall_w + 2.0);
        let in_use = i < occupants;
        painter.rect_filled(
            xf.rect(sx, y + 2.0, stall_w, (h - 4.0).max(4.0)),
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0x94, 0xa3, 0xb8),
        );
        painter.circle_filled(
            xf.pt(sx + stall_w * 0.5, y + h * 0.55),
            xf.s(stall_w.min(h) * 0.24),
            Color32::from_rgb(0xf8, 0xfa, 0xfc),
        );
        painter.rect_filled(
            xf.rect(sx + stall_w * 0.5 - 3.0, y + 4.0, 6.0, 3.0),
            0.0,
            if in_use {
                Color32::from_rgb(0xef, 0x44, 0x44)
            } else {
                Color32::from_rgb(0x22, 0xc5, 0x5e)
            },
        );
    }
}

fn draw_factorio_lamp(
    painter: &egui::Painter,
    xf: CanvasXform,
    cx: f32,
    cy: f32,
    st: &StationView,
) {
    let (color, glow) = if st.faulted {
        (
            Color32::from_rgb(0xef, 0x44, 0x44),
            hex_rgba(239, 68, 68, 140),
        )
    } else if st.availability != sim_core::scenario::StationAvailability::Active {
        (
            Color32::from_rgb(0x64, 0x74, 0x8b),
            hex_rgba(100, 116, 139, 51),
        )
    } else if matches!(st.slot_kind.as_str(), "manual_loading" | "auto_running")
        || st.cleanliness_kind == "cleaning_in_progress"
    {
        (
            Color32::from_rgb(0x22, 0xc5, 0x5e),
            hex_rgba(34, 197, 94, 140),
        )
    } else if st.slot_kind == "output_ready"
        || matches!(
            st.cleanliness_kind.as_str(),
            "dirty" | "waiting_tool_return"
        )
    {
        (
            Color32::from_rgb(0xf5, 0x9e, 0x0b),
            hex_rgba(245, 158, 11, 140),
        )
    } else if st.reserved_by.is_some() {
        (
            Color32::from_rgb(0x38, 0xbd, 0xf8),
            hex_rgba(56, 189, 248, 140),
        )
    } else {
        (
            Color32::from_rgb(0x64, 0x74, 0x8b),
            hex_rgba(100, 116, 139, 64),
        )
    };

    let p = xf.pt(cx, cy);
    painter.circle_filled(p, xf.s(7.5), glow);
    painter.circle_filled(p, xf.s(4.3), color);
    painter.circle_stroke(
        p,
        xf.s(4.3),
        Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x0f, 0x17, 0x2a)),
    );
}

fn draw_factorio_output_hopper(
    painter: &egui::Painter,
    xf: CanvasXform,
    x: f32,
    y: f32,
    st: &StationView,
) {
    let full = st.slot_kind == "output_ready";
    let r = xf.rect(x, y, 16.0, 14.0);
    painter.rect_filled(
        r,
        Rounding::same(xf.s(2.0)),
        if full {
            Color32::from_rgb(0xf5, 0x9e, 0x0b)
        } else {
            Color32::from_rgb(0x25, 0x32, 0x3e)
        },
    );
    painter.rect_stroke(
        r,
        Rounding::same(xf.s(2.0)),
        Stroke::new(
            xf.s(1.3).max(0.8),
            if full {
                Color32::from_rgb(0xfe, 0xf0, 0x8a)
            } else {
                Color32::from_rgb(0x47, 0x55, 0x69)
            },
        ),
    );
    if xf.zoom >= 0.45 {
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            if full { "1/1" } else { "0/1" },
            FontId::monospace((xf.s(8.0)).clamp(6.5, 12.0)),
            if full {
                Color32::from_rgb(0x1c, 0x19, 0x17)
            } else {
                Color32::from_rgb(0x94, 0xa3, 0xb8)
            },
        );
    }
}

#[derive(Clone, Copy)]
enum HairStyle {
    Parted,
    Tousled,
    Spiky,
    Ponytail,
    Bob,
}

struct WorkerVisualPalette {
    badge_collar: Color32,
    hair: Color32,
    skin: Color32,
    hair_style: HairStyle,
    glasses: bool,
}

fn worker_palette(id: &str, name: &str) -> WorkerVisualPalette {
    if id.contains("lin") || id.ends_with("-1") || name == "林然" {
        WorkerVisualPalette {
            badge_collar: Color32::from_rgb(0x38, 0xbd, 0xf8),
            hair: Color32::from_rgb(0x25, 0x2b, 0x34),
            skin: Color32::from_rgb(0xf2, 0xcf, 0xb1),
            hair_style: HairStyle::Parted,
            glasses: false,
        }
    } else if id.contains("zhou") || id.contains("xu") || id.ends_with("-2") || name == "许言" {
        WorkerVisualPalette {
            badge_collar: Color32::from_rgb(0xf5, 0x9e, 0x0b),
            hair: Color32::from_rgb(0x5b, 0x3b, 0x24),
            skin: Color32::from_rgb(0xec, 0xc3, 0x9f),
            hair_style: HairStyle::Tousled,
            glasses: false,
        }
    } else if id.contains("shen") || id.ends_with("-4") || name == "沈墨" {
        WorkerVisualPalette {
            badge_collar: Color32::from_rgb(0xa7, 0x8b, 0xfa),
            hair: Color32::from_rgb(0x31, 0x2e, 0x81),
            skin: Color32::from_rgb(0xee, 0xc6, 0xa4),
            hair_style: HairStyle::Spiky,
            glasses: true,
        }
    } else if id.contains("su") || id.ends_with("-5") || name == "苏微" {
        WorkerVisualPalette {
            badge_collar: Color32::from_rgb(0xf4, 0x72, 0xb6),
            hair: Color32::from_rgb(0x4c, 0x1d, 0x32),
            skin: Color32::from_rgb(0xf5, 0xd4, 0xb9),
            hair_style: HairStyle::Ponytail,
            glasses: false,
        }
    } else {
        WorkerVisualPalette {
            badge_collar: Color32::from_rgb(0x34, 0xd3, 0x99),
            hair: Color32::from_rgb(0x1e, 0x29, 0x3b),
            skin: Color32::from_rgb(0xf4, 0xd3, 0xb8),
            hair_style: HairStyle::Bob,
            glasses: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_worker_pawn(
    painter: &egui::Painter,
    xf: CanvasXform,
    w: &WorkerView,
    cx: f32,
    cy: f32,
    facing: Orientation,
    is_selected: bool,
    anim_phase: f32,
    bob_offset: f32,
) {
    let dim = w.attendance.as_deref() == Some("off_site");
    if dim && !is_selected {
        return;
    }

    let py = cy + bob_offset;

    // Ground ellipse shadow
    painter.add(EllipseShape::filled(
        xf.pt(cx, cy + 12.0),
        egui::vec2(xf.s(11.0), xf.s(5.0)),
        hex_rgba(15, 23, 32, 87),
    ));

    if is_selected {
        painter.circle_stroke(
            xf.pt(cx, cy + 2.0),
            xf.s(16.0),
            Stroke::new(xf.s(2.4).max(1.5), Color32::from_rgb(0xfd, 0xe0, 0x47)),
        );
    }

    let pal = worker_palette(w.id.as_str(), &w.name_zh);
    let working_shift = if matches!(
        w.step_kind.as_deref(),
        Some("performing_manual_stage" | "performing_clean")
    ) {
        (anim_phase * 8.0).sin() * 1.4
    } else {
        0.0
    };

    // White lab coat torso
    let torso_w = if matches!(facing, Orientation::East | Orientation::West) {
        15.0
    } else {
        19.0
    };
    let torso_r = xf.rect(
        cx - torso_w * 0.5,
        py - 1.0 + working_shift * 0.4,
        torso_w,
        14.0,
    );
    painter.rect_filled(
        torso_r,
        Rounding::same(xf.s(5.0)),
        if w.active {
            Color32::from_rgb(0xf8, 0xfa, 0xfc)
        } else {
            Color32::from_rgb(0xcb, 0xd5, 0xe1)
        },
    );
    painter.rect_stroke(
        torso_r,
        Rounding::same(xf.s(5.0)),
        Stroke::new(xf.s(1.5).max(1.0), Color32::from_rgb(0x1e, 0x29, 0x3b)),
    );

    match facing {
        Orientation::South => {
            painter.add(PathShape::convex_polygon(
                vec![
                    xf.pt(cx - 3.5, py),
                    xf.pt(cx + 3.5, py),
                    xf.pt(cx, py + 7.0),
                ],
                pal.badge_collar,
                Stroke::NONE,
            ));
        }
        Orientation::North => {
            painter.line_segment(
                [xf.pt(cx, py + 2.0), xf.pt(cx, py + 12.0)],
                Stroke::new(xf.s(1.0).max(0.8), Color32::from_rgb(0x94, 0xa3, 0xb8)),
            );
        }
        Orientation::East | Orientation::West => {
            let sx = if facing == Orientation::East {
                cx + 3.0
            } else {
                cx - 4.0
            };
            painter.rect_filled(xf.rect(sx, py + 1.0, 2.5, 6.0), 0.0, pal.badge_collar);
        }
    }

    // Head + skin outline
    let head_pt = xf.pt(cx, py - 6.5 + working_shift * 0.3);
    painter.circle_filled(head_pt, xf.s(6.8), pal.skin);
    painter.circle_stroke(
        head_pt,
        xf.s(6.8),
        Stroke::new(xf.s(1.4).max(1.0), Color32::from_rgb(0x1e, 0x29, 0x3b)),
    );

    if facing == Orientation::North {
        painter.circle_filled(
            xf.pt(cx, py - 7.0 + working_shift * 0.3),
            xf.s(6.7),
            pal.hair,
        );
    } else {
        // Upper hair hemisphere
        let hcx = cx;
        let hcy = py - 8.2 + working_shift * 0.3;
        let mut hpts = Vec::with_capacity(14);
        for k in 0..=12 {
            let a = std::f32::consts::PI + (k as f32 / 12.0) * std::f32::consts::PI;
            hpts.push(xf.pt(hcx + a.cos() * 6.6, hcy + a.sin() * 6.6));
        }
        painter.add(PathShape::convex_polygon(hpts, pal.hair, Stroke::NONE));

        let eye_col = Color32::from_rgb(0x1e, 0x29, 0x3b);
        match facing {
            Orientation::South => {
                painter.rect_filled(xf.rect(cx - 3.0, py - 7.0, 1.4, 1.8), 0.0, eye_col);
                painter.rect_filled(xf.rect(cx + 1.6, py - 7.0, 1.4, 1.8), 0.0, eye_col);
            }
            Orientation::East => {
                painter.rect_filled(xf.rect(cx + 2.2, py - 7.0, 1.5, 1.8), 0.0, eye_col);
            }
            Orientation::West => {
                painter.rect_filled(xf.rect(cx - 3.7, py - 7.0, 1.5, 1.8), 0.0, eye_col);
            }
            Orientation::North => {}
        }
    }

    // Physical held items
    let mat_count: u64 = w.carried_materials.values().sum();
    if mat_count > 0 {
        let br = xf.rect(cx - 15.0, py + 1.0, 8.0, 8.0);
        painter.rect_filled(
            br,
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0xf5, 0x9e, 0x0b),
        );
        painter.rect_stroke(
            br,
            Rounding::same(xf.s(2.0)),
            Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x45, 0x1a, 0x03)),
        );
    }
    if w.carried_tool.is_some() {
        let tr = xf.rect(cx + 8.0, py + 1.0, 8.0, 10.0);
        painter.rect_filled(
            tr,
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0x22, 0xc5, 0x5e),
        );
        painter.rect_stroke(
            tr,
            Rounding::same(xf.s(2.0)),
            Stroke::new(xf.s(1.2).max(0.8), Color32::from_rgb(0x05, 0x2e, 0x16)),
        );
    }

    match w.step_kind.as_deref() {
        Some("performing_eat") => {
            let mr = xf.rect(cx - 5.0, py + 3.0, 10.0, 6.0);
            painter.rect_filled(
                mr,
                Rounding::same(xf.s(1.0)),
                Color32::from_rgb(0xfe, 0xf0, 0x8a),
            );
            painter.rect_stroke(
                mr,
                Rounding::same(xf.s(1.0)),
                Stroke::new(xf.s(1.0).max(0.75), Color32::from_rgb(0x92, 0x40, 0x0e)),
            );
        }
        Some("performing_rest_coffee") => {
            painter.rect_filled(
                xf.rect(cx + 6.0, py + 2.0, 5.0, 6.0),
                0.0,
                Color32::from_rgb(0xd9, 0x77, 0x06),
            );
        }
        _ if w.is_slacking => {
            painter.rect_filled(
                xf.rect(cx + 6.0, py + 2.0, 4.5, 6.0),
                0.0,
                Color32::from_rgb(0x38, 0xbd, 0xf8),
            );
            let br = xf.rect(cx + 1.0, py - 25.0, 24.0, 12.0);
            painter.rect_filled(br, Rounding::same(xf.s(2.0)), hex_rgba(38, 28, 12, 235));
            painter.rect_stroke(
                br,
                Rounding::same(xf.s(2.0)),
                Stroke::new(xf.s(1.1).max(0.8), Color32::from_rgb(0xf5, 0x9e, 0x0b)),
            );
            painter.text(
                br.center(),
                Align2::CENTER_CENTER,
                if ((anim_phase * 2.0) as i32) % 3 == 0 {
                    "摸鱼."
                } else {
                    "摸鱼.."
                },
                FontId::proportional((xf.s(8.0)).clamp(7.0, 12.0)),
                Color32::from_rgb(0xfd, 0xe6, 0x8a),
            );
        }
        _ => {}
    }

    // Overhead circular operation progress arc
    if let Some(permille) = w.step_progress_permille
        && permille > 0
    {
        let prog = (permille as f32 / 1000.0).clamp(0.0, 1.0);
        let arc_col = if w.step_kind.as_deref() == Some("performing_clean") {
            Color32::from_rgb(0xfd, 0xe0, 0x47)
        } else if w.is_slacking {
            Color32::from_rgb(0xf5, 0x9e, 0x0b)
        } else if w.step_kind.as_deref() == Some("performing_manual_stage") {
            Color32::from_rgb(0x38, 0xbd, 0xf8)
        } else {
            Color32::from_rgb(0x4a, 0xde, 0x80)
        };
        let ac = xf.pt(cx - 12.0, py - 14.0);
        painter.circle_stroke(
            ac,
            xf.s(5.0),
            Stroke::new(xf.s(3.0).max(1.8), hex_rgba(15, 23, 42, 192)),
        );
        let steps = ((prog * 16.0).ceil() as usize).max(2);
        let mut a_pts = Vec::with_capacity(steps + 1);
        for k in 0..=steps {
            let a = -std::f32::consts::FRAC_PI_2
                + (k as f32 / steps as f32) * prog * std::f32::consts::TAU;
            a_pts.push(xf.pt(cx - 12.0 + a.cos() * 5.0, py - 14.0 + a.sin() * 5.0));
        }
        painter.add(egui::Shape::line(
            a_pts,
            Stroke::new(xf.s(2.2).max(1.3), arc_col),
        ));
    }

    let plate_bg = if is_selected {
        Color32::from_rgb(0x03, 0x69, 0xa1)
    } else {
        Color32::from_rgb(0x32, 0x40, 0x4d)
    };
    draw_nameplate(painter, xf, cx, cy + 23.0, &w.name_zh, plate_bg);

    let status_dot = if !w.active {
        Color32::from_rgb(0xef, 0x44, 0x44)
    } else if w.is_slacking {
        Color32::from_rgb(0xf5, 0x9e, 0x0b)
    } else if w.assignment_id.is_some() {
        Color32::from_rgb(0x22, 0xc5, 0x5e)
    } else {
        Color32::from_rgb(0x94, 0xa3, 0xb8)
    };
    painter.circle_filled(xf.pt(cx - 19.0, cy + 20.0), xf.s(2.8), status_dot);
}

pub fn draw_sample_vial_badge(
    painter: &egui::Painter,
    xf: CanvasXform,
    cx: f32,
    cy: f32,
    label: &str,
    is_selected: bool,
    compact: bool,
) {
    let r = if compact { 7.0 } else { 10.5 };
    painter.circle_filled(
        xf.pt(cx, cy),
        xf.s(r + 3.5),
        if is_selected {
            hex_rgba(250, 204, 21, 97)
        } else {
            hex_rgba(236, 72, 153, 61)
        },
    );

    let vial = xf.rect(cx - r * 0.55, cy - r * 0.72, r * 1.1, r * 1.5);
    painter.rect_filled(vial, Rounding::same(xf.s(3.0)), Color32::WHITE);
    painter.rect_stroke(
        vial,
        Rounding::same(xf.s(3.0)),
        Stroke::new(
            xf.s(if is_selected { 2.4 } else { 1.5 }).max(1.0),
            if is_selected {
                Color32::from_rgb(0xfa, 0xcc, 0x15)
            } else {
                Color32::from_rgb(0x83, 0x18, 0x43)
            },
        ),
    );
    painter.rect_filled(
        xf.rect(cx - r * 0.38, cy - r * 0.05, r * 0.76, r * 0.65),
        0.0,
        Color32::from_rgb(0xec, 0x48, 0x99),
    );
    painter.rect_filled(
        xf.rect(cx - r * 0.45, cy - r * 0.92, r * 0.9, r * 0.34),
        0.0,
        Color32::from_rgb(0x02, 0x84, 0xc7),
    );

    if !compact && xf.zoom >= 0.36 {
        let tag = xf.rect(cx + 6.0, cy + 2.0, 18.0, 12.0);
        painter.rect_filled(
            tag,
            Rounding::same(xf.s(2.0)),
            Color32::from_rgb(0x0f, 0x17, 0x2a),
        );
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::monospace((xf.s(8.5)).clamp(6.5, 13.0)),
            Color32::from_rgb(0xfb, 0xcf, 0xe8),
        );
    }
}

pub fn draw_arrow(
    painter: &egui::Painter,
    xf: CanvasXform,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Color32,
) {
    draw_dashed_line(
        painter,
        &[xf.pt(x1, y1), xf.pt(x2, y2)],
        Stroke::new(xf.s(2.2).max(1.4), color),
        xf.s(6.0).max(3.0),
        xf.s(4.0).max(2.0),
    );
    let angle = (y2 - y1).atan2(x2 - x1);
    let head_len = 9.0;
    let p2 = xf.pt(x2, y2);
    let p_a = xf.pt(
        x2 - head_len * (angle - std::f32::consts::FRAC_PI_6).cos(),
        y2 - head_len * (angle - std::f32::consts::FRAC_PI_6).sin(),
    );
    let p_b = xf.pt(
        x2 - head_len * (angle + std::f32::consts::FRAC_PI_6).cos(),
        y2 - head_len * (angle + std::f32::consts::FRAC_PI_6).sin(),
    );
    painter.add(PathShape::convex_polygon(
        vec![p2, p_a, p_b],
        color,
        Stroke::NONE,
    ));
    draw_nameplate(
        painter,
        xf,
        (x1 + x2) * 0.5,
        (y1 + y2) * 0.5 - 10.0,
        "背压阻塞",
        Color32::from_rgb(0x92, 0x40, 0x0e),
    );
}

pub fn draw_quadratic_curve(painter: &egui::Painter, p0: Pos2, p1: Pos2, p2: Pos2, stroke: Stroke) {
    painter.add(QuadraticBezierShape::from_points_stroke(
        [p0, p1, p2],
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

pub fn draw_worker_portrait(
    painter: &egui::Painter,
    rect: Rect,
    worker_id: &str,
    name: &str,
    active: bool,
    slacking: bool,
) {
    let p = painter.with_clip_rect(rect);
    let pal = worker_palette(worker_id, name);
    let sx = rect.width() / 44.0;
    let sy = rect.height() / 44.0;
    let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * sx, rect.top() + y * sy);
    let outline = Color32::from_rgb(0x12, 0x16, 0x1b);
    let stroke_w = (1.35 * sx.min(sy)).max(0.8);

    p.rect_filled(rect, 1.0, Color32::from_rgb(0x1b, 0x21, 0x27));
    p.rect_stroke(
        rect,
        1.0,
        Stroke::new(1.0_f32, Color32::from_rgb(0x2d, 0x37, 0x43)),
    );

    // Back hair layer (for Bob / Ponytail)
    match pal.hair_style {
        HairStyle::Bob => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(10.0, 27.0),
                    pt(10.0, 14.0),
                    pt(15.0, 7.0),
                    pt(22.0, 6.0),
                    pt(29.0, 7.0),
                    pt(34.0, 14.0),
                    pt(34.0, 27.0),
                ],
                pal.hair,
                Stroke::new(stroke_w, outline),
            ));
        }
        HairStyle::Ponytail => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(11.0, 25.0),
                    pt(11.0, 14.0),
                    pt(16.0, 7.0),
                    pt(22.0, 6.5),
                    pt(28.0, 7.0),
                    pt(33.0, 14.0),
                    pt(33.0, 25.0),
                ],
                pal.hair,
                Stroke::new(stroke_w, outline),
            ));
            p.add(EllipseShape {
                center: pt(34.0, 20.0),
                radius: egui::vec2(3.2 * sx, 5.5 * sy),
                fill: pal.hair,
                stroke: Stroke::new(stroke_w, outline),
            });
        }
        _ => {}
    }

    // Lab coat shoulders
    let coat_col = if active {
        Color32::from_rgb(0xdc, 0xe4, 0xec)
    } else {
        Color32::from_rgb(0x94, 0xa3, 0xb8)
    };
    p.add(PathShape::convex_polygon(
        vec![
            pt(7.0, 44.0),
            pt(7.0, 35.5),
            pt(12.5, 30.0),
            pt(22.0, 28.5),
            pt(31.5, 30.0),
            pt(37.0, 35.5),
            pt(37.0, 44.0),
        ],
        coat_col,
        Stroke::new(stroke_w, outline),
    ));

    // Colored V-neck inner shirt + pocket badge
    p.add(PathShape::convex_polygon(
        vec![pt(17.5, 28.8), pt(26.5, 28.8), pt(22.0, 36.2)],
        pal.badge_collar,
        Stroke::new(stroke_w * 0.85, outline),
    ));
    let badge_r = Rect::from_min_max(pt(27.0, 34.0), pt(33.0, 36.4));
    p.rect_filled(badge_r, 0.0, pal.badge_collar);
    p.rect_stroke(badge_r, 0.0, Stroke::new(stroke_w * 0.7, outline));

    // Neck
    let neck_r = Rect::from_min_max(pt(19.0, 25.0), pt(25.0, 29.5));
    p.rect_filled(neck_r, 0.0, pal.skin);
    p.rect_stroke(neck_r, 0.0, Stroke::new(stroke_w * 0.85, outline));

    // Face
    let r_head = 9.4 * sx.min(sy);
    p.circle_filled(pt(22.0, 18.2), r_head, pal.skin);
    p.circle_stroke(pt(22.0, 18.2), r_head, Stroke::new(stroke_w, outline));

    // Eyes + mouth
    let eye_r = (1.15 * sx.min(sy)).max(0.8);
    p.circle_filled(pt(18.6, 18.4), eye_r, Color32::from_rgb(0x17, 0x1b, 0x20));
    p.circle_filled(pt(25.4, 18.4), eye_r, Color32::from_rgb(0x17, 0x1b, 0x20));
    p.line_segment(
        [pt(20.4, 22.4), pt(23.6, 22.4)],
        Stroke::new(stroke_w * 0.8, Color32::from_rgb(0x85, 0x5a, 0x42)),
    );

    // Glasses (e.g. 沈墨)
    if pal.glasses {
        let g1 = Rect::from_min_max(pt(15.2, 16.2), pt(20.6, 20.0));
        let g2 = Rect::from_min_max(pt(23.4, 16.2), pt(28.8, 20.0));
        let gfill = hex_rgba(186, 230, 253, 46);
        let gstroke = Stroke::new(stroke_w * 0.75, Color32::from_rgb(0x1e, 0x29, 0x3b));
        p.rect_filled(g1, 0.0, gfill);
        p.rect_stroke(g1, 0.0, gstroke);
        p.rect_filled(g2, 0.0, gfill);
        p.rect_stroke(g2, 0.0, gstroke);
        p.line_segment([pt(20.6, 17.8), pt(23.4, 17.8)], gstroke);
    }

    // Front hair crown
    let hair_stroke = Stroke::new(stroke_w, outline);
    match pal.hair_style {
        HairStyle::Parted => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(11.0, 16.0),
                    pt(12.5, 10.5),
                    pt(16.5, 7.0),
                    pt(22.5, 6.2),
                    pt(28.8, 7.0),
                    pt(33.0, 11.5),
                    pt(33.0, 15.8),
                    pt(27.5, 13.0),
                    pt(21.5, 13.0),
                ],
                pal.hair,
                hair_stroke,
            ));
        }
        HairStyle::Tousled => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(11.0, 16.5),
                    pt(12.5, 10.0),
                    pt(16.5, 6.5),
                    pt(22.0, 6.0),
                    pt(28.5, 6.5),
                    pt(33.0, 10.8),
                    pt(33.0, 16.2),
                    pt(29.5, 13.6),
                    pt(26.0, 14.8),
                    pt(22.0, 12.5),
                    pt(17.2, 14.5),
                    pt(14.0, 13.2),
                ],
                pal.hair,
                hair_stroke,
            ));
        }
        HairStyle::Spiky => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(11.0, 16.0),
                    pt(13.0, 8.5),
                    pt(17.5, 11.0),
                    pt(21.0, 5.5),
                    pt(25.5, 10.5),
                    pt(30.5, 7.5),
                    pt(33.0, 16.0),
                    pt(27.0, 12.6),
                    pt(22.0, 12.6),
                    pt(17.0, 12.8),
                ],
                pal.hair,
                hair_stroke,
            ));
        }
        HairStyle::Ponytail | HairStyle::Bob => {
            p.add(PathShape::convex_polygon(
                vec![
                    pt(11.0, 15.5),
                    pt(13.0, 10.0),
                    pt(17.0, 7.0),
                    pt(22.0, 6.8),
                    pt(27.0, 7.0),
                    pt(31.5, 10.5),
                    pt(33.0, 15.5),
                    pt(26.5, 12.6),
                    pt(22.0, 12.8),
                    pt(17.5, 12.6),
                ],
                pal.hair,
                hair_stroke,
            ));
        }
    }

    if slacking {
        p.text(
            egui::pos2(rect.right() - 2.0, rect.top() + 1.0),
            Align2::RIGHT_TOP,
            "摸",
            FontId::proportional(10.0),
            Color32::from_rgb(0xfb, 0xbf, 0x24),
        );
    }
}

#[derive(Clone, Copy)]
pub enum MiniIconKind {
    Kit,
    Order,
    Alert,
    Lock,
}

pub fn draw_mini_icon(ui: &mut egui::Ui, kind: MiniIconKind, size: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let s = size / 16.0;
    let pt = |x: f32, y: f32| egui::pos2(r.left() + x * s, r.top() + y * s);
    let st = Stroke::new((1.25 * s).max(1.0), color);

    match kind {
        MiniIconKind::Kit => {
            p.add(PathShape::closed_line(
                vec![
                    pt(2.5, 5.5),
                    pt(8.0, 2.8),
                    pt(13.5, 5.5),
                    pt(13.5, 11.2),
                    pt(8.0, 13.8),
                    pt(2.5, 11.2),
                ],
                st,
            ));
            p.line_segment([pt(2.5, 5.5), pt(8.0, 8.2)], st);
            p.line_segment([pt(13.5, 5.5), pt(8.0, 8.2)], st);
            p.line_segment([pt(8.0, 8.2), pt(8.0, 13.8)], st);
        }
        MiniIconKind::Order => {
            p.rect_stroke(Rect::from_min_max(pt(3.0, 2.0), pt(13.0, 14.0)), 0.0, st);
            p.line_segment([pt(5.0, 5.5), pt(11.0, 5.5)], st);
            p.line_segment([pt(5.0, 8.0), pt(11.0, 8.0)], st);
            p.line_segment([pt(5.0, 10.5), pt(9.0, 10.5)], st);
        }
        MiniIconKind::Alert => {
            p.add(PathShape::closed_line(
                vec![pt(8.0, 2.2), pt(14.2, 13.0), pt(1.8, 13.0)],
                st,
            ));
            p.line_segment([pt(8.0, 6.2), pt(8.0, 9.6)], st);
            p.circle_filled(pt(8.0, 11.3), s * 0.9, color);
        }
        MiniIconKind::Lock => {
            p.rect_stroke(Rect::from_min_max(pt(3.5, 7.0), pt(12.5, 13.5)), 0.0, st);
            p.line_segment([pt(5.5, 7.0), pt(5.5, 4.0)], st);
            p.line_segment([pt(5.5, 4.0), pt(10.5, 4.0)], st);
            p.line_segment([pt(10.5, 4.0), pt(10.5, 7.0)], st);
        }
    }
}
