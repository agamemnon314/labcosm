use super::walls::WallMask;
use crate::camera::CameraProjection;
use eframe::egui::{self, Color32 as C, Painter, Pos2, Rect, vec2};
use sim_core::{GridPos, RoomZoneKind as Zone, WorldView};

const EDGE: C = C::from_rgb(23, 31, 38);
const AMBER: C = C::from_rgb(247, 203, 136);

fn palette(kind: Zone) -> C {
    match kind {
        Zone::ColdStorage4C => C::from_rgb(54, 83, 108),
        Zone::GeneralLab => C::from_rgb(49, 68, 83),
        Zone::OfficeRest => C::from_rgb(104, 73, 53),
        Zone::AnalyticalLab => C::from_rgb(65, 94, 99),
        Zone::CleanroomGradeB => C::from_rgb(71, 102, 100),
        Zone::CleanroomGradeC => C::from_rgb(70, 99, 89),
        Zone::Unmapped => EDGE,
    }
}

// One soft pool of light in floor coordinates. It has no simulation meaning.
pub(super) fn pool(p: &Painter, center: Pos2, radius: f32, tint: C) {
    if !p.clip_rect().expand(radius).contains(center) {
        return;
    }
    let mut m = egui::Mesh::default();
    m.colored_vertex(center, tint);
    for i in 0..24 {
        let dir = egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 24.);
        m.colored_vertex(center + dir * radius, C::TRANSPARENT);
        m.add_triangle(0, i + 1, 1 + (i + 1) % 24);
    }
    p.add(m);
}

fn tile(p: &Painter, r: Rect, kind: Zone, c: GridPos) {
    let u = r.width();
    p.rect_filled(r.expand(0.35), 0., palette(kind));
    let hash = ((c.x * 43 + c.y * 19 + c.x * c.y * 17) % 11) as u8;
    if kind == Zone::OfficeRest {
        for i in 0..3 {
            let y = r.top() + u * i as f32 / 3.;
            let piece = Rect::from_min_size(egui::pos2(r.left(), y), vec2(u, u / 3.));
            p.rect_filled(piece, 0., C::from_black_alpha((hash + 9 * i) % 22));
            p.line_segment(
                [piece.left_top(), piece.right_top()],
                (0.75, C::from_black_alpha(48)),
            );
        }
    } else {
        p.rect_filled(r, 0., C::from_black_alpha(hash));
        p.line_segment(
            [r.left_top(), r.right_top()],
            (0.65, C::from_black_alpha(27)),
        );
    }
    p.line_segment(
        [r.left_top(), r.left_bottom()],
        (0.65, C::from_black_alpha(20)),
    );
    if u > 38. {
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            (0.6, C::from_white_alpha(14)),
        );
    }
}

fn wall(p: &Painter, r: Rect, mask: &WallMask, x: i32, y: i32) {
    let u = r.width();
    let n = mask.is_wall(x, y - 1);
    let s = mask.is_wall(x, y + 1);
    let w = mask.is_wall(x - 1, y);
    let e = mask.is_wall(x + 1, y);
    p.rect_filled(r.expand(0.4), 0., EDGE);
    let cap = Rect::from_min_max(
        r.min + vec2(if w { 0. } else { 0.14 }, if n { 0. } else { 0.14 }) * u,
        r.max - vec2(if e { 0. } else { 0.14 }, if s { 0. } else { 0.14 }) * u,
    );
    p.rect_filled(cap, 0., C::from_rgb(74, 74, 77));
    if !n {
        p.line_segment(
            [cap.left_top(), cap.right_top()],
            (1., C::from_white_alpha(70)),
        );
    }
    if !w {
        p.line_segment(
            [cap.left_top(), cap.left_bottom()],
            (1., C::from_white_alpha(45)),
        );
    }
    if w && e && !n && !s || s && n && !w && !e {
        let vertical = n;
        let dir = if vertical {
            egui::Vec2::Y
        } else {
            egui::Vec2::X
        };
        let side = vec2(dir.y, dir.x);
        for offset in [-0.095, 0.095] {
            let mid = cap.center() + side * offset * u;
            let ends = [mid - dir * u * 0.5, mid + dir * u * 0.5];
            p.line_segment(ends, (u * 0.12, EDGE));
            p.line_segment(ends, (u * 0.055, C::from_rgb(144, 117, 92)));
        }
        if (x + y) % 3 == 0 {
            p.line_segment(
                [
                    cap.center() - side * u * 0.23,
                    cap.center() + side * u * 0.23,
                ],
                (u * 0.1, EDGE),
            );
        }
    }
}

pub(super) fn draw(
    p: &Painter,
    proj: &CameraProjection,
    v: &WorldView,
    mask: &WallMask,
    hover: Option<GridPos>,
) {
    let (w, h) = (v.room.width as i32, v.room.height as i32);
    let u = proj.cell_px;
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
                tile(p, r, kind, GridPos { x, y });
            }
        }
    }
    let bounds = Rect::from_min_max(proj.board_origin, proj.cell_rect(w - 1, h - 1).max);
    let light = p.with_clip_rect(clip.intersect(bounds));
    for room in &v.rooms {
        for f in &room.furnishings {
            if matches!(
                f.kind,
                sim_core::FurnitureKind::Worktable | sim_core::FurnitureKind::Console
            ) {
                pool(
                    &light,
                    proj.footprint_rect(f.pos, f.size).center(),
                    3.4 * u,
                    C::from_rgba_unmultiplied(255, 189, 106, 93),
                );
            }
        }
    }
    for st in &v.stations {
        let center = proj
            .footprint_rect(st.footprint_pos, st.footprint_size)
            .center();
        pool(
            &light,
            center,
            u * 3.1,
            C::from_rgba_unmultiplied(245, 232, 174, 55),
        );
    }
    for d in &v.doors {
        let r = proj.cell_rect(d.pos.x, d.pos.y);
        pool(
            &light,
            r.center(),
            u * 1.8,
            C::from_rgba_unmultiplied(255, 207, 134, 97),
        );
        p.rect_filled(r.shrink(u * 0.13), 0., AMBER);
    }
    for y in -1..=h {
        for x in -1..=w {
            let r = proj.cell_rect(x, y);
            if !mask.is_wall(x, y) || !r.expand(u).intersects(clip) {
                continue;
            }
            for i in 1..=3 {
                p.rect_filled(r.expand(u * i as f32 * 0.09), 0., C::from_black_alpha(21));
            }
        }
    }
    for y in -1..=h {
        for x in -1..=w {
            let r = proj.cell_rect(x, y);
            if mask.is_wall(x, y) && r.intersects(clip) {
                wall(p, r, mask, x, y);
            }
        }
    }
    super::environment::draw_room_zones_underlay(p, proj, v, 0.);
    if let Some(c) = hover {
        p.rect_stroke(proj.cell_rect(c.x, c.y).shrink(1.), 2., (1., AMBER));
    }
}
