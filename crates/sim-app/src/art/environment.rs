use super::walls::WallMask;
use crate::camera::CameraProjection;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, NAMEPLATE_BG, WALL_OUTLINE, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{DoorKind, DoorView, RoomView, RoomZoneKind, WorldView};

pub(super) fn draw_room_zones_underlay(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    now_secs: f64,
) {
    if view.rooms.is_empty() {
        return;
    }
    let pulse = (now_secs * 3.8).sin() as f32 * 0.5_f32 + 0.5_f32;
    for rm in view
        .rooms
        .iter()
        .filter(|r| r.kind != RoomZoneKind::Unmapped)
    {
        let tint = zone_tint(rm.kind);
        let dirty = rm.min_cleanliness_permille > 0
            && rm.cleanliness_permille < rm.min_cleanliness_permille;
        for &c in &rm.cells {
            let r = proj.cell_rect(c.x, c.y);
            if tint.a() > 0 {
                painter.rect_filled(r, 0.0, tint);
            }
            if dirty {
                let warn_alpha = (22.0_f32 + pulse * 26.0_f32) as u8;
                painter.rect_filled(
                    r,
                    0.0,
                    Color32::from_rgba_unmultiplied(230, 88, 66, warn_alpha),
                );
            }
        }
        for mark in &rm.floor_markings {
            use sim_core::FloorMarkingKind;
            let rect = proj.footprint_rect(mark.pos, mark.size);
            match mark.kind {
                FloorMarkingKind::BlueFloor => {
                    painter.rect_filled(
                        rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(45, 64, 137, 220),
                    );
                }
                FloorMarkingKind::YellowOutline => {
                    let width = (proj.cell_px * 0.075).clamp(1.0, 3.0);
                    painter.rect_stroke(
                        rect.shrink(width),
                        0.0,
                        Stroke::new(width, Color32::from_rgb(222, 192, 81)),
                    );
                }
            }
        }
        draw_room_zone_badge(painter, proj, view, rm, dirty, pulse);
    }
}

fn zone_tint(kind: RoomZoneKind) -> Color32 {
    match kind {
        RoomZoneKind::Unmapped | RoomZoneKind::GeneralLab => Color32::TRANSPARENT,
        RoomZoneKind::AnalyticalLab => Color32::from_rgba_unmultiplied(64, 116, 151, 90),
        RoomZoneKind::CleanroomGradeB => Color32::from_rgba_unmultiplied(190, 242, 250, 58),
        RoomZoneKind::CleanroomGradeC => Color32::from_rgba_unmultiplied(128, 186, 232, 42),
        RoomZoneKind::ColdStorage4C => Color32::from_rgba_unmultiplied(74, 168, 242, 66),
        RoomZoneKind::OfficeRest => Color32::from_rgba_unmultiplied(216, 188, 138, 38),
    }
}

pub(crate) fn zone_accent(kind: RoomZoneKind) -> Color32 {
    match kind {
        RoomZoneKind::Unmapped | RoomZoneKind::GeneralLab => Color32::from_rgb(160, 178, 196),
        RoomZoneKind::AnalyticalLab => INFO_BLUE,
        RoomZoneKind::CleanroomGradeB => AUTO_CYAN,
        RoomZoneKind::CleanroomGradeC => INFO_BLUE,
        RoomZoneKind::ColdStorage4C => Color32::from_rgb(112, 214, 255),
        RoomZoneKind::OfficeRest => AMBER_BRIGHT,
    }
}

fn draw_room_zone_badge(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    rm: &RoomView,
    dirty: bool,
    pulse: f32,
) {
    let Some(&first) = rm.cells.first() else {
        return;
    };
    if proj.cell_px < 9.0_f32 {
        return;
    }
    let pct = f32::from(rm.cleanliness_permille) * 0.1_f32;
    let label = if proj.cell_px < 26.0 {
        rm.name.clone()
    } else if dirty {
        format!("{} {} · {:.0}% 需消杀!", rm.id, rm.name, pct)
    } else if rm.min_cleanliness_permille > 0 {
        format!(
            "{} {} · {:.0}%/{:.0}%",
            rm.id,
            rm.name,
            pct,
            f32::from(rm.min_cleanliness_permille) * 0.1_f32
        )
    } else {
        format!("{} {} · {}", rm.id, rm.name, rm.kind.label_cn())
    };
    let accent = if dirty {
        DANGER_RED
    } else {
        zone_accent(rm.kind)
    };
    let font_size = (proj.cell_px * 0.19_f32).clamp(9.0_f32, 11.5_f32);
    let text_color = Color32::from_rgb(235, 242, 248);
    let text = painter.layout_no_wrap(label, FontId::proportional(font_size), text_color);
    let size = text.size() + Vec2::new(16.0, 4.0);
    let span = ((size.x + 4.0) / proj.cell_px).ceil() as usize;
    // Topology supplies cells in row order. Keep room labels inside a free horizontal run.
    let anchor = rm
        .cells
        .windows(span)
        .find(|run| {
            let start = run[0];
            let end = run[span - 1];
            start.y == end.y
                && end.x - start.x == span as i32 - 1
                && !run.iter().any(|&c| {
                    view.stations.iter().any(|s| s.contains_footprint_cell(c))
                        || rm.furnishings.iter().any(|f| f.cells().any(|p| p == c))
                })
        })
        .map_or(first, |run| run[0]);
    let pos = proj.cell_rect(anchor.x, anchor.y).left_top() + Vec2::new(4.0, 4.0);
    let pill = Rect::from_min_size(pos, size);
    painter.rect_filled(pill, Rounding::same(3.5_f32), NAMEPLATE_BG);
    let stroke_col = if dirty {
        DANGER_RED.gamma_multiply(0.55_f32 + 0.45_f32 * pulse)
    } else {
        accent.gamma_multiply(0.75_f32)
    };
    painter.rect_stroke(
        pill,
        Rounding::same(3.5_f32),
        Stroke::new(1.1_f32, stroke_col),
    );
    painter.circle_filled(
        Pos2::new(pill.left() + 6.0_f32, pill.center().y),
        2.5_f32,
        accent,
    );
    painter.galley(pos + Vec2::new(12.0, 2.0), text, text_color);
}

pub(super) fn draw_interior_doors(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    wall_mask: &WallMask,
    now_secs: f64,
) {
    for door in &view.doors {
        let horizontal = wall_mask.is_wall(door.pos.x - 1, door.pos.y)
            || wall_mask.is_wall(door.pos.x + 1, door.pos.y);
        let r = proj.cell_rect(door.pos.x, door.pos.y);
        let occupant_dwell = view
            .workers
            .iter()
            .filter(|w| w.pos == door.pos && w.airlock_ticks_left > 0)
            .map(|w| w.airlock_ticks_left)
            .max();
        match door.kind {
            DoorKind::Airlock => {
                if let Some((_, lock)) = view.interlocks.iter().find(|(id, _)| *id == door.id) {
                    draw_interlocked_faces(painter, r, door.pos, lock);
                } else {
                    draw_airlock_chamber(painter, r, door, horizontal, occupant_dwell, now_secs);
                }
            }
            DoorKind::StandardDoor => draw_standard_door(painter, r, door, horizontal),
        }
    }
}

fn draw_interlocked_faces(
    painter: &egui::Painter,
    rect: Rect,
    cell: sim_core::GridPos,
    gate: &sim_core::InterlockView,
) {
    painter.rect_filled(rect.shrink(1.0), 2.0, Color32::from_rgb(49, 64, 76));
    let half = rect.width().min(rect.height()) * 0.43;
    let center = rect.center();
    for face in [gate.side_a, gate.side_b] {
        let normal = Vec2::new((face.x - cell.x) as f32, (face.y - cell.y) as f32);
        let tangent = Vec2::new(-normal.y, normal.x) * half;
        let mid = center + normal * half;
        let open = gate.open_side == Some(face);
        let gap = if open { 0.77 } else { 0. };
        let leaf = Stroke::new(
            (half * 0.16).max(2.0),
            if open { WORK_EMERALD } else { AUTO_CYAN },
        );
        for direction in [-1., 1.] {
            painter.line_segment(
                [mid + tangent * direction, mid + tangent * (direction * gap)],
                leaf,
            );
        }
    }
}

fn draw_airlock_chamber(
    painter: &egui::Painter,
    cell_rect: Rect,
    door: &DoorView,
    horizontal: bool,
    occupant_dwell: Option<u16>,
    now_secs: f64,
) {
    let cell = cell_rect.width().min(cell_rect.height());
    let shrink = if horizontal {
        Vec2::new(0.0_f32, cell * 0.10_f32)
    } else {
        Vec2::new(cell * 0.10_f32, 0.0_f32)
    };
    let frame = cell_rect.shrink2(shrink);
    painter.rect_filled(
        cell_rect,
        0.0,
        Color32::from_rgba_unmultiplied(28, 42, 56, 175),
    );
    painter.rect_filled(
        frame,
        Rounding::same(3.0_f32),
        Color32::from_rgb(44, 56, 70),
    );
    painter.rect_stroke(
        frame,
        Rounding::same(3.0_f32),
        Stroke::new(1.5_f32, WALL_OUTLINE),
    );

    let open_frac = if door.is_open || occupant_dwell.is_some() {
        0.64_f32
    } else {
        0.06_f32
    };
    let (leaf_a, leaf_b) = split_door_leaves(frame.shrink(3.0_f32), horizontal, open_frac);
    let leaf_fill = Color32::from_rgb(92, 112, 130);
    let glass = Color32::from_rgb(46, 148, 178);
    for leaf in [leaf_a, leaf_b] {
        painter.rect_filled(leaf, Rounding::same(1.5_f32), leaf_fill);
        painter.rect_filled(
            leaf.shrink(leaf.width().min(leaf.height()) * 0.22_f32),
            1.0,
            glass,
        );
    }

    let blink = (now_secs * 4.0).sin() as f32 * 0.5_f32 + 0.5_f32;
    let led_col = if occupant_dwell.is_some() {
        AMBER_BRIGHT.gamma_multiply(0.55_f32 + 0.45_f32 * blink)
    } else if door.is_open {
        WORK_EMERALD
    } else {
        AUTO_CYAN.gamma_multiply(0.75_f32)
    };
    painter.circle_filled(
        Pos2::new(frame.right() - 5.0_f32, frame.top() + 5.0_f32),
        2.8_f32,
        led_col,
    );

    if let Some(left_ticks) = occupant_dwell {
        let tag = format!("气闸 {left_ticks}t");
        let badge = Rect::from_center_size(
            Pos2::new(cell_rect.center().x, cell_rect.top() - 7.0_f32),
            Vec2::new(48.0_f32, 15.0_f32),
        );
        painter.rect_filled(badge, Rounding::same(4.0_f32), NAMEPLATE_BG);
        painter.rect_stroke(
            badge,
            Rounding::same(4.0_f32),
            Stroke::new(1.0_f32, AMBER_BRIGHT),
        );
        painter.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            tag,
            FontId::proportional(9.5_f32),
            AMBER_BRIGHT,
        );
    }
}

fn draw_standard_door(painter: &egui::Painter, cell_rect: Rect, door: &DoorView, horizontal: bool) {
    let cell = cell_rect.width().min(cell_rect.height());
    let shrink = if horizontal {
        Vec2::new(0.0_f32, cell * 0.22_f32)
    } else {
        Vec2::new(cell * 0.22_f32, 0.0_f32)
    };
    let frame = cell_rect.shrink2(shrink);
    painter.rect_filled(
        frame,
        Rounding::same(2.0_f32),
        Color32::from_rgb(54, 66, 80),
    );
    painter.rect_stroke(
        frame,
        Rounding::same(2.0_f32),
        Stroke::new(1.2_f32, WALL_OUTLINE),
    );
    let open_frac = if door.is_open { 0.62_f32 } else { 0.08_f32 };
    let (leaf_a, leaf_b) = split_door_leaves(frame.shrink(2.5_f32), horizontal, open_frac);
    let col = Color32::from_rgb(138, 152, 166);
    painter.rect_filled(leaf_a, Rounding::same(1.0_f32), col);
    painter.rect_filled(leaf_b, Rounding::same(1.0_f32), col);
}

fn split_door_leaves(inner: Rect, horizontal: bool, open_frac: f32) -> (Rect, Rect) {
    if horizontal {
        let half = inner.width() * 0.5_f32;
        let leaf_w = (half * (1.0_f32 - open_frac)).max(3.0_f32);
        let a = Rect::from_min_max(
            inner.left_top(),
            Pos2::new(inner.left() + leaf_w, inner.bottom()),
        );
        let b = Rect::from_min_max(
            Pos2::new(inner.right() - leaf_w, inner.top()),
            inner.right_bottom(),
        );
        (a, b)
    } else {
        let half = inner.height() * 0.5_f32;
        let leaf_h = (half * (1.0_f32 - open_frac)).max(3.0_f32);
        let a = Rect::from_min_max(
            inner.left_top(),
            Pos2::new(inner.right(), inner.top() + leaf_h),
        );
        let b = Rect::from_min_max(
            Pos2::new(inner.left(), inner.bottom() - leaf_h),
            inner.right_bottom(),
        );
        (a, b)
    }
}
