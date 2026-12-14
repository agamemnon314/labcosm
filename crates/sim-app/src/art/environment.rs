use super::walls::WallMask;
use crate::camera::CameraProjection;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, NAMEPLATE_BG, SLATE_INPUT, WALL_OUTLINE,
    WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{DoorKind, DoorView, GatePhase, RoomCapability, RoomView, RoomZoneKind, WorldView};

pub(super) fn draw_room_zones_underlay(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
) {
    for rm in view
        .rooms
        .iter()
        .filter(|r| r.kind != RoomZoneKind::Unmapped)
    {
        let dirty = rm.min_cleanliness_permille > 0
            && rm.cleanliness_permille < rm.min_cleanliness_permille;
        let cap = view.room_capabilities.iter().find(|c| c.room == rm.id);
        let cap_lost = cap.is_some_and(|c| !c.supplied && c.reserve_left == 0);
        if dirty || cap_lost {
            let warning = Color32::from_rgba_unmultiplied(230, 88, 66, 26);
            for c in &rm.cells {
                painter.rect_filled(proj.cell_rect(c.x, c.y), 0., warning);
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
        if proj.diagnostics
            || dirty
            || cap_lost
            || cap.is_some_and(|c| c.fault || c.under_repair || c.supply_interrupted)
        {
            draw_room_zone_badge(painter, proj, view, rm, dirty);
        }
    }
}

pub(super) fn draw_floor(
    p: &egui::Painter,
    proj: &CameraProjection,
    v: &WorldView,
    mask: &WallMask,
) {
    use sim_core::{GridPos, RoomZoneKind as Zone};
    let (w, h) = (v.room.width as i32, v.room.height as i32);
    let clip = p.clip_rect();
    let mut zones = vec![Zone::GeneralLab; (w * h) as usize];
    for room in &v.rooms {
        for c in &room.cells {
            zones[(c.y * w + c.x) as usize] = room.kind;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let r = proj.cell_rect(x, y);
            let kind = zones[(y * w + x) as usize];
            if kind != Zone::Unmapped && r.intersects(clip) && !mask.is_wall(x, y) {
                tile(p, r, kind, GridPos { x, y }, mask);
            }
        }
    }
}

fn tile(p: &egui::Painter, r: Rect, kind: RoomZoneKind, c: sim_core::GridPos, walls: &WallMask) {
    use crate::theme::{FLOOR_GROUT, FLOOR_STERILE_A, FLOOR_STERILE_B};
    use sim_core::RoomZoneKind::*;
    // Broad resin panels and a coloured cove where the floor meets a wall.
    // Use room semantics and adjacency, so layouts stay interchangeable.
    let (floor, cove) = match kind {
        ColdStorage4C => (
            Color32::from_rgb(173, 207, 236),
            Color32::from_rgb(69, 123, 201),
        ),
        GeneralLab => {
            let even = (c.x.div_euclid(2) + c.y.div_euclid(2)).rem_euclid(2) == 0;
            (
                if even {
                    FLOOR_STERILE_A
                } else {
                    FLOOR_STERILE_B
                },
                Color32::from_rgb(72, 153, 194),
            )
        }
        OfficeRest => (
            Color32::from_rgb(207, 214, 234),
            Color32::from_rgb(123, 139, 192),
        ),
        ChangingRoom => (
            Color32::from_rgb(187, 221, 235),
            Color32::from_rgb(24, 149, 186),
        ),
        AnalyticalLab => (
            Color32::from_rgb(183, 226, 223),
            Color32::from_rgb(38, 161, 160),
        ),
        CleanroomGradeB => (
            Color32::from_rgb(218, 240, 246),
            Color32::from_rgb(29, 152, 185),
        ),
        CleanroomGradeC => (
            Color32::from_rgb(194, 230, 216),
            Color32::from_rgb(47, 156, 132),
        ),
        Unmapped => return,
    };
    let u = r.width();
    p.rect_filled(r.expand(0.42), 0., floor);
    let x = r.left_top();
    for (offset, end, major) in [
        (Vec2::Y, r.right_top(), c.y % 2 == 0),
        (Vec2::X, r.left_bottom(), c.x % 2 == 0),
    ] {
        if major || u >= 21. {
            let seam = if major {
                FLOOR_GROUT.gamma_multiply(0.63)
            } else {
                Color32::from_black_alpha(12)
            };
            p.line_segment([x, end], (0.8, seam));
            if u >= 27. && major {
                p.line_segment(
                    [x + offset, end + offset],
                    (0.8, Color32::from_white_alpha(108)),
                );
            }
        }
    }
    let lip = (u * 0.095).max(0.9);
    for (dx, dy, from, to) in [
        (0, -1, x, r.right_top()),
        (0, 1, r.left_bottom(), r.right_bottom()),
        (-1, 0, x, r.left_bottom()),
        (1, 0, r.right_top(), r.right_bottom()),
    ] {
        if !walls.is_wall(c.x + dx, c.y + dy) {
            continue;
        }
        let normal = Vec2::new(-dx as f32, -dy as f32);
        let stripe = normal * lip * 0.60;
        p.line_segment([from + stripe, to + stripe], (lip, cove));
        if u > 13. {
            let rim = normal * (lip * 1.22);
            p.line_segment(
                [from + rim, to + rim],
                (0.9, Color32::from_white_alpha(185)),
            );
        }
    }
}

pub(crate) fn zone_accent(kind: RoomZoneKind) -> Color32 {
    match kind {
        RoomZoneKind::Unmapped | RoomZoneKind::GeneralLab => Color32::from_rgb(160, 178, 196),
        RoomZoneKind::AnalyticalLab | RoomZoneKind::ChangingRoom => INFO_BLUE,
        RoomZoneKind::CleanroomGradeB => AUTO_CYAN,
        RoomZoneKind::CleanroomGradeC => INFO_BLUE,
        RoomZoneKind::ColdStorage4C => Color32::from_rgb(112, 214, 255),
        RoomZoneKind::OfficeRest => AMBER_BRIGHT,
    }
}

/// Mount short wayfinding signs on the wall so they cannot cover stored cases.
pub(super) fn campus_signs(p: &egui::Painter, proj: &CameraProjection, view: &WorldView) {
    let u = proj.cell_px;
    if u < 8. {
        return;
    }
    for room in &view.rooms {
        let Some(first) = room.cells.first() else {
            continue;
        };
        if !matches!(
            room.kind,
            RoomZoneKind::ColdStorage4C
                | RoomZoneKind::OfficeRest
                | RoomZoneKind::ChangingRoom
                | RoomZoneKind::CleanroomGradeC
        ) && !view
            .storage_slots
            .iter()
            .any(|s| room.cells.contains(&s.pos))
        {
            continue;
        }
        let top = room.cells.iter().map(|p| p.y).min().unwrap_or(first.y);
        let left = room.cells.iter().map(|p| p.x).min().unwrap_or(first.x);
        let right = room.cells.iter().map(|p| p.x).max().unwrap_or(first.x);
        let a = proj.cell_rect(left, top - 1);
        let b = proj.cell_rect(right, top - 1);
        let center = Pos2::new((a.left() + b.right()) * 0.5, a.center().y);
        let text = p.layout_no_wrap(
            room.name.clone(),
            FontId::proportional((u * 0.65).clamp(8., 14.)),
            Color32::WHITE,
        );
        let size = text.size() + Vec2::new(8., 2.);
        if size.x > b.right() - a.left() {
            continue;
        }
        let color = match room.kind {
            RoomZoneKind::OfficeRest => Color32::from_rgb(69, 72, 116),
            RoomZoneKind::ColdStorage4C => Color32::from_rgb(34, 83, 144),
            _ => Color32::from_rgb(19, 89, 100),
        };
        p.rect_filled(Rect::from_center_size(center, size), 2., color);
        p.galley(center - text.size() * 0.5, text, Color32::WHITE);
    }
}

fn draw_room_zone_badge(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    rm: &RoomView,
    dirty: bool,
) {
    let Some(&first) = rm.cells.first() else {
        return;
    };
    if proj.cell_px < 9.0_f32 {
        return;
    }
    let cap = view.room_capabilities.iter().find(|c| c.room == rm.id);
    let pct = f32::from(rm.cleanliness_permille) * 0.1_f32;
    let base_label = if proj.cell_px < 26.0 {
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
    let (label, cap_alert) = match cap {
        Some(c) if c.under_repair => (format!("{base_label} · 机组维修"), Some(WARN_YELLOW)),
        Some(c) if c.fault => (format!("{base_label} · 机组故障"), Some(DANGER_RED)),
        Some(c) if !c.supplied && c.reserve_left == 0 => {
            (format!("{base_label} · 断供失效!"), Some(DANGER_RED))
        }
        Some(c) if !c.supplied || c.supply_interrupted => (
            format!("{base_label} · 断供 余{}t", c.reserve_left),
            Some(WARN_YELLOW),
        ),
        _ => (base_label, None),
    };
    let accent = if dirty {
        DANGER_RED
    } else if let Some(col) = cap_alert {
        col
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
    let stroke_col = if dirty || cap_alert == Some(DANGER_RED) {
        DANGER_RED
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
    if let Some(c) = cap {
        draw_room_reserve_bar(painter, pill, c);
    }
}

fn draw_room_reserve_bar(painter: &egui::Painter, pill: Rect, cap: &RoomCapability) {
    if cap.supplied && cap.reserve_left >= cap.reserve_max {
        return;
    }
    let bar = Rect::from_min_size(
        Pos2::new(pill.left(), pill.bottom() + 2.0_f32),
        Vec2::new(pill.width(), 4.5_f32),
    );
    painter.rect_filled(bar, Rounding::same(1.5_f32), SLATE_INPUT);
    let max = cap.reserve_max.max(cap.reserve_left).max(1) as f32;
    let frac = (f32::from(cap.reserve_left) / max).clamp(0.0_f32, 1.0_f32);
    let col = if cap.reserve_left == 0 {
        DANGER_RED
    } else {
        WARN_YELLOW
    };
    if frac > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(
                bar.min,
                Vec2::new((bar.width() * frac).max(3.0), bar.height()),
            ),
            Rounding::same(1.5_f32),
            col,
        );
    }
    painter.rect_stroke(bar, Rounding::same(1.5_f32), Stroke::new(0.8_f32, col));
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
                    draw_interlocked_faces(
                        painter,
                        proj,
                        r,
                        door.pos,
                        lock,
                        occupant_dwell,
                        now_secs,
                    );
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
    proj: &CameraProjection,
    rect: Rect,
    cell: sim_core::GridPos,
    gate: &sim_core::InterlockView,
    occupant_dwell: Option<u16>,
    now_secs: f64,
) {
    for bay in [gate.bay_a, gate.bay_b].into_iter().flatten() {
        let br = proj.cell_rect(bay.x, bay.y).shrink(rect.width() * 0.16_f32);
        painter.rect_stroke(
            br,
            Rounding::same(3.0_f32),
            Stroke::new(1.2_f32, INFO_BLUE.gamma_multiply(0.55_f32)),
        );
        painter.text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            "让行位",
            FontId::proportional(8.0_f32),
            INFO_BLUE.gamma_multiply(0.85_f32),
        );
    }
    let pulse = (now_secs * 5.0).sin() as f32 * 0.5_f32 + 0.5_f32;
    let frame_col = match gate.phase {
        GatePhase::NoSupply | GatePhase::ExitBlocked => DANGER_RED,
        GatePhase::Dwelling => AMBER_BRIGHT,
        GatePhase::Approaching => INFO_BLUE,
        GatePhase::Entering | GatePhase::Exiting => WORK_EMERALD,
        GatePhase::Idle => AUTO_CYAN,
    };
    painter.rect_filled(rect.shrink(1.0), 2.0, Color32::from_rgb(49, 64, 76));
    painter.rect_stroke(
        rect.shrink(1.0),
        2.0,
        Stroke::new(
            1.6_f32,
            if matches!(gate.phase, GatePhase::ExitBlocked | GatePhase::NoSupply) {
                frame_col.gamma_multiply(0.55_f32 + 0.45_f32 * pulse)
            } else {
                frame_col.gamma_multiply(0.7_f32)
            },
        ),
    );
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
            if open {
                WORK_EMERALD
            } else if matches!(gate.phase, GatePhase::NoSupply | GatePhase::ExitBlocked) {
                DANGER_RED
            } else {
                AUTO_CYAN
            },
        );
        for direction in [-1., 1.] {
            painter.line_segment(
                [mid + tangent * direction, mid + tangent * (direction * gap)],
                leaf,
            );
        }
    }
    draw_interlock_phase_pill(painter, rect, gate, occupant_dwell);
}

fn draw_interlock_phase_pill(
    painter: &egui::Painter,
    rect: Rect,
    gate: &sim_core::InterlockView,
    occupant_dwell: Option<u16>,
) {
    let base = match gate.phase {
        GatePhase::NoSupply => Some(("断供闭锁", DANGER_RED)),
        GatePhase::ExitBlocked => Some(("出口受阻", DANGER_RED)),
        GatePhase::Dwelling => Some(("互锁停留", AMBER_BRIGHT)),
        GatePhase::Approaching => Some(("让行归位", INFO_BLUE)),
        GatePhase::Entering => Some(("入口开放", WORK_EMERALD)),
        GatePhase::Exiting => Some(("出口开放", WORK_EMERALD)),
        GatePhase::Idle => None,
    };
    let text = match (base, occupant_dwell, gate.queue_len) {
        (Some((lbl, col)), Some(t), q) if q > 0 => Some((format!("{lbl} {t}t 队{q}"), col)),
        (Some((lbl, col)), Some(t), _) => Some((format!("{lbl} {t}t"), col)),
        (Some((lbl, col)), None, q) if q > 0 => Some((format!("{lbl} 队{q}"), col)),
        (Some((lbl, col)), None, _) => Some((lbl.to_owned(), col)),
        (None, _, q) if q > 0 => Some((format!("排队 {q}"), WARN_YELLOW)),
        (None, _, _) => None,
    };
    let Some((label, col)) = text else {
        return;
    };
    let badge = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() - 8.0_f32),
        Vec2::new(70.0_f32, 15.0_f32),
    );
    painter.rect_filled(badge, Rounding::same(4.0_f32), NAMEPLATE_BG);
    painter.rect_stroke(badge, Rounding::same(4.0_f32), Stroke::new(1.0_f32, col));
    painter.text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.0_f32),
        col,
    );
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
    let leaf_fill = Color32::from_rgb(170, 207, 226);
    let glass = Color32::from_rgb(36, 155, 186);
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
    let (leaf_a, leaf_b) =
        split_door_leaves(frame.shrink((cell * 0.075).min(3.)), horizontal, open_frac);
    for (leaf, offset) in [(leaf_a, 0.72), (leaf_b, 0.28)] {
        painter.rect_filled(leaf, 1., Color32::from_rgb(180, 216, 235));
        let grip = if horizontal {
            Vec2::new(offset, 0.5)
        } else {
            Vec2::new(0.5, offset)
        };
        let size = if horizontal {
            Vec2::new(0.13, 0.5)
        } else {
            Vec2::new(0.5, 0.13)
        };
        painter.rect_filled(
            Rect::from_center_size(leaf.lerp_inside(grip), leaf.size() * size),
            0.6,
            WALL_OUTLINE,
        );
    }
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
