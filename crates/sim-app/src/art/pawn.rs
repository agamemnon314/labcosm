use super::containers::draw_carry_tray;
use super::palette::{WARN_YELLOW_BG_SOLID, WorkerPalette, palette_for};
use super::pawn_ergo::{
    draw_nameplate_fatigue_and_gown_badge, draw_pawn_ergo_status_pill, draw_worker_training_badge,
    effective_gown_palette,
};
use crate::camera::CameraProjection;
use crate::theme::{AMBER_BRIGHT, NAMEPLATE_BG, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD};
use crate::tween::{PawnVisualState, Rot4};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use eframe::egui::{Painter, Shape, pos2, vec2};
use sim_core::{WorkerView, WorldView};

use sim_core::{CleanroomGown, WorkerId, WorkerRole};
use std::collections::BTreeMap;

const INK: Color32 = Color32::from_rgb(27, 23, 22);

/// A bust is built in local coordinates, looking south for the roster.
/// Its centre is the tile origin. Only the profile is reflected.
struct Figure {
    layers: Vec<Shape>,
    facing: Rot4,
    pal: WorkerPalette,
}

impl Figure {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(if self.facing == Rot4::West { -x } else { x }, y)
    }

    fn patch(&mut self, points: &[(f32, f32)], fill: Color32, border: f32) {
        let points = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.layers
            .push(Shape::convex_polygon(points, fill, (border, INK)));
    }

    fn disk(&mut self, x: f32, y: f32, r: f32, color: Color32) {
        self.layers
            .push(Shape::circle_filled(self.at(x, y), r, color));
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, color: Color32) {
        self.layers.push(Shape::line_segment(
            [self.at(a.0, a.1), self.at(b.0, b.1)],
            (w, color),
        ));
    }

    fn uniform(&mut self, side: bool, build: f32) {
        let w = if side { 23. } else { 29. } + build;
        let pal = self.pal;
        self.patch(
            &[
                (-w, -2.),
                (-w + 5., -15.),
                (-12., -23.),
                (12., -23.),
                (w - 5., -15.),
                (w, -2.),
                (w - 2., 21.),
                (w - 7., 34.),
                (10., 40.),
                (-9., 40.),
                (-w + 7., 34.),
                (-w + 2., 21.),
            ],
            pal.coat,
            4.2,
        );
        let seam = Color32::from_black_alpha(104);
        let shade = Color32::from_black_alpha(42);
        self.patch(
            &[
                (-w + 3., 7.),
                (-w + 10., 22.),
                (0., 30.),
                (w - 7., 26.),
                (w - 9., 32.),
                (9., 38.),
                (-8., 38.),
                (-w + 9., 32.),
            ],
            shade,
            0.,
        );
        self.line(
            (-w + 4., -1.),
            (-w + 6., 14.),
            3.,
            Color32::from_white_alpha(66),
        );
        if self.facing == Rot4::North {
            self.patch(
                &[(-18., -12.), (18., -12.), (11., -2.), (-11., -2.)],
                pal.trim,
                2.,
            );
            self.line((-w + 3., 4.), (w - 3., 4.), 1.7, seam);
            self.line((0., 4.), (0., 27.), 1.3, shade);
            return;
        }
        let m = if side { 14. } else { 0. };
        self.patch(&[(m - 14., -16.), (m + 9., -16.), (m, 11.)], pal.trim, 1.6);
        for sign in [-1., 1.] {
            if side && sign > 0. {
                continue;
            }
            self.patch(
                &[
                    (m + sign * 13., -15.),
                    (m + sign * 18., -6.),
                    (m, 14.),
                    (m + sign * 7., -7.),
                ],
                Color32::from_white_alpha(62),
                1.6,
            );
        }
        self.line((m, 12.), (m, 34.), 1.8, seam);
        for y in [16., 24.] {
            self.disk(m - 3.5, y, 1.2, seam);
        }
        let x = if side { -8. } else { 10. };
        self.patch(
            &[(x, 4.), (x + 12., 4.), (x + 12., 14.), (x, 14.)],
            pal.trim,
            1.4,
        );
        self.line((x + 2., 10.), (x + 10., 10.), 3., Color32::from_gray(245));
    }

    fn head(&mut self, w: &WorkerView, side: bool) {
        let back = self.facing == Rot4::North;
        let pal = self.pal;
        let style = w.id.0 % 9;
        let hood = !w.gown.is_default();
        let crown = if hood { pal.coat } else { pal.hair };
        let narrow = (w.id.0 / 3) % 2 == 1;
        let offset = if side {
            if narrow { 7. } else { 5. }
        } else {
            0.
        };
        let hw = if narrow { 24. } else { 27. };
        let start = self.layers.len();
        if !hood && matches!(style, 1 | 5 | 7) {
            let (x, y) = if style == 7 {
                (-24., -39.)
            } else {
                (-18., -65.)
            };
            self.disk(x, y, 14., INK);
            self.disk(x, y, 10.8, crown);
            if style == 7 {
                self.patch(
                    &[
                        (-34., -37.),
                        (-20., -39.),
                        (-21., -10.),
                        (-31., 1.),
                        (-36., -16.),
                    ],
                    crown,
                    3.,
                );
            }
        }
        let long = !hood && matches!(style, 2 | 5 | 8);
        let bottom = if long { -6. } else { -17. };
        self.patch(
            &[
                (-hw, -54.),
                (-hw + 4., -65.),
                (-12., -73.),
                (7., -74.),
                (hw - 6., -68.),
                (hw, -54.),
                (hw + 1., -35.),
                (hw - 3., bottom - 4.),
                (6., bottom),
                (-hw + 5., bottom - 1.),
                (-hw - 2., -31.),
            ],
            crown,
            3.8,
        );
        if !back {
            self.face(w, style, side, hood, hw);
        } else if hood {
            self.line((-20., -33.), (20., -33.), 4., pal.trim);
        } else {
            for x in [-14., -5., 7., 16.] {
                self.line(
                    (x, -39.),
                    (x - 3., bottom - 4.),
                    2.6,
                    Color32::from_black_alpha(46),
                );
            }
        }
        self.line((-18., -61.), (-8., -67.), 3., Color32::from_white_alpha(37));
        for layer in &mut self.layers[start..] {
            layer.translate(self.facing.as_unit_vec() * offset);
        }
    }

    fn face(&mut self, w: &WorkerView, style: u32, side: bool, hood: bool, hw: f32) {
        let pal = self.pal;
        let x = if side { 8. } else { 0. };
        let cheek = hw - 5.;
        self.patch(
            &[
                (x - cheek, -47.),
                (x - 14., -59.),
                (x + 13., -59.),
                (x + cheek, -48.),
                (x + cheek, -32.),
                (x + cheek - 4., -22.),
                (x + 8., -15.),
                (x - 6., -15.),
                (x - cheek + 2., -24.),
            ],
            pal.skin,
            3.,
        );
        if hood {
            self.patch(
                &[
                    (x - 18., -46.),
                    (x + 18., -46.),
                    (x + 16., -32.),
                    (x - 16., -32.),
                ],
                Color32::from_rgb(132, 192, 202),
                2.4,
            );
            if w.gown == CleanroomGown::SterileSuitB {
                self.patch(
                    &[
                        (x - 18., -31.),
                        (x + 18., -31.),
                        (x + 10., -17.),
                        (x - 9., -17.),
                    ],
                    pal.coat,
                    2.,
                );
            }
        } else {
            if side {
                self.patch(
                    &[
                        (-21., -56.),
                        (5., -57.),
                        (1., -35.),
                        (-7., -21.),
                        (-22., -28.),
                    ],
                    pal.hair,
                    0.,
                );
                self.disk(-1., -33., 5.8, INK);
                self.disk(0., -33., 4.5, pal.skin);
            }
            self.fringe(style, side);
        }
        self.features(x, style, hood, side, pal.hair);
    }

    fn features(&mut self, x: f32, style: u32, hood: bool, side: bool, hair: Color32) {
        for dx in [-10., 10.] {
            if side && dx < 0. {
                continue;
            }
            self.line((x + dx, -39.5), (x + dx, -36.5), 5.3, INK);
            if !hood && matches!(style, 3 | 8) {
                self.layers
                    .push(Shape::circle_stroke(self.at(x + dx, -38.), 7., (1.9, INK)));
            }
        }
        if !hood && matches!(style, 3 | 8) && !side {
            self.line((-3., -38.), (3., -38.), 2., INK);
        }
        if !hood && style == 4 {
            self.patch(
                &[
                    (x - 15., -28.),
                    (x + 16., -27.),
                    (x + 10., -15.),
                    (x - 8., -15.),
                ],
                hair,
                1.8,
            );
        }
    }

    fn fringe(&mut self, style: u32, side: bool) {
        let h = self.pal.hair;
        let edge = if side { 26. } else { 22. };
        match style {
            6 => self.line((-14., -57.), (13., -58.), 3., Color32::from_black_alpha(40)),
            0 | 4 => self.patch(
                &[
                    (-24., -52.),
                    (-12., -65.),
                    (14., -66.),
                    (edge, -52.),
                    (4., -48.),
                    (-18., -49.),
                ],
                h,
                0.,
            ),
            2 | 3 => {
                for (x, y) in [(-19., -55.), (-6., -57.), (8., -57.), (19., -54.)] {
                    self.disk(x, y, 10., h);
                }
            }
            _ => {
                self.patch(
                    &[
                        (-25., -55.),
                        (-10., -66.),
                        (edge, -59.),
                        (-4., -48.),
                        (-21., -39.),
                    ],
                    h,
                    0.,
                );
                self.patch(&[(7., -60.), (edge, -59.), (edge, -41.)], h, 0.);
            }
        }
    }

    fn build(w: &WorkerView, facing: Rot4) -> Shape {
        let mut fig = Self {
            layers: Vec::with_capacity(20),
            facing,
            pal: effective_gown_palette(w, palette_for(w)),
        };
        let side = matches!(facing, Rot4::East | Rot4::West);
        fig.uniform(side, (w.id.0.wrapping_mul(7) % 5) as f32 - 2.);
        fig.head(w, side);
        Shape::Vec(fig.layers)
    }
}

#[derive(Default)]
pub(crate) struct Portraits(BTreeMap<WorkerId, (WorkerRole, CleanroomGown, Shape)>);

impl Portraits {
    pub(crate) fn draw(&mut self, p: &Painter, r: Rect, w: &WorkerView) {
        let make = || (w.role, w.gown, Figure::build(w, Rot4::South));
        let entry = self.0.entry(w.id).or_insert_with(make);
        if entry.0 != w.role || entry.1 != w.gown {
            *entry = make();
        }
        let mut shape = entry.2.clone();
        shape.scale(r.width() / 84.);
        shape.translate((r.center() + Vec2::Y * r.height() * 0.43).to_vec2());
        p.rect_filled(r, 0., Color32::from_rgb(53, 61, 65));
        p.with_clip_rect(r.intersect(p.clip_rect())).add(shape);
        p.rect_stroke(r, 0., (1., Color32::from_gray(139)));
    }
}

/// Short torso, bent knees and a mug, on the same scale as standing staff.
/// Only the campaign's confirmed seat bookings use this pose.
pub(super) fn draw_seated(p: &Painter, center: Pos2, w: &WorkerView, cell: f32) {
    let pal = palette_for(w);
    let mut fig = Figure {
        layers: Vec::with_capacity(28),
        facing: Rot4::South,
        pal,
    };
    let blue = Color32::from_rgb(46, 91, 130);
    fig.patch(
        &[(-37., -20.), (37., -20.), (37., 27.), (-37., 27.)],
        blue,
        4.,
    );
    for side in [-1., 1.] {
        let x = side * 17.;
        fig.line((x, 16.), (x + side * 5., 41.), 18., INK);
        fig.line((x, 14.), (x + side * 5., 36.), 11., pal.trim);
        fig.line((x + side * 5., 43.), (x + side * 11., 43.), 12., INK);
    }
    fig.patch(
        &[(-29., -9.), (0., -20.), (29., -9.), (24., 17.), (-24., 17.)],
        pal.coat,
        4.,
    );
    fig.head(w, false);
    for side in [-1., 1.] {
        fig.line((side * 26., 2.), (side * 13., 14.), 13., INK);
        fig.line((side * 26., 2.), (side * 13., 14.), 8., pal.coat);
    }
    fig.patch(
        &[(-11., 6.), (11., 6.), (9., 23.), (-9., 23.)],
        Color32::from_rgb(249, 163, 67),
        3.,
    );
    fig.line((-8., 7.), (8., 7.), 4., INK);
    let mut shape = Shape::Vec(fig.layers);
    shape.scale(cell * 0.0094);
    shape.translate((center - Vec2::Y * cell * 0.42).to_vec2());
    p.add(shape);
}

pub(super) fn draw_researcher_pawn(
    painter: &Painter,
    center: Pos2,
    proj: &CameraProjection,
    view: &WorldView,
    worker: &WorkerView,
    pose: Option<&PawnVisualState>,
    now_secs: f64,
) {
    let facing = pose.map_or(Rot4::South, |p| p.facing);
    let cell = proj.cell_px;
    let u = cell / 100.;
    let pal = effective_gown_palette(worker, palette_for(worker));
    let waiting = crate::tween::waiting(view, worker);
    let step = if crate::tween::walking(worker) {
        pose.map_or(0., |p| p.walk_phase.sin())
    } else {
        0.
    };
    let pos = center - Vec2::Y * (step.abs() * u * 3.);
    let working = !worker.moving
        && worker.busy
        && !waiting
        && view.stations.iter().any(|s| {
            s.has_interaction_spot(worker.pos)
                && s.occupied_by.is_some_and(|o| o.worker_id == worker.id)
        });
    let dir = facing.as_unit_vec();
    let reach = if working {
        pose.map_or(0., |p| p.work_phase.sin() * 3.)
    } else {
        0.
    };
    painter.add(Shape::ellipse_filled(
        center + vec2(2., 34.) * u,
        vec2(38., 14.) * u,
        Color32::from_black_alpha(88),
    ));
    let mut body = Figure::build(worker, facing);
    body.scale(u);
    body.translate(pos.to_vec2() + dir * reach * u);
    painter.add(body);
    if working {
        for sign in [-1., 1.] {
            let hand = pos + (dir * (34. + sign * reach) + vec2(-dir.y, dir.x) * sign * 21.) * u;
            painter.circle(
                hand,
                7. * u,
                Color32::from_rgb(101, 174, 165),
                ((u * 2.).max(0.8), INK),
            );
        }
    }
    let case = match facing {
        Rot4::North => vec2(30., -8.),
        Rot4::South => vec2(0., 18.),
        _ => vec2(dir.x * 32., 6.),
    };
    draw_carry_tray(
        painter,
        pos + case * u,
        cell,
        view,
        worker,
        proj.diagnostics,
    );
    if !proj.diagnostics && worker.gowning_ticks_left > 0 && cell >= 12. {
        draw_pawn_ergo_status_pill(painter, pos, (cell / 52.).clamp(0.7, 1.1), worker, now_secs);
    }
    if proj.diagnostics {
        let scale = (cell / 72.).clamp(0.55, 2.);
        draw_pawn_wait_badge(painter, pos, scale, waiting, now_secs);
        draw_pawn_ergo_status_pill(painter, pos, scale, worker, now_secs);
        draw_worker_training_badge(painter, pos, scale, view, worker);
        draw_pawn_nameplate(painter, center, cell, worker, pal, waiting);
    }
}

fn draw_pawn_wait_badge(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    is_waiting: bool,
    now_secs: f64,
) {
    if !is_waiting {
        return;
    }
    let pulse = ((now_secs * 4.0).sin() as f32 * 0.5_f32 + 0.5_f32) * 2.2_f32;
    let badge_pos = Pos2::new(pos.x + 15.5_f32 * scale, pos.y - 10.5_f32 * scale - pulse);
    painter.circle_filled(badge_pos, 7.0_f32 * scale, WARN_YELLOW_BG_SOLID);
    painter.circle_stroke(
        badge_pos,
        7.0_f32 * scale,
        Stroke::new(1.2_f32, WARN_YELLOW),
    );
    painter.text(
        badge_pos,
        egui::Align2::CENTER_CENTER,
        "等",
        FontId::proportional(8.5_f32 * scale),
        AMBER_BRIGHT,
    );
}

fn draw_pawn_nameplate(
    painter: &egui::Painter,
    center: Pos2,
    cell: f32,
    worker: &WorkerView,
    pal: WorkerPalette,
    is_waiting: bool,
) {
    let status_bar_col = if worker.moving {
        pal.accent_glow
    } else if worker.busy {
        WORK_EMERALD
    } else if is_waiting {
        WARN_YELLOW
    } else {
        Color32::from_rgb(132, 148, 166)
    };
    let label = format!("{} {}", worker.id, worker.name);
    let text = painter.layout_no_wrap(label, FontId::proportional(9.5), TEXT_PRIMARY);
    let label_pos = Pos2::new(center.x, center.y + cell * 0.46 + 8.);
    let label_rect = Rect::from_center_size(
        label_pos,
        (text.size() + Vec2::new(8.0, 4.0)).max(Vec2::new(cell, 15.0)),
    );
    painter.rect_filled(label_rect, Rounding::same(2.0), NAMEPLATE_BG);
    draw_nameplate_fatigue_and_gown_badge(painter, label_rect, worker);
    painter.line_segment(
        [
            Pos2::new(label_rect.left() + 2.0_f32, label_rect.bottom() - 1.5_f32),
            Pos2::new(label_rect.right() - 2.0_f32, label_rect.bottom() - 1.5_f32),
        ],
        Stroke::new(1.8_f32, status_bar_col),
    );
    painter.galley(
        label_pos - text.size() * 0.5 - Vec2::new(0.0, 1.0),
        text,
        TEXT_PRIMARY,
    );
}
