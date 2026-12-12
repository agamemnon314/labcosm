use super::containers::draw_carry_tray;
use super::palette::{WARN_YELLOW_BG_SOLID, WorkerPalette, palette_for};
use super::pawn_ergo::{
    draw_gown_head_hood_and_visor, draw_nameplate_fatigue_and_gown_badge,
    draw_pawn_ergo_status_pill, draw_worker_training_badge, effective_gown_palette,
};
use crate::camera::CameraProjection;
use crate::theme::{AMBER_BRIGHT, NAMEPLATE_BG, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD};
use crate::tween::{PawnVisualState, Rot4};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use eframe::egui::{Painter, vec2};
use sim_core::{WorkerView, WorldView};

const INK: Color32 = Color32::from_rgb(25, 30, 34);
const DENIM: Color32 = Color32::from_rgb(52, 65, 74);
const SOLE: Color32 = Color32::from_rgb(50, 44, 40);

/// Coordinates in hundredths of a tile. Only profiles are mirrored, never the vertical axis.
struct Figure<'a> {
    p: &'a Painter,
    origin: Pos2,
    unit: f32,
    facing: Rot4,
    pal: WorkerPalette,
}

impl Figure<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        let mirror = if self.facing == Rot4::West { -1. } else { 1. };
        self.origin + vec2(x * mirror, y) * self.unit
    }

    fn side(&self) -> bool {
        matches!(self.facing, Rot4::East | Rot4::West)
    }

    fn edge(&self) -> f32 {
        (self.unit * 1.65).max(0.8)
    }

    fn shape(&self, points: &[(f32, f32)], color: Color32, outline: bool) {
        let vertices = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        let border = if outline {
            Stroke::new(self.edge(), INK)
        } else {
            Stroke::NONE
        };
        self.p
            .add(egui::Shape::convex_polygon(vertices, color, border));
    }

    fn seam(&self, a: (f32, f32), b: (f32, f32), col: Color32) {
        self.p.line_segment(
            [self.at(a.0, a.1), self.at(b.0, b.1)],
            ((self.unit * 1.25).max(0.6), col),
        );
    }

    fn limb(&self, points: &[(f32, f32); 3], width: f32, color: Color32) {
        let [a, b, c] = points.map(|(x, y)| self.at(x, y));
        for (tone, w) in [
            (INK, width * self.unit + 2. * self.edge()),
            (color, width * self.unit),
        ] {
            self.p.line_segment([a, b], (w, tone));
            self.p.circle_filled(b, w * 0.5, tone);
            self.p.line_segment([b, c], (w, tone));
        }
    }

    fn legs(&self, step: f32) {
        for sign in [-1., 1.] {
            let swing = sign * step;
            let side = self.side();
            let x = if side {
                sign * 6. + swing * 18.
            } else {
                sign * 10.
            };
            let lift = if side {
                (swing * 5.).max(0.)
            } else {
                swing * 6. * self.facing.as_unit_vec().y
            };
            let y = 38. - lift;
            let knee = if side { 5. + swing * 8. } else { sign * 9. };
            let toe = if side { 9. } else { sign * 5. };
            let trouser = if side && sign < 0. {
                DENIM.gamma_multiply(0.82)
            } else {
                DENIM
            };
            self.limb(
                &[(sign * 7., 4.), (knee, 21. - lift), (x, y - 3.)],
                11.,
                trouser,
            );
            self.p.rect(
                Rect::from_center_size(
                    self.at(x + toe * 0.4, y),
                    vec2(9. + toe.abs(), 9.) * self.unit,
                ),
                3. * self.unit,
                SOLE,
                (self.edge(), INK),
            );
        }
    }

    fn coat(&self) {
        let pal = self.pal;
        let w = if self.side() { 14. } else { 19. };
        let shift = if self.side() { 3. } else { 0. };
        self.shape(
            &[
                (-w, -33.),
                (-8., -43.),
                (9. + shift, -43.),
                (w + shift, -34.),
                (w, 12.),
                (w - 4., 16.),
                (-w, 13.),
            ],
            pal.coat,
            true,
        );
        self.shape(
            &[
                (-w, -30.),
                (-w * 0.48, -5.),
                (w - 1., 11.),
                (w - 5., 15.),
                (-w + 1., 12.),
            ],
            Color32::from_black_alpha(24),
            false,
        );
        let seam = Color32::from_black_alpha(85);
        if self.facing == Rot4::North {
            self.seam((-w + 2., -26.), (w - 2., -26.), seam);
            self.seam((-w + 2., -7.), (w - 2., -7.), seam);
            self.seam((0., -7.), (0., 13.), seam);
            self.shape(
                &[(-10., -39.), (10., -39.), (7., -32.), (-7., -32.)],
                pal.trim,
                false,
            );
        } else {
            let mid = if self.side() { 12. } else { 0. };
            self.shape(
                &[(mid - 10., -40.), (mid + 6., -39.), (mid, -18.)],
                pal.trim,
                false,
            );
            self.seam((mid, -18.), (mid, 13.), seam);
            self.seam((mid - 12., -32.), (mid, -18.), seam);
            self.seam((mid + 5., -27.), (mid, -18.), seam);
            if !self.side() {
                self.shape(
                    &[(5., -19.), (14., -19.), (14., -12.), (5., -12.)],
                    pal.trim,
                    false,
                );
                self.seam((7., -16.), (12., -16.), Color32::from_white_alpha(180));
            }
        }
        self.seam((-w + 2., 9.), (w - 2., 11.), seam);
    }

    fn arm(&self, sign: f32, step: f32, case: Option<(f32, f32)>, work: Option<f32>, folded: bool) {
        let side = self.side();
        let shoulder = if side { -sign * 6. } else { sign * 19. };
        let swing = -sign * step;
        let (elbow, hand) = if let Some((x, y)) = case {
            if self.facing == Rot4::North {
                if sign < 0. {
                    ((-24., -13.), (-22., 4.))
                } else {
                    ((29., -12.), (x + 9., y + 7.))
                }
            } else if side {
                ((5., -9.), (x - 12., y + sign * 10.))
            } else {
                ((sign * 24., -10.), (x + sign * 13., y + 3.))
            }
        } else if let Some(motion) = work {
            match self.facing {
                Rot4::North => ((sign * 27., -33.), (sign * 22., -51. + motion * sign)),
                Rot4::South => ((sign * 24., -11.), (sign * 12., -4. + motion * sign)),
                _ => ((9., -14.), (32., -22. + motion * sign)),
            }
        } else if folded && self.facing != Rot4::North {
            if side {
                ((0., -12.), (14., -4.))
            } else {
                ((sign * 23., -11.), (sign * 4., -4. + sign * 3.))
            }
        } else if side {
            (
                (-4. + swing * 10., -13.),
                (6. + swing * 20., 4. - swing.abs() * 5.),
            )
        } else {
            ((sign * 24., -13.), (sign * 22., 4. + swing * 6.))
        };
        self.limb(&[(shoulder, -32.), elbow, hand], 10.5, self.pal.coat);
        let h = self.at(hand.0, hand.1);
        let color = if work.is_some() || case.is_some() {
            Color32::from_rgb(84, 158, 151)
        } else {
            self.pal.skin
        };
        self.p.circle(h, 5.1 * self.unit, color, (self.edge(), INK));
    }

    fn draw_head(&self, worker: &WorkerView) {
        let (skin, hair) = (self.pal.skin, self.pal.hair);
        let style = worker.id.0 % 5;
        let side = self.side();
        let back = self.facing == Rot4::North;
        let hood = !worker.gown.is_default();
        let crown = if hood { self.pal.coat } else { hair };
        let u = self.unit;
        if !hood && style == 1 {
            let x = if side { -16. } else { -11. };
            self.p
                .circle(self.at(x, -69.), 8.2 * u, hair, (self.edge(), INK));
        }
        if !hood && style == 3 {
            self.shape(
                &[(-16., -61.), (12., -59.), (13., -39.), (-15., -36.)],
                hair,
                true,
            );
        }
        let c = self.at(0., -59.);
        self.p.circle(c, u * 16., crown, (self.edge(), INK));
        if !back {
            let x = if side { 6. } else { 0. };
            self.shape(
                &[
                    (x - 13., -61.),
                    (x + 10., -61.),
                    (x + 11., -50.),
                    (x + 6., -42.),
                    (x - 2., -41.),
                    (x - 11., -49.),
                ],
                skin,
                true,
            );
            if side {
                self.shape(&[(15., -56.), (20., -51.), (15., -50.)], skin, false);
                self.shape(
                    &[(-13., -69.), (2., -65.), (-1., -51.), (-10., -48.)],
                    crown,
                    false,
                );
                self.p.circle_filled(self.at(0., -52.), 3.5 * u, skin);
            }
            if !hood {
                let split = if style == 0 { 7. } else { -5. };
                self.shape(
                    &[
                        (-15., -64.),
                        (-3., -72.),
                        (12., -68.),
                        (15., -59.),
                        (split, -56.),
                        (-14., -53.),
                    ],
                    hair,
                    false,
                );
                self.seam((-6., -68.), (split, -60.), Color32::from_white_alpha(35));
            }
            for eye in [-5.5, 5.5] {
                if side && eye < 0. {
                    continue;
                }
                let x = x + eye;
                self.p
                    .circle_filled(self.at(x, -53.), (1.45 * u).max(0.48), INK);
                if u > 0.52 {
                    self.seam((x - 2.6, -55.7), (x + 2.5, -55.3), INK);
                    if style == 2 && !hood {
                        self.p
                            .circle_stroke(self.at(x, -53.), 4.1 * u, (u * 1.2, INK));
                    }
                }
            }
            if u > 0.52 {
                self.seam(
                    (2. * x - 3., -46.),
                    (2. * x + 2., -46.),
                    Color32::from_rgb(117, 70, 53),
                );
            }
        }
        if hood {
            draw_gown_head_hood_and_visor(self.p, c, 16. * u, 1.6 * u, worker, self.facing);
        } else {
            if back && style != 3 {
                self.shape(
                    &[(-14., -55.), (14., -55.), (9., -43.), (-7., -42.)],
                    hair,
                    false,
                );
                self.seam((-10., -50.), (-4., -46.), Color32::from_black_alpha(47));
                self.seam((10., -51.), (6., -46.), Color32::from_black_alpha(50));
            }
            self.seam((-10., -67.), (-3., -71.), Color32::from_white_alpha(54));
            self.seam((-4., -70.), (5., -69.), Color32::from_white_alpha(40));
        }
    }
}

pub(crate) fn portrait(p: &Painter, r: Rect, w: &WorkerView) {
    p.rect_filled(r, 3., Color32::from_rgb(49, 73, 75));
    let clip = p.with_clip_rect(r.intersect(p.clip_rect()));
    let fig = Figure {
        p: &clip,
        unit: r.width() / 53.,
        origin: r.center() + Vec2::Y * r.width() * 1.02,
        facing: Rot4::South,
        pal: effective_gown_palette(w, palette_for(w)),
    };
    fig.coat();
    fig.draw_head(w);
    if w.busy || w.moving {
        p.circle_filled(
            r.lerp_inside(vec2(0.87, 0.87)),
            r.width() * 0.085,
            WORK_EMERALD,
        );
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
    let fig = Figure {
        p: painter,
        origin: pos,
        unit: u,
        facing,
        pal,
    };
    let loaded = !worker.carried_samples.is_empty()
        || worker.carried_reagent > 0
        || worker.carried_reagents.values().any(|&n| n > 0);
    let case = loaded.then_some(match facing {
        Rot4::North => (25., -21.),
        Rot4::South => (0., -6.),
        _ => (29., -13.),
    });
    let working = !waiting
        && !worker.moving
        && worker.busy
        && view.stations.iter().any(|s| {
            s.has_interaction_spot(worker.pos)
                && s.occupied_by.is_some_and(|o| o.worker_id == worker.id)
        });
    let motion = working.then(|| pose.map_or(0., |p| p.work_phase.sin() * 4.));
    painter.rect_filled(
        Rect::from_center_size(center + vec2(2., 40.) * u, vec2(54., 14.) * u),
        7. * u,
        Color32::from_black_alpha(56),
    );
    fig.legs(step);
    let arm = |sign| fig.arm(sign, step, case, motion, waiting && !worker.moving);
    if fig.side() {
        arm(-1.);
        fig.coat();
    } else {
        fig.coat();
        arm(-1.);
    }
    arm(1.);
    let lean = if working { 5. } else { 2. };
    let head = Figure {
        unit: u * 0.9,
        origin: fig.at(
            if fig.side() { lean } else { 0. },
            -4. + if working { 2. } else { 0. },
        ),
        ..fig
    };
    head.draw_head(worker);
    if let Some((x, y)) = case {
        draw_carry_tray(painter, fig.at(x, y), cell, view, worker, proj.diagnostics);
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
