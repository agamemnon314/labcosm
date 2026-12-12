use crate::camera::CameraProjection;
use crate::theme::{WALL_CORE, WALL_FACE, WALL_OUTLINE, WALL_TOP, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::WorldView;

pub(super) struct WallMask {
    w: i32,
    h: i32,
    stride: usize,
    cells: Vec<bool>,
}

impl WallMask {
    pub(super) fn from_view(view: &WorldView, diagnostics: bool) -> Self {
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
                if !has_explicit_outline
                    && (gx == -1 || gx == w || gy == -1 || gy == h)
                    && !(diagnostics && gy == h && gx == 1)
                {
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

pub(super) fn draw_wall_shadows(
    painter: &egui::Painter,
    proj: &CameraProjection,
    wall_mask: &WallMask,
    w: i32,
    h: i32,
    cell: f32,
) {
    for gy in -1..=h {
        for gx in -1..=w {
            if wall_mask.is_wall(gx, gy) {
                let r = proj.cell_rect(gx, gy);
                if gy + 1 >= 0 && gy + 1 < h && gx >= 0 && gx < w && !wall_mask.is_wall(gx, gy + 1)
                {
                    let s_shadow = Rect::from_min_max(
                        Pos2::new(r.left(), r.bottom()),
                        Pos2::new(r.right(), r.bottom() + cell * 0.24_f32),
                    );
                    painter.rect_filled(
                        s_shadow,
                        0.0,
                        Color32::from_rgba_unmultiplied(12, 18, 26, 72),
                    );
                }
                if gx + 1 >= 0 && gx + 1 < w && gy >= 0 && gy < h && !wall_mask.is_wall(gx + 1, gy)
                {
                    let e_shadow = Rect::from_min_max(
                        Pos2::new(r.right(), r.top() + cell * 0.12_f32),
                        Pos2::new(r.right() + cell * 0.16_f32, r.bottom()),
                    );
                    painter.rect_filled(
                        e_shadow,
                        0.0,
                        Color32::from_rgba_unmultiplied(12, 18, 26, 48),
                    );
                }
            }
        }
    }
}

pub(super) fn draw_linked_walls(
    painter: &egui::Painter,
    proj: &CameraProjection,
    wall_mask: &WallMask,
    w: i32,
    h: i32,
) {
    for gy in -1..=h {
        for gx in -1..=w {
            if wall_mask.is_wall(gx, gy) {
                let is_interior = gx >= 0 && gx < w && gy >= 0 && gy < h;
                draw_linked_wall_tile(
                    painter,
                    proj.cell_rect(gx, gy),
                    wall_mask.is_wall(gx, gy - 1),
                    wall_mask.is_wall(gx + 1, gy),
                    wall_mask.is_wall(gx, gy + 1),
                    wall_mask.is_wall(gx - 1, gy),
                    is_interior,
                );
            }
        }
    }
}

fn draw_linked_wall_tile(
    painter: &egui::Painter,
    cell_rect: Rect,
    link_n: bool,
    link_e: bool,
    link_s: bool,
    link_w: bool,
    is_interior: bool,
) {
    let core_rect = cell_rect;
    painter.rect_filled(core_rect, 0.0, WALL_CORE);

    if !link_s {
        let face_h = (cell_rect.height() * 0.24_f32).max(6.0_f32);
        let face_rect = Rect::from_min_max(
            Pos2::new(core_rect.left(), core_rect.bottom() - face_h),
            core_rect.right_bottom(),
        );
        painter.rect_filled(face_rect, 0.0, WALL_FACE);
        painter.line_segment(
            [
                Pos2::new(face_rect.left(), face_rect.top()),
                Pos2::new(face_rect.right(), face_rect.top()),
            ],
            Stroke::new(1.2_f32, WALL_OUTLINE),
        );
        painter.line_segment(
            [
                Pos2::new(face_rect.left() + 2.0_f32, face_rect.bottom() - 2.0_f32),
                Pos2::new(face_rect.right() - 2.0_f32, face_rect.bottom() - 2.0_f32),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(150, 170, 190, 60)),
        );
    }

    draw_wall_cap_and_border(
        painter,
        core_rect,
        cell_rect,
        link_n,
        link_e,
        link_s,
        link_w,
        is_interior,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_wall_cap_and_border(
    painter: &egui::Painter,
    core_rect: Rect,
    cell_rect: Rect,
    link_n: bool,
    link_e: bool,
    link_s: bool,
    link_w: bool,
    is_interior: bool,
) {
    let cap_inset = (cell_rect.width() * 0.08_f32).clamp(1.0_f32, 3.5_f32);
    let south_reserve = if link_s {
        0.0_f32
    } else {
        (cell_rect.height() * 0.24_f32).max(6.0_f32)
    };
    let cap_rect = Rect::from_min_max(
        Pos2::new(
            if link_w {
                core_rect.left()
            } else {
                core_rect.left() + cap_inset
            },
            if link_n {
                core_rect.top()
            } else {
                core_rect.top() + cap_inset
            },
        ),
        Pos2::new(
            if link_e {
                core_rect.right()
            } else {
                core_rect.right() - cap_inset
            },
            (core_rect.bottom() - south_reserve).max(core_rect.top() + 6.0_f32),
        ),
    );
    let top_tint = if is_interior {
        Color32::from_rgb(116, 130, 146)
    } else {
        WALL_TOP
    };
    painter.rect_filled(cap_rect, 0.0, top_tint);

    if !link_n {
        painter.line_segment(
            [cap_rect.left_top(), cap_rect.right_top()],
            Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(210, 224, 238, 120)),
        );
    }

    let border_stroke = Stroke::new(1.6_f32, WALL_OUTLINE);
    if !link_n {
        painter.line_segment([core_rect.left_top(), core_rect.right_top()], border_stroke);
    }
    if !link_s {
        painter.line_segment(
            [core_rect.left_bottom(), core_rect.right_bottom()],
            border_stroke,
        );
    }
    if !link_w {
        painter.line_segment(
            [core_rect.left_top(), core_rect.left_bottom()],
            border_stroke,
        );
    }
    if !link_e {
        painter.line_segment(
            [core_rect.right_top(), core_rect.right_bottom()],
            border_stroke,
        );
    }
}

pub(super) fn draw_airlock_door(painter: &egui::Painter, cell_rect: Rect, now_secs: f64) {
    let frame_rect = cell_rect.shrink2(Vec2::new(0.0_f32, cell_rect.height() * 0.08_f32));
    painter.rect_filled(
        frame_rect,
        Rounding::same(2.0),
        Color32::from_rgb(44, 54, 66),
    );
    painter.rect_stroke(
        frame_rect,
        Rounding::same(2.0),
        Stroke::new(1.6_f32, WALL_OUTLINE),
    );

    let gap = 1.5_f32;
    let mid_x = frame_rect.center().x;
    let left_leaf = Rect::from_min_max(
        frame_rect.left_top() + Vec2::new(3.0_f32, 3.0_f32),
        Pos2::new(mid_x - gap * 0.5_f32, frame_rect.bottom() - 3.0_f32),
    );
    let right_leaf = Rect::from_min_max(
        Pos2::new(mid_x + gap * 0.5_f32, frame_rect.top() + 3.0_f32),
        frame_rect.right_bottom() - Vec2::new(3.0_f32, 3.0_f32),
    );
    painter.rect_filled(
        left_leaf,
        Rounding::same(1.5),
        Color32::from_rgb(86, 102, 118),
    );
    painter.rect_filled(
        right_leaf,
        Rounding::same(1.5),
        Color32::from_rgb(86, 102, 118),
    );

    let glass = Color32::from_rgb(38, 128, 152);
    painter.rect_filled(left_leaf.shrink2(Vec2::new(4.0_f32, 7.0_f32)), 1.0, glass);
    painter.rect_filled(right_leaf.shrink2(Vec2::new(4.0_f32, 7.0_f32)), 1.0, glass);

    let blink = ((now_secs * 2.2).sin() as f32 * 0.5_f32 + 0.5_f32) * 0.5_f32 + 0.5_f32;
    painter.circle_filled(
        Pos2::new(frame_rect.right() - 5.0_f32, frame_rect.top() + 5.0_f32),
        2.3_f32,
        WORK_EMERALD.gamma_multiply(blink),
    );
}
