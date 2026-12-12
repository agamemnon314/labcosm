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

    fn uniform(&mut self, side: bool) {
        let w = if side { 26. } else { 32. };
        let pal = self.pal;
        self.patch(
            &[
                (-w, -3.),
                (-w + 6., -16.),
                (-13., -22.),
                (13., -22.),
                (w - 6., -16.),
                (w, -3.),
                (w - 3., 24.),
                (w - 10., 36.),
                (10., 40.),
                (-10., 40.),
                (-w + 10., 36.),
                (-w + 3., 24.),
            ],
            pal.coat,
            4.,
        );
        self.patch(
            &[
                (-w + 2., -2.),
                (-w + 12., 21.),
                (0., 31.),
                (w - 6., 24.),
                (w - 11., 34.),
                (9., 38.),
                (-10., 38.),
                (-w + 11., 34.),
                (-w + 5., 22.),
            ],
            Color32::from_black_alpha(43),
            0.,
        );
        let seam = Color32::from_black_alpha(100);
        if self.facing == Rot4::North {
            self.line((-w + 5., 6.), (w - 5., 6.), 2., seam);
            self.patch(
                &[(-15., -15.), (15., -15.), (9., -2.), (-9., -2.)],
                pal.trim,
                1.6,
            );
        } else {
            let m = if side { 16. } else { 0. };
            self.patch(&[(m - 14., -16.), (m + 8., -16.), (m, 8.)], pal.trim, 1.4);
            self.line((m, 8.), (m, 33.), 1.8, seam);
            self.line((m - 15., -5.), (m, 8.), 1.7, seam);
            let x = if side { -9. } else { 9. };
            self.patch(
                &[(x, 3.), (x + 12., 3.), (x + 12., 14.), (x, 14.)],
                pal.trim,
                1.,
            );
            self.line((x + 2., 9.), (x + 10., 9.), 2.8, Color32::from_gray(245));
        }
    }

    fn head(&mut self, w: &WorkerView, side: bool) {
        let back = self.facing == Rot4::North;
        let pal = self.pal;
        let hair = pal.hair;
        let style = w.id.0 % 6;
        let hood = !w.gown.is_default();
        let long = style == 2 || style == 5;
        if !hood && style == 1 {
            self.disk(-22., -63., 14., INK);
            self.disk(-22., -63., 11., hair);
        }
        if !hood && long {
            self.patch(
                &[
                    (-26., -52.),
                    (22., -55.),
                    (26., -13.),
                    (-22., -8.),
                    (-30., -21.),
                ],
                hair,
                3.,
            );
        }
        let crown = if hood { pal.coat } else { hair };
        self.disk(0., -45., 30., INK);
        self.disk(0., -45., 26.8, crown);
        if !back {
            let x = if side { 9. } else { 0. };
            self.patch(
                &[
                    (x - 22., -48.),
                    (x - 15., -58.),
                    (x + 13., -58.),
                    (x + 21., -47.),
                    (x + 20., -30.),
                    (x + 13., -19.),
                    (x + 4., -16.),
                    (x - 9., -17.),
                    (x - 18., -24.),
                ],
                pal.skin,
                3.,
            );
            if side {
                self.patch(
                    &[
                        (-22., -55.),
                        (4., -57.),
                        (0., -36.),
                        (-7., -23.),
                        (-22., -28.),
                    ],
                    crown,
                    0.,
                );
                self.disk(0., -34., 5., pal.skin);
            }
            if hood {
                self.patch(
                    &[
                        (x - 18., -44.),
                        (x + 18., -44.),
                        (x + 16., -32.),
                        (x - 15., -32.),
                    ],
                    Color32::from_rgb(118, 179, 191),
                    2.,
                );
                if w.gown == CleanroomGown::SterileSuitB {
                    self.patch(
                        &[
                            (x - 17., -32.),
                            (x + 19., -32.),
                            (x + 12., -19.),
                            (x - 9., -18.),
                        ],
                        pal.coat,
                        1.8,
                    );
                }
            } else {
                self.fringe(style, side);
            }
            self.features(x, style, hood, side, hair);
        } else if hood {
            self.line((-19., -32.), (19., -32.), 4., pal.trim);
        }
        self.line((-17., -61.), (-6., -67.), 3., Color32::from_white_alpha(42));
    }

    fn features(&mut self, x: f32, style: u32, hood: bool, side: bool, hair: Color32) {
        for dx in [-10., 10.] {
            if side && dx < 0. {
                continue;
            }
            self.disk(x + dx, -38., 2.65, INK);
            if !hood && style == 3 {
                self.layers
                    .push(Shape::circle_stroke(self.at(x + dx, -38.), 7., (1.9, INK)));
            }
        }
        if !hood && style == 3 && !side {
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
        fig.uniform(side);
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
        shape.scale(r.width() / 90.);
        shape.translate((r.center() + Vec2::Y * r.height() * 0.36).to_vec2());
        p.rect_filled(r, 0., Color32::from_rgb(53, 61, 65));
        p.with_clip_rect(r.intersect(p.clip_rect())).add(shape);
        p.rect_stroke(r, 0., (1., Color32::from_gray(139)));
    }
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
    painter.rect_filled(
        Rect::from_center_size(center + vec2(0., 36.) * u, vec2(64., 17.) * u),
        9. * u,
        Color32::from_black_alpha(83),
    );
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
