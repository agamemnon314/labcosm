//! Top-down instrument parts. All geometry is local to the actual footprint.
use eframe::egui::{Color32 as C, Painter, Pos2, Rect, Vec2, vec2};
use sim_core::{
    EquipmentArchetype as Kind, SampleLocation, StationView, StorageSlotView, WorldView,
};

const INK: C = C::from_rgb(24, 34, 39);
const RIM: C = C::from_rgb(70, 77, 76);
const BONE: C = C::from_rgb(219, 207, 181);
const LIT: C = C::from_rgb(253, 238, 202);
const TEAL: C = C::from_rgb(52, 82, 85);
const BRASS: C = C::from_rgb(184, 130, 77);
const SIGNAL: C = C::from_rgb(108, 230, 203);
const RED: C = C::from_rgb(221, 69, 43);

fn part(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.lerp_inside(vec2(x, y)), r.size() * vec2(w, h))
}

fn plate(p: &Painter, r: Rect, tint: C) {
    let u = r.height().min(r.width());
    p.rect_filled(r, u * 0.08, tint);
    p.rect_stroke(r, u * 0.08, ((u * 0.039).max(0.7), INK));
    if u > 12. {
        p.line_segment(
            [
                r.lerp_inside(vec2(0.09, 0.07)),
                r.lerp_inside(vec2(0.91, 0.07)),
            ],
            (0.9, C::from_white_alpha(98)),
        );
    }
}

pub(super) fn furniture(p: &Painter, rect: Rect, kind: sim_core::FurnitureKind) -> bool {
    use sim_core::FurnitureKind::*;
    if !p.clip_rect().intersects(rect) {
        return true;
    }
    let u = rect.width().min(rect.height());
    let r = rect.shrink(0.055 * u);
    match kind {
        Cabinet | Cart => {
            plate(p, r, RIM);
            let cols = (r.width() / u).round().max(1.) as i32;
            let rows = (r.height() / u).round().max(1.) as i32;
            for j in 0..rows {
                for i in 0..cols {
                    let w = 1. / cols as f32;
                    let h = 1. / rows as f32;
                    let door = part(r, i as f32 * w, j as f32 * h, w, h).shrink(u * 0.046);
                    plate(p, door, C::from_rgb(103, 125, 133));
                    p.rect_filled(part(door, 0.25, 0.72, 0.5, 0.12), 0., INK);
                    p.rect_filled(part(door, 0.14, 0.19, 0.26, 0.11), 0., BONE);
                }
            }
        }
        Worktable | Counter => {
            plate(
                p,
                r,
                if kind == Worktable {
                    C::from_rgb(166, 122, 82)
                } else {
                    C::from_rgb(141, 151, 140)
                },
            );
            if r.width() > u * 1.4 {
                for i in 0..3 {
                    let sheet = part(
                        r,
                        0.13 + 0.048 * i as f32,
                        0.12 + 0.09 * i as f32,
                        0.16,
                        0.52,
                    );
                    plate(p, sheet, BONE);
                    for y in [0.3, 0.52] {
                        p.rect_filled(part(sheet, 0.16, y, 0.65, 0.05), 0., RIM);
                    }
                }
                plate(p, part(r, 0.65, 0.13, 0.22, 0.48), TEAL);
                for i in 0..4 {
                    p.circle_filled(
                        r.lerp_inside(vec2(0.686 + i as f32 * 0.049, 0.33)),
                        u * 0.062,
                        LIT,
                    );
                }
                let cup = r.lerp_inside(vec2(0.51, 0.63));
                p.circle_filled(cup, 0.119 * u, BONE);
                p.circle_filled(cup, 0.084 * u, INK);
            }
        }
        _ => return false,
    }
    true
}

fn rotor(p: &Painter, c: Pos2, u: f32, covered: bool) {
    for (r, col) in [(1., INK), (0.94, BONE), (0.82, RIM), (0.78, INK)] {
        p.circle_filled(c, u * r, col);
    }
    for i in 0..10 {
        let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 10.);
        if !covered {
            p.line_segment([c + d * u * 0.25, c + d * u * 0.64], (u * 0.20, RIM));
        }
        if u > 12. {
            p.circle_filled(c + d * u * 0.88, u * 0.042, INK);
        }
    }
    if covered {
        p.circle_filled(c, u * 0.71, C::from_rgb(157, 157, 143));
        p.circle_stroke(c, u * 0.55, (u * 0.05, BONE));
    }
    p.circle_filled(c, u * 0.22, BRASS);
    p.circle_filled(c, u * 0.14, INK);
}

fn controls(p: &Painter, r: Rect, active: bool) {
    plate(p, r, INK);
    for (i, h) in [0.25, 0.5, 0.7, 0.3, 0.65, 0.5, 0.25, 0.2]
        .into_iter()
        .enumerate()
    {
        let col = if active { SIGNAL } else { TEAL };
        p.rect_filled(
            part(r, 0.09 + i as f32 * 0.107, 0.88 - h, 0.057, h),
            0.,
            col,
        );
    }
}

fn tray(p: &Painter, r: Rect) {
    plate(p, r, RED);
    p.rect_filled(part(r, 0.22, 0.35, 0.56, 0.23), 0., LIT);
}

pub(super) fn rack(p: &Painter, r: Rect, s: &StorageSlotView) {
    let body = r.shrink(r.width() * 0.052);
    plate(p, body, TEAL);
    plate(p, body.shrink(r.width() * 0.125), INK);
    if s.occupant.is_some() {
        tray(
            p,
            Rect::from_center_size(r.center(), vec2(0.44, 0.4) * r.width()),
        );
    }
}

fn worktop(p: &Painter, r: Rect, model: Kind, on: bool, inside: bool) {
    let u = r.height();
    plate(p, r, TEAL);
    let top = part(r, 0., 0., 1., 0.88);
    plate(p, top, BONE);
    let c = r.lerp_inside(vec2(0.245, 0.45));
    match model {
        Kind::Bioreactor => {
            for x in [0.26, 0.74] {
                rotor(p, r.lerp_inside(vec2(x, 0.43)), u * 0.40, true);
            }
            plate(p, part(r, 0.42, 0.29, 0.16, 0.24), BRASS);
        }
        Kind::ReportDesk => {
            plate(p, top, C::from_rgb(166, 118, 79));
            plate(p, part(r, 0.08, 0.15, 0.27, 0.54), LIT);
            for y in [0.24, 0.34, 0.44] {
                p.rect_filled(part(r, 0.13, y, 0.17, 0.029), 0., RIM);
            }
            plate(p, part(r, 0.43, 0.11, 0.47, 0.32), TEAL);
            plate(p, part(r, 0.49, 0.52, 0.35, 0.17), INK);
        }
        Kind::ChromatographySkid => {
            for i in 0..3 {
                let x = 0.046 + i as f32 * 0.125;
                plate(p, part(r, x, 0.12, 0.105, 0.67), TEAL);
                for j in 0..3 {
                    p.rect_filled(
                        part(r, x + 0.022, 0.24 + 0.17 * j as f32, 0.062, 0.093),
                        1.,
                        BONE,
                    );
                }
            }
            controls(p, part(r, 0.46, 0.14, 0.25, 0.27), on);
            rotor(p, r.lerp_inside(vec2(0.84, 0.47)), u * 0.23, inside);
        }
        Kind::Centrifuge | Kind::MixerBench => {
            rotor(p, c, u * 0.395, inside);
            controls(p, part(r, 0.55, 0.16, 0.36, 0.25), on);
            for i in 0..3 {
                p.circle_filled(
                    r.lerp_inside(vec2(0.6 + i as f32 * 0.12, 0.57)),
                    u * 0.055,
                    RIM,
                );
            }
        }
        _ => {
            plate(p, part(r, 0.06, 0.13, 0.33, 0.60), TEAL);
            for x in 0..4 {
                for y in 0..3 {
                    let pt = r.lerp_inside(vec2(0.119 + x as f32 * 0.07, 0.27 + y as f32 * 0.158));
                    p.circle_filled(pt, u * 0.048, if y == 0 { BRASS } else { BONE });
                }
            }
            controls(p, part(r, 0.45, 0.17, 0.45, 0.26), on);
            plate(p, part(r, 0.57, 0.55, 0.28, 0.17), RIM);
        }
    }
    if u > 30. {
        for x in [0.035, 0.965] {
            for y in [0.08, 0.78] {
                p.circle_filled(r.lerp_inside(vec2(x, y)), u * 0.017, RIM);
            }
        }
    }
}

pub(super) fn draw(p: &Painter, r: Rect, s: &StationView, v: &WorldView, highlight: bool) -> bool {
    if r.width() < r.height() * 1.5
        || !matches!(
            s.archetype,
            Kind::Bioreactor
                | Kind::Centrifuge
                | Kind::QcAnalyzer
                | Kind::ChromatographySkid
                | Kind::MixerBench
                | Kind::ReportDesk
                | Kind::DiagnosticBench
        )
        || s.service.fault
        || s.service.job.is_some()
        || s.supply_interrupted
        || matches!(
            s.machine_state,
            sim_core::MachineState::DirtyNeedsCip { .. }
        )
    {
        return false;
    }
    let u = r.height();
    let r = r.shrink(u * 0.055);
    let on = s.autonomous.is_some()
        || s.process
            .as_ref()
            .is_some_and(|pr| pr.stage == sim_core::ProcessStage::Running);
    let inside = v
        .samples
        .iter()
        .any(|item| item.location == SampleLocation::InsideStation { station_id: s.id });
    p.rect_filled(
        r.translate(vec2(0.06, 0.095) * u).expand(u * 0.04),
        u * 0.09,
        C::from_black_alpha(91),
    );
    worktop(p, r, s.archetype, on, inside);
    let lamp = r.lerp_inside(vec2(0.92, 0.93));
    p.circle_filled(
        lamp,
        u * 0.04,
        if on {
            SIGNAL
        } else if s.is_busy {
            BRASS
        } else {
            INK
        },
    );
    if inside {
        tray(p, part(r, 0.41, 0.67, 0.18, 0.24));
    }
    if s.output_sample.is_some() {
        tray(p, part(r, 0.75, 0.66, 0.21, 0.29));
    }
    if highlight {
        p.rect_stroke(r, 3., (2., SIGNAL));
    }
    true
}
