use crate::camera::CameraProjection;
use crate::theme::{WALL_CORE, WALL_FACE, WALL_OUTLINE, WALL_TOP};
use eframe::egui::{self, Color32, Painter, Rect, Shape, vec2};
use sim_core::WorldView;

pub(super) struct WallMask {
    w: i32,
    h: i32,
    stride: usize,
    cells: Vec<bool>,
}

impl WallMask {
    pub(super) fn from_view(view: &WorldView) -> Self {
        let w = view.room.width as i32;
        let h = view.room.height as i32;
        let stride = (w + 2).max(0) as usize;
        let rows = (h + 2).max(0) as usize;
        let mut cells = vec![false; stride * rows];
        let has_explicit_outline = view
            .rooms
            .iter()
            .any(|r| r.kind == sim_core::RoomZoneKind::Unmapped);
        for gy in -1..=h {
            for gx in -1..=w {
                if !has_explicit_outline && (gx == -1 || gx == w || gy == -1 || gy == h) {
                    cells[(gy + 1) as usize * stride + (gx + 1) as usize] = true;
                }
            }
        }
        for obs in &view.obstacles {
            if obs.x >= 0 && obs.x < w && obs.y >= 0 && obs.y < h {
                cells[(obs.y + 1) as usize * stride + (obs.x + 1) as usize] = true;
            }
        }
        Self {
            w,
            h,
            stride,
            cells,
        }
    }

    #[inline]
    pub(super) fn is_wall(&self, gx: i32, gy: i32) -> bool {
        if gx < -1 || gx > self.w || gy < -1 || gy > self.h {
            return false;
        }
        self.cells[(gy + 1) as usize * self.stride + (gx + 1) as usize]
    }
}

// Use signed world coordinates so panning never makes surface detail swim.
fn grain(x: i32, y: i32) -> u32 {
    let mut k = (x as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32).wrapping_mul(0x85eb_ca6b);
    k = (k ^ (k >> 16)).wrapping_mul(0x7feb_352d);
    k = (k ^ (k >> 15)).wrapping_mul(0x846c_a68b);
    k ^ (k >> 16)
}

// Outside the simulated floor. No objects, cell hits or walkable tiles are added.
pub(super) fn grounds(p: &Painter, proj: &CameraProjection) {
    let clip = p.clip_rect();
    let u = proj.cell_px;
    if u < 4. || !clip.is_positive() || !clip.is_finite() {
        return;
    }
    let lo = proj.screen_to_world(clip.min);
    let hi = proj.screen_to_world(clip.max);
    let stride = 5;
    let left = (lo.x.floor() as i32).div_euclid(stride);
    let top = (lo.y.floor() as i32).div_euclid(stride);
    let right = (hi.x.ceil() as i32).div_euclid(stride) + 1;
    let bottom = (hi.y.ceil() as i32).div_euclid(stride) + 1;
    let mut mesh = egui::Mesh::default();
    let pitch = (right - left + 1) as u32;
    for y in top..=bottom {
        for x in left..=right {
            let k = grain(x * stride, y * stride);
            let light = (k % 19) as u8;
            let c = Color32::from_rgb(51 + light, 135 + light, 125 + light);
            let pos = proj.world_to_screen(vec2((x * stride) as f32, (y * stride) as f32));
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos, c);
            if x > left && y > top {
                mesh.add_triangle(i - pitch - 1, i - pitch, i);
                mesh.add_triangle(i - pitch - 1, i, i - 1);
            }
        }
    }
    p.add(mesh);
    let w = proj.room.width as i32;
    let h = proj.room.height as i32;
    // A narrow maintenance apron separates the exterior wall from the lawn.
    // It is clipped to the outside of the world and has no interaction cells.
    let start = |a: f32| (a.floor() as i32 - 2).div_euclid(2) * 2;
    let grid = Rect::from_min_max(proj.cell_rect(0, 0).min, proj.cell_rect(w - 1, h - 1).max);
    let verge = grid.expand(2.05 * u);
    for y in (start(lo.y)..=hi.y.ceil() as i32 + 1).step_by(2) {
        for x in (start(lo.x)..=hi.x.ceil() as i32 + 1).step_by(2) {
            let k = grain(x, y);
            let dx = (k % 97) as f32 / 97.;
            let dy = ((k >> 8) % 89) as f32 / 89.;
            let c = proj.world_to_screen(vec2(x as f32 + dx, y as f32 + dy));
            if verge.contains(c) {
                continue;
            }
            let edge_distance = (x + 3)
                .abs()
                .min((x - w - 2).abs())
                .min((y + 3).abs())
                .min((y - h - 2).abs());
            if (k >> 16).is_multiple_of(5) || (edge_distance <= 1 && (x + y).rem_euclid(6) == 0) {
                scrub(p, c, u * (0.59 + dx * 0.60), k);
            } else if u >= 12. {
                for i in [-1., 0., 1.] {
                    let foot = c + vec2(i * 0.11, 0.) * u;
                    p.line_segment(
                        [foot, foot + vec2(i * 0.07, -0.15 - dy * 0.12) * u],
                        ((0.04 * u).max(0.7), Color32::from_white_alpha(42)),
                    );
                }
            }
        }
    }
    let slabs = Color32::from_rgb(136, 170, 181);
    let curb = Color32::from_rgb(181, 207, 218);
    let shadow = Color32::from_rgba_unmultiplied(6, 55, 70, 90);
    for (outer, inner, paint) in [
        (2.05, 1.95, shadow),
        (1.95, 1.83, curb),
        (1.83, 1.05, slabs),
        (1.05, 0., shadow),
    ] {
        let width = (outer - inner) * u;
        p.rect_stroke(grid.expand((outer + inner) * 0.5 * u), 0., (width, paint));
    }
    let span = grid.expand(1.85 * u);
    let joint = (1., Color32::from_black_alpha(35));
    for x in (0..w).step_by(2) {
        let sx = proj.cell_rect(x, 0).left();
        for y in [span.top(), span.bottom() - 0.85 * u] {
            let at = egui::pos2(sx, y);
            p.line_segment([at, at + vec2(0., 0.85) * u], joint);
        }
    }
    for y in (0..h).step_by(2) {
        let sy = proj.cell_rect(0, y).top();
        for x in [span.left(), span.right() - 0.85 * u] {
            let at = egui::pos2(x, sy);
            p.line_segment([at, at + vec2(0.85, 0.) * u], joint);
        }
    }
}

fn scrub(p: &Painter, c: egui::Pos2, u: f32, seed: u32) {
    p.add(Shape::ellipse_filled(
        c + vec2(0.21, 0.32) * u,
        vec2(0.9, 0.53) * u,
        Color32::from_black_alpha(74),
    ));
    let colors = if seed % 3 == 1 {
        [[23, 94, 84], [48, 145, 113], [111, 204, 150]]
    } else {
        [[19, 77, 80], [24, 117, 104], [60, 173, 131]]
    };
    for i in 0..7 {
        let dir = egui::Vec2::angled(i as f32 * 1.9 + seed as u8 as f32);
        let a = c + dir * u * (0.52 - 0.061 * i as f32);
        let r = u * (0.29 + ((seed >> (i * 3)) & 7) as f32 * 0.025);
        let [red, g, b] = colors[(i / 3) as usize];
        let tint = Color32::from_rgb(red, g, b);
        let points = (0..8)
            .map(|j| {
                let ray = egui::Vec2::angled(j as f32 * std::f32::consts::FRAC_PI_4);
                a + ray * r * (0.84 + 0.08 * ((seed >> (j * 3 + i)) & 3) as f32)
            })
            .collect();
        let edge = if i < 3 {
            Color32::from_rgb(22, 84, 81)
        } else {
            Color32::from_black_alpha(24)
        };
        p.add(Shape::convex_polygon(points, tint, (u * 0.041, edge)));
        p.line_segment(
            [a - vec2(0.56, 0.25) * r, a - vec2(0.01, 0.64) * r],
            (u * 0.065, Color32::from_white_alpha(32)),
        );
    }
}

pub(super) fn draw_linked_walls(p: &Painter, proj: &CameraProjection, mask: &WallMask) {
    for y in -1..=mask.h {
        for x in -1..=mask.w {
            if !mask.is_wall(x, y) {
                continue;
            }
            let r = proj.cell_rect(x, y);
            if !p.clip_rect().intersects(r.expand(proj.cell_px * 0.35)) {
                continue;
            }
            if !mask.is_wall(x, y + 1) {
                p.rect_filled(
                    Rect::from_min_size(r.left_bottom(), vec2(1., 0.24) * proj.cell_px),
                    0.,
                    Color32::from_rgba_unmultiplied(24, 64, 93, 55),
                );
            }
            if !mask.is_wall(x + 1, y) {
                p.rect_filled(
                    Rect::from_min_size(r.right_top(), vec2(0.105, 1.) * proj.cell_px),
                    0.,
                    Color32::from_rgba_unmultiplied(24, 64, 93, 36),
                );
            }
        }
    }
    for y in -1..=mask.h {
        for x in -1..=mask.w {
            let r = proj.cell_rect(x, y);
            if mask.is_wall(x, y) && r.intersects(p.clip_rect()) {
                wall(p, r, mask, x, y);
            }
        }
    }
}

fn wall(p: &Painter, r: Rect, mask: &WallMask, x: i32, y: i32) {
    let u = r.width();
    let n = mask.is_wall(x, y - 1);
    let s = mask.is_wall(x, y + 1);
    let w = mask.is_wall(x - 1, y);
    let e = mask.is_wall(x + 1, y);
    p.rect_filled(r.expand(0.4), 0., WALL_OUTLINE);
    let cap = Rect::from_min_max(
        r.min
            + vec2(
                if w { -1. } else { u * 0.075 },
                if n { -1. } else { u * 0.075 },
            ),
        r.max - vec2(if e { 0. } else { 0.075 }, if s { 0. } else { 0.075 }) * u,
    );
    p.rect_filled(cap, 0., WALL_FACE);
    let cap = Rect::from_min_max(cap.min, cap.max - vec2(0., if s { 0. } else { u * 0.2 }));
    p.rect_filled(cap, 0., WALL_CORE);
    if !n {
        p.line_segment(
            [cap.left_top(), cap.right_top()],
            ((u * 0.08).max(1.), WALL_TOP),
        );
    }
    if !w {
        p.line_segment(
            [cap.left_top(), cap.left_bottom()],
            ((u * 0.07).max(1.), WALL_TOP),
        );
    }

    if !s {
        p.line_segment([cap.left_bottom(), cap.right_bottom()], (1., WALL_OUTLINE));
    }
    if u > 18. {
        if !s {
            let inset = vec2(0., u * 0.053);
            p.line_segment(
                [cap.left_bottom() + inset, cap.right_bottom() + inset],
                (u * 0.059, WALL_CORE),
            );
        }
        if !e {
            let inset = vec2(u * 0.064, 0.);
            p.line_segment(
                [cap.right_top() - inset, cap.right_bottom() - inset],
                (u * 0.084, WALL_FACE),
            );
        }
    }
    if (w && e && !n && !s && x % 3 == 0) || (s && n && !w && !e && y % 3 == 0) {
        let end = if n {
            cap.right_top()
        } else {
            cap.left_bottom()
        };
        let axis = if n { vec2(0., 1.) } else { vec2(1., 0.) };
        p.line_segment([cap.min, end], ((u * 0.08).max(0.8), WALL_FACE));
        if u > 20. {
            let edge = axis * (u * 0.065);
            p.line_segment([cap.min + edge, end + edge], (1., WALL_TOP));
        }
    }
}

#[test]
fn offsite_terrain_stays_outside_the_selectable_grid() {
    let proj = CameraProjection {
        diagnostics: false,
        board_origin: egui::pos2(200., 140.),
        cell_px: 24.,
        room: sim_core::RoomRect {
            width: 8,
            height: 6,
        },
    };
    for (x, y) in [(-3, 0), (2, -2), (8, 4), (5, 7)] {
        let point = proj.cell_rect(x, y).center();
        assert_eq!(proj.screen_to_grid(point), None);
        let mapped = proj.screen_to_world(point);
        assert_eq!(
            grain(mapped.x.floor() as i32, mapped.y.floor() as i32),
            grain(x, y)
        );
    }
    assert!(proj.screen_to_grid(proj.cell_rect(0, 0).center()).is_some());
}
