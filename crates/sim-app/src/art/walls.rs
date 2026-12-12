use crate::camera::CameraProjection;
use crate::theme::{WALL_CORE, WALL_FACE, WALL_OUTLINE, WALL_TOP};
use eframe::egui::{Painter, Rect, vec2};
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

pub(super) fn draw_linked_walls(p: &Painter, proj: &CameraProjection, mask: &WallMask) {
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
        p.line_segment([cap.left_top(), cap.right_top()], (1., WALL_TOP));
    }
    if !w {
        p.line_segment([cap.left_top(), cap.left_bottom()], (1., WALL_TOP));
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
