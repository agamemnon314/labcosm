use super::containers::draw_carry_tray;
use super::palette::{WARN_YELLOW_BG_SOLID, WorkerPalette, palette_for};
use super::pawn_ergo::{
    draw_gown_head_hood_and_visor, draw_nameplate_fatigue_and_gown_badge,
    draw_pawn_ergo_status_pill, draw_worker_training_badge, effective_gown_palette,
};
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, NAMEPLATE_BG, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::Rot4;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{WorkerRole, WorkerView, WorldView};

const PAWN_OUTLINE: Color32 = Color32::from_rgb(24, 31, 40);

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_researcher_pawn(
    painter: &egui::Painter,
    center: Pos2,
    cell: f32,
    view: &WorldView,
    worker: &WorkerView,
    facing: Rot4,
    walk_phase: f32,
    work_phase: f32,
    is_waiting: bool,
    now_secs: f64,
) {
    let pal = effective_gown_palette(worker, palette_for(worker.id));
    let bob = if worker.moving {
        walk_phase.sin().abs() * (cell * 0.035_f32)
    } else if worker.busy {
        (work_phase.sin() * 0.5_f32 + 0.5_f32) * (cell * 0.015_f32)
    } else {
        ((now_secs * 2.0 + worker.id.0 as f64).sin() as f32 * 0.5_f32 + 0.5_f32) * (cell * 0.01_f32)
    };
    let pos = Pos2::new(center.x, center.y - bob);
    let scale = (cell / 72.0_f32).clamp(0.55_f32, 2.0_f32);

    draw_pawn_shadow_and_boots(painter, center, pos, cell, bob, scale, worker, walk_phase);
    draw_pawn_torso(painter, pos, scale, worker, pal, facing, walk_phase);
    if facing == Rot4::North {
        draw_carry_tray(painter, pos, scale, view, worker, facing);
    }
    draw_pawn_head(painter, pos, scale, worker, pal, facing);
    draw_pawn_hands_and_cargo(painter, pos, scale, view, worker, pal, facing, work_phase);
    draw_pawn_wait_badge(painter, pos, scale, is_waiting, now_secs);
    draw_pawn_ergo_status_pill(painter, pos, scale, worker, now_secs);
    draw_worker_training_badge(painter, pos, scale, view, worker);
    draw_pawn_nameplate(painter, center, cell, worker, pal, is_waiting);
}

#[allow(clippy::too_many_arguments)]
fn draw_pawn_shadow_and_boots(
    painter: &egui::Painter,
    center: Pos2,
    pos: Pos2,
    cell: f32,
    bob: f32,
    scale: f32,
    worker: &WorkerView,
    walk_phase: f32,
) {
    let shadow_w = cell * (0.28_f32 - (bob / cell) * 0.3_f32);
    let shadow_h = cell * 0.13_f32;
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(center.x, center.y + cell * 0.25_f32),
            Vec2::new(shadow_w * 2.0_f32, shadow_h * 2.0_f32),
        ),
        Rounding::same(shadow_h),
        Color32::from_rgba_unmultiplied(10, 14, 22, 92),
    );
    let stride = if worker.moving {
        walk_phase.sin() * 4.5_f32 * scale
    } else {
        0.0_f32
    };
    let boot_col = Color32::from_rgb(36, 44, 54);
    painter.circle_filled(
        Pos2::new(pos.x - 5.5_f32 * scale, pos.y + 15.0_f32 * scale + stride),
        3.8_f32 * scale,
        boot_col,
    );
    painter.circle_filled(
        Pos2::new(pos.x + 5.5_f32 * scale, pos.y + 15.0_f32 * scale - stride),
        3.8_f32 * scale,
        boot_col,
    );
}

fn draw_pawn_torso(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    worker: &WorkerView,
    pal: WorkerPalette,
    facing: Rot4,
    walk_phase: f32,
) {
    let side_view = matches!(facing, Rot4::East | Rot4::West);
    if !worker.busy || worker.moving {
        let arm_swing = if worker.moving {
            walk_phase.sin() * 3.0_f32 * scale
        } else {
            0.0_f32
        };
        let arm_x = if side_view { 9.5_f32 } else { 14.5_f32 };
        for (sign, dy) in [(-1.0_f32, -arm_swing), (1.0_f32, arm_swing)] {
            let p = Pos2::new(pos.x + sign * arm_x * scale, pos.y + 6.5_f32 * scale + dy);
            painter.circle_filled(p, 3.6_f32 * scale, pal.coat);
            painter.circle_stroke(p, 3.6_f32 * scale, Stroke::new(1.2_f32, PAWN_OUTLINE));
        }
    }

    let body_w = if side_view { 21.0_f32 } else { 27.0_f32 } * scale;
    let body_rect = Rect::from_center_size(
        Pos2::new(pos.x, pos.y + 5.5_f32 * scale),
        Vec2::new(body_w, 22.0_f32 * scale),
    );
    let rounding = Rounding::same(9.0_f32 * scale);
    painter.rect_filled(body_rect, rounding, pal.coat);
    painter.rect_stroke(body_rect, rounding, Stroke::new(1.6_f32, PAWN_OUTLINE));

    let collar_rect = Rect::from_min_max(
        Pos2::new(
            body_rect.left() + 2.0_f32 * scale,
            body_rect.top() + 1.0_f32 * scale,
        ),
        Pos2::new(
            body_rect.right() - 2.0_f32 * scale,
            body_rect.top() + 7.5_f32 * scale,
        ),
    );
    painter.rect_filled(collar_rect, Rounding::same(4.0_f32 * scale), pal.trim);

    match facing {
        Rot4::South => {
            painter.line_segment(
                [
                    Pos2::new(body_rect.center().x, collar_rect.bottom()),
                    Pos2::new(body_rect.center().x, body_rect.bottom() - 2.0_f32 * scale),
                ],
                Stroke::new(1.1_f32, Color32::from_rgb(160, 174, 188)),
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(
                        body_rect.left() + 5.0_f32 * scale,
                        body_rect.top() + 9.5_f32 * scale,
                    ),
                    Vec2::new(5.5_f32 * scale, 3.5_f32 * scale),
                ),
                1.0,
                pal.trim,
            );
        }
        Rot4::North => {
            painter.line_segment(
                [
                    Pos2::new(body_rect.center().x, collar_rect.bottom()),
                    Pos2::new(body_rect.center().x, body_rect.bottom() - 3.0_f32 * scale),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(186, 198, 210)),
            );
        }
        Rot4::East | Rot4::West => {
            let edge_x = if facing == Rot4::East {
                body_rect.right() - 4.0_f32 * scale
            } else {
                body_rect.left() + 4.0_f32 * scale
            };
            painter.line_segment(
                [
                    Pos2::new(edge_x, collar_rect.bottom()),
                    Pos2::new(edge_x, body_rect.bottom() - 3.0_f32 * scale),
                ],
                Stroke::new(1.2_f32, pal.trim),
            );
        }
    }
    if facing != Rot4::North {
        draw_role_torso_accents(
            painter,
            body_rect,
            collar_rect,
            scale,
            worker.role,
            pal,
            facing,
        );
    }
}

fn draw_role_torso_accents(
    painter: &egui::Painter,
    body_rect: Rect,
    collar_rect: Rect,
    scale: f32,
    role: WorkerRole,
    pal: WorkerPalette,
    facing: Rot4,
) {
    let _ = collar_rect;
    match role {
        WorkerRole::ProcessEngineer => {
            let badge = Rect::from_min_size(
                Pos2::new(
                    body_rect.left() + 4.5_f32 * scale,
                    body_rect.top() + 9.0_f32 * scale,
                ),
                Vec2::new(7.0_f32 * scale, 4.5_f32 * scale),
            );
            painter.rect_filled(badge, 1.5, AUTO_CYAN);
            painter.rect_stroke(badge, 1.5, Stroke::new(0.8_f32, PAWN_OUTLINE));
        }
        WorkerRole::PurificationSpecialist => {
            let strap_x0 = if facing == Rot4::West {
                body_rect.right() - 4.0_f32 * scale
            } else {
                body_rect.left() + 4.0_f32 * scale
            };
            let strap_x1 = if facing == Rot4::West {
                body_rect.left() + 4.0_f32 * scale
            } else {
                body_rect.right() - 4.0_f32 * scale
            };
            painter.line_segment(
                [
                    Pos2::new(strap_x0, body_rect.top() + 6.5_f32 * scale),
                    Pos2::new(strap_x1, body_rect.bottom() - 3.5_f32 * scale),
                ],
                Stroke::new(2.2_f32 * scale, AUTO_CYAN.gamma_multiply(0.85_f32)),
            );
        }
        WorkerRole::QcAnalyst => {
            for idx in 0..2 {
                let px = body_rect.left() + (5.5_f32 + idx as f32 * 3.0_f32) * scale;
                painter.line_segment(
                    [
                        Pos2::new(px, body_rect.top() + 8.5_f32 * scale),
                        Pos2::new(px, body_rect.top() + 13.0_f32 * scale),
                    ],
                    Stroke::new(
                        1.5_f32 * scale,
                        if idx == 0 { AUTO_CYAN } else { AMBER_BRIGHT },
                    ),
                );
            }
        }
        WorkerRole::LabTechnician => {
            let belt = Rect::from_min_max(
                Pos2::new(
                    body_rect.left() + 1.5_f32 * scale,
                    body_rect.bottom() - 6.5_f32 * scale,
                ),
                Pos2::new(
                    body_rect.right() - 1.5_f32 * scale,
                    body_rect.bottom() - 3.5_f32 * scale,
                ),
            );
            painter.rect_filled(belt, 1.0, Color32::from_rgb(56, 72, 90));
        }
        WorkerRole::Generalist => {
            let _ = pal;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pawn_hands_and_cargo(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    view: &WorldView,
    worker: &WorkerView,
    pal: WorkerPalette,
    facing: Rot4,
    work_phase: f32,
) {
    if worker.busy && !worker.moving {
        let reach = facing.as_unit_vec() * (13.0_f32 * scale);
        let sway = Vec2::new(-facing.as_unit_vec().y, facing.as_unit_vec().x)
            * (work_phase.sin() * 2.8_f32 * scale);
        let hand_pos = Pos2::new(pos.x, pos.y + 3.0_f32 * scale) + reach + sway;
        painter.circle_filled(hand_pos, 3.2_f32 * scale, pal.skin);
        painter.circle_stroke(
            hand_pos,
            3.2_f32 * scale,
            Stroke::new(1.0_f32, PAWN_OUTLINE),
        );
        let probe = hand_pos + facing.as_unit_vec() * (3.5_f32 * scale);
        painter.circle_filled(probe, 2.2_f32 * scale, WORK_EMERALD);
    }
    if facing != Rot4::North {
        draw_carry_tray(painter, pos, scale, view, worker, facing);
    }
}

fn draw_pawn_head(
    painter: &egui::Painter,
    pos: Pos2,
    scale: f32,
    worker: &WorkerView,
    pal: WorkerPalette,
    facing: Rot4,
) {
    let head_center = Pos2::new(pos.x, pos.y - 9.0_f32 * scale);
    let head_r = 10.2_f32 * scale;
    painter.circle_filled(head_center, head_r, pal.skin);
    painter.circle_stroke(head_center, head_r, Stroke::new(1.6_f32, PAWN_OUTLINE));

    match facing {
        Rot4::South => {
            let hair_cap = Rect::from_min_max(
                Pos2::new(
                    head_center.x - head_r * 0.96_f32,
                    head_center.y - head_r * 1.06_f32,
                ),
                Pos2::new(
                    head_center.x + head_r * 0.96_f32,
                    head_center.y - head_r * 0.10_f32,
                ),
            );
            painter.rect_filled(hair_cap, Rounding::same(6.0_f32 * scale), pal.hair);
            let eye_col = Color32::from_rgb(24, 30, 38);
            for sx in [-3.3_f32, 3.3_f32] {
                painter.circle_filled(
                    Pos2::new(head_center.x + sx * scale, head_center.y + 1.8_f32 * scale),
                    1.4_f32 * scale,
                    eye_col,
                );
            }
            draw_role_headgear_front(painter, head_center, head_r, scale, worker, pal);
        }
        Rot4::North => {
            let cap_col = if worker.role == WorkerRole::ProcessEngineer {
                pal.trim
            } else {
                pal.hair
            };
            painter.circle_filled(head_center, head_r * 0.96_f32, cap_col);
            painter.circle_stroke(head_center, head_r, Stroke::new(1.6_f32, PAWN_OUTLINE));
        }
        Rot4::East | Rot4::West => {
            let dir_sign = if facing == Rot4::East {
                1.0_f32
            } else {
                -1.0_f32
            };
            painter.circle_filled(
                Pos2::new(
                    head_center.x - dir_sign * 2.2_f32 * scale,
                    head_center.y - 1.5_f32 * scale,
                ),
                head_r * 0.84_f32,
                pal.hair,
            );
            painter.circle_filled(
                Pos2::new(
                    head_center.x + dir_sign * 3.0_f32 * scale,
                    head_center.y + 1.8_f32 * scale,
                ),
                head_r * 0.56_f32,
                pal.skin,
            );
            let eye_pos = Pos2::new(
                head_center.x + dir_sign * 4.4_f32 * scale,
                head_center.y + 1.4_f32 * scale,
            );
            painter.circle_filled(eye_pos, 1.4_f32 * scale, Color32::from_rgb(24, 30, 38));
            if matches!(
                worker.role,
                WorkerRole::QcAnalyst | WorkerRole::ProcessEngineer
            ) || (worker.role == WorkerRole::Generalist && worker.id.0 == 1)
            {
                let visor_col = if worker.role == WorkerRole::ProcessEngineer {
                    AUTO_CYAN
                } else {
                    Color32::from_rgb(64, 82, 102)
                };
                painter.rect_stroke(
                    Rect::from_center_size(eye_pos, Vec2::new(4.6_f32 * scale, 3.4_f32 * scale)),
                    1.0,
                    Stroke::new(1.1_f32, visor_col),
                );
            }
            painter.circle_stroke(head_center, head_r, Stroke::new(1.5_f32, PAWN_OUTLINE));
        }
    }
    draw_gown_head_hood_and_visor(painter, head_center, head_r, scale, worker, facing);
}

fn draw_role_headgear_front(
    painter: &egui::Painter,
    head_center: Pos2,
    head_r: f32,
    scale: f32,
    worker: &WorkerView,
    pal: WorkerPalette,
) {
    match worker.role {
        WorkerRole::ProcessEngineer => {
            let band = Rect::from_min_max(
                Pos2::new(
                    head_center.x - head_r * 0.92_f32,
                    head_center.y - head_r * 0.58_f32,
                ),
                Pos2::new(
                    head_center.x + head_r * 0.92_f32,
                    head_center.y - head_r * 0.22_f32,
                ),
            );
            painter.rect_filled(band, 2.0, pal.trim);
            painter.rect_stroke(
                Rect::from_center_size(
                    Pos2::new(head_center.x, head_center.y + 1.8_f32 * scale),
                    Vec2::new(11.5_f32 * scale, 4.0_f32 * scale),
                ),
                1.5,
                Stroke::new(1.1_f32, AUTO_CYAN),
            );
        }
        WorkerRole::PurificationSpecialist => {
            painter.rect_stroke(
                Rect::from_center_size(
                    Pos2::new(head_center.x, head_center.y + 1.2_f32 * scale),
                    Vec2::new(12.0_f32 * scale, 5.0_f32 * scale),
                ),
                2.0,
                Stroke::new(1.0_f32, Color32::from_rgb(125, 211, 252)),
            );
        }
        WorkerRole::QcAnalyst => {
            let gl_stroke = Stroke::new(1.0_f32, Color32::from_rgb(64, 82, 102));
            for sx in [-3.4_f32, 3.4_f32] {
                painter.rect_stroke(
                    Rect::from_center_size(
                        Pos2::new(head_center.x + sx * scale, head_center.y + 1.8_f32 * scale),
                        Vec2::new(4.6_f32 * scale, 3.4_f32 * scale),
                    ),
                    1.0,
                    gl_stroke,
                );
            }
        }
        WorkerRole::LabTechnician => {
            painter.line_segment(
                [
                    Pos2::new(
                        head_center.x - head_r * 0.9_f32,
                        head_center.y - head_r * 0.25_f32,
                    ),
                    Pos2::new(
                        head_center.x + head_r * 0.9_f32,
                        head_center.y - head_r * 0.25_f32,
                    ),
                ],
                Stroke::new(1.8_f32 * scale, AMBER_BRIGHT),
            );
        }
        WorkerRole::Generalist if worker.id.0 == 1 => {
            let gl_stroke = Stroke::new(1.0_f32, Color32::from_rgb(64, 82, 102));
            for sx in [-3.4_f32, 3.4_f32] {
                painter.rect_stroke(
                    Rect::from_center_size(
                        Pos2::new(head_center.x + sx * scale, head_center.y + 1.8_f32 * scale),
                        Vec2::new(4.6_f32 * scale, 3.4_f32 * scale),
                    ),
                    1.0,
                    gl_stroke,
                );
            }
        }
        WorkerRole::Generalist => {}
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
    let label_pos = Pos2::new(center.x, center.y + cell * 0.38_f32);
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
