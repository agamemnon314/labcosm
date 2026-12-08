use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GizmoIcon {
    ManualCheck,
    AutonomousCheck,
    SampleProcess,
    RestockReagent,
    SaveSnapshot,
    LoadSnapshot,
    CancelTask,
    StepOne,
    StepFive,
    ResetScene,
    DockTasks,
    DockSchedule,
    DockMaterials,
    DockLogs,
    DockDispatch,
}

/// Renders custom procedural vector icons inside RimWorld-style `Command_Action` gizmos.
pub fn draw_gizmo_icon(painter: &egui::Painter, rect: Rect, icon: GizmoIcon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36_f32;
    let stroke = Stroke::new(2.0_f32, color);

    match icon {
        GizmoIcon::ManualCheck => draw_manual_check(painter, c, r, stroke, color),
        GizmoIcon::AutonomousCheck => draw_autonomous_check(painter, c, r, stroke),
        GizmoIcon::SampleProcess => draw_sample_process(painter, c, r, color),
        GizmoIcon::RestockReagent => draw_restock_reagent(painter, c, r),
        GizmoIcon::SaveSnapshot => draw_save_snapshot(painter, c, r, color),
        GizmoIcon::LoadSnapshot => draw_load_snapshot(painter, c, r, color),
        GizmoIcon::CancelTask => draw_cancel_task(painter, c, r),
        GizmoIcon::StepOne => draw_step_one(painter, c, r, color),
        GizmoIcon::StepFive => draw_step_five(painter, c, r, color),
        GizmoIcon::ResetScene => draw_reset_scene(painter, c, r, stroke),
        GizmoIcon::DockTasks => draw_dock_tasks(painter, c, r, color),
        GizmoIcon::DockSchedule => draw_dock_schedule(painter, c, r, color),
        GizmoIcon::DockMaterials => draw_dock_materials(painter, c, r, color),
        GizmoIcon::DockLogs => draw_dock_logs(painter, c, r, color),
        GizmoIcon::DockDispatch => draw_dock_dispatch(painter, c, r, color),
    }
}

fn draw_manual_check(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke, color: Color32) {
    let board = Rect::from_center_size(c, Vec2::new(r * 1.45_f32, r * 1.75_f32));
    painter.rect_stroke(board, Rounding::same(2.5), stroke);
    let clip = Rect::from_center_size(
        Pos2::new(c.x, board.top()),
        Vec2::new(r * 0.72_f32, r * 0.34_f32),
    );
    painter.rect_filled(clip, Rounding::same(1.5), color);
    let p1 = Pos2::new(c.x - r * 0.36_f32, c.y + r * 0.05_f32);
    let p2 = Pos2::new(c.x - r * 0.06_f32, c.y + r * 0.38_f32);
    let p3 = Pos2::new(c.x + r * 0.42_f32, c.y - r * 0.24_f32);
    painter.line_segment([p1, p2], Stroke::new(2.4_f32, WORK_EMERALD));
    painter.line_segment([p2, p3], Stroke::new(2.4_f32, WORK_EMERALD));
}

fn draw_autonomous_check(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke) {
    let chip = Rect::from_center_size(c, Vec2::splat(r * 1.35_f32));
    painter.rect_stroke(chip, Rounding::same(2.5), Stroke::new(2.0_f32, AUTO_CYAN));
    for off in [-0.45_f32, 0.0_f32, 0.45_f32] {
        let d = r * off;
        for (a, b) in [
            (
                Pos2::new(chip.left() - 4.0_f32, c.y + d),
                Pos2::new(chip.left(), c.y + d),
            ),
            (
                Pos2::new(chip.right(), c.y + d),
                Pos2::new(chip.right() + 4.0_f32, c.y + d),
            ),
            (
                Pos2::new(c.x + d, chip.top() - 4.0_f32),
                Pos2::new(c.x + d, chip.top()),
            ),
            (
                Pos2::new(c.x + d, chip.bottom()),
                Pos2::new(c.x + d, chip.bottom() + 4.0_f32),
            ),
        ] {
            painter.line_segment([a, b], stroke);
        }
    }
    let w_stroke = Stroke::new(2.0_f32, AUTO_CYAN);
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.42_f32, c.y),
            Pos2::new(c.x - r * 0.14_f32, c.y - r * 0.32_f32),
        ],
        w_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.14_f32, c.y - r * 0.32_f32),
            Pos2::new(c.x + r * 0.16_f32, c.y + r * 0.32_f32),
        ],
        w_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + r * 0.16_f32, c.y + r * 0.32_f32),
            Pos2::new(c.x + r * 0.42_f32, c.y),
        ],
        w_stroke,
    );
}

fn draw_sample_process(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let tube = Rect::from_center_size(
        Pos2::new(c.x - r * 0.28_f32, c.y),
        Vec2::new(r * 0.56_f32, r * 1.48_f32),
    );
    painter.rect_stroke(tube, Rounding::same(3.0), Stroke::new(1.9_f32, AUTO_CYAN));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(tube.left() + 2.0, c.y),
            Pos2::new(tube.right() - 2.0, tube.bottom() - 2.0),
        ),
        Rounding::same(1.5),
        AMBER_BRIGHT,
    );
    let arr = Stroke::new(2.0_f32, color);
    painter.line_segment(
        [
            Pos2::new(c.x + r * 0.16_f32, c.y),
            Pos2::new(c.x + r * 0.72_f32, c.y),
        ],
        arr,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + r * 0.45_f32, c.y - r * 0.28_f32),
            Pos2::new(c.x + r * 0.72_f32, c.y),
        ],
        arr,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + r * 0.45_f32, c.y + r * 0.28_f32),
            Pos2::new(c.x + r * 0.72_f32, c.y),
        ],
        arr,
    );
}

fn draw_restock_reagent(painter: &egui::Painter, c: Pos2, r: f32) {
    let bottle = Rect::from_center_size(c, Vec2::new(r * 1.15_f32, r * 1.38_f32));
    painter.rect_stroke(
        bottle,
        Rounding::same(3.0),
        Stroke::new(1.9_f32, WORK_EMERALD),
    );
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.34_f32, c.y),
            Pos2::new(c.x + r * 0.34_f32, c.y),
        ],
        Stroke::new(2.2_f32, WORK_EMERALD),
    );
    painter.line_segment(
        [
            Pos2::new(c.x, c.y - r * 0.34_f32),
            Pos2::new(c.x, c.y + r * 0.34_f32),
        ],
        Stroke::new(2.2_f32, WORK_EMERALD),
    );
}

fn draw_save_snapshot(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.48_f32));
    painter.rect_stroke(box_r, Rounding::same(2.5), Stroke::new(1.9_f32, INFO_BLUE));
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(c.x, box_r.top() + r * 0.30_f32),
            Vec2::new(r * 0.85_f32, r * 0.34_f32),
        ),
        1.0,
        AMBER_BRIGHT,
    );
    painter.line_segment(
        [
            Pos2::new(c.x, c.y - r * 0.05_f32),
            Pos2::new(c.x, c.y + r * 0.48_f32),
        ],
        Stroke::new(2.1_f32, color),
    );
}

fn draw_load_snapshot(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.48_f32));
    painter.rect_stroke(
        box_r,
        Rounding::same(2.5),
        Stroke::new(1.9_f32, AMBER_BRIGHT),
    );
    painter.line_segment(
        [
            Pos2::new(c.x, c.y + r * 0.42_f32),
            Pos2::new(c.x, c.y - r * 0.35_f32),
        ],
        Stroke::new(2.1_f32, color),
    );
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.30_f32, c.y - r * 0.08_f32),
            Pos2::new(c.x, c.y - r * 0.38_f32),
        ],
        Stroke::new(2.1_f32, AMBER_BRIGHT),
    );
    painter.line_segment(
        [
            Pos2::new(c.x + r * 0.30_f32, c.y - r * 0.08_f32),
            Pos2::new(c.x, c.y - r * 0.38_f32),
        ],
        Stroke::new(2.1_f32, AMBER_BRIGHT),
    );
}

fn draw_cancel_task(painter: &egui::Painter, c: Pos2, r: f32) {
    painter.circle_stroke(c, r * 0.92_f32, Stroke::new(2.1_f32, DANGER_RED));
    let d = r * 0.46_f32;
    painter.line_segment(
        [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
        Stroke::new(2.4_f32, DANGER_RED),
    );
    painter.line_segment(
        [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
        Stroke::new(2.4_f32, DANGER_RED),
    );
}

fn draw_step_one(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let p1 = Pos2::new(c.x - r * 0.55_f32, c.y - r * 0.62_f32);
    let p2 = Pos2::new(c.x + r * 0.25_f32, c.y);
    let p3 = Pos2::new(c.x - r * 0.55_f32, c.y + r * 0.62_f32);
    painter.add(egui::Shape::convex_polygon(
        vec![p1, p2, p3],
        color,
        Stroke::NONE,
    ));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(c.x + r * 0.36_f32, c.y - r * 0.60_f32),
            Pos2::new(c.x + r * 0.62_f32, c.y + r * 0.60_f32),
        ),
        1.0,
        AMBER_BRIGHT,
    );
}

fn draw_step_five(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    for shift in [-r * 0.38_f32, r * 0.18_f32] {
        let p1 = Pos2::new(c.x + shift - r * 0.30_f32, c.y - r * 0.56_f32);
        let p2 = Pos2::new(c.x + shift + r * 0.32_f32, c.y);
        let p3 = Pos2::new(c.x + shift - r * 0.30_f32, c.y + r * 0.56_f32);
        painter.add(egui::Shape::convex_polygon(
            vec![p1, p2, p3],
            color,
            Stroke::NONE,
        ));
    }
}

fn draw_reset_scene(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke) {
    let segs = 12usize;
    let rad = r * 0.85_f32;
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = -0.3_f32 + (i as f32 / segs as f32) * (std::f32::consts::TAU * 0.78_f32);
        pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad));
    }
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], stroke);
    }
    if let Some(&tip) = pts.first() {
        painter.add(egui::Shape::convex_polygon(
            vec![
                tip + Vec2::new(-1.0_f32, 6.0_f32),
                tip + Vec2::new(-7.0_f32, -2.0_f32),
                tip + Vec2::new(4.0_f32, -3.0_f32),
            ],
            AMBER_BRIGHT,
            Stroke::NONE,
        ));
    }
}

fn draw_dock_tasks(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let card = Rect::from_center_size(c, Vec2::new(r * 1.45_f32, r * 1.55_f32));
    painter.rect_stroke(card, Rounding::same(2.0), Stroke::new(1.7_f32, color));
    for (idx, frac) in [1.0_f32, 0.72_f32, 0.85_f32].iter().enumerate() {
        let y = card.top() + card.height() * (0.28_f32 + idx as f32 * 0.22_f32);
        let x0 = card.left() + r * 0.28_f32;
        let x1 = x0 + r * 0.88_f32 * *frac;
        painter.circle_filled(Pos2::new(x0 - r * 0.08_f32, y), 1.6_f32, WORK_EMERALD);
        painter.line_segment(
            [Pos2::new(x0 + 2.0, y), Pos2::new(x1, y)],
            Stroke::new(1.7_f32, color),
        );
    }
}

fn draw_dock_schedule(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    painter.circle_stroke(c, r * 0.86_f32, Stroke::new(1.7_f32, INFO_BLUE));
    painter.line_segment(
        [c, Pos2::new(c.x, c.y - r * 0.50_f32)],
        Stroke::new(1.8_f32, color),
    );
    painter.line_segment(
        [c, Pos2::new(c.x + r * 0.42_f32, c.y + r * 0.14_f32)],
        Stroke::new(1.8_f32, AMBER_BRIGHT),
    );
}

fn draw_dock_materials(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let tube = Rect::from_center_size(c, Vec2::new(r * 0.90_f32, r * 1.45_f32));
    painter.rect_stroke(tube, Rounding::same(3.0), Stroke::new(1.7_f32, AUTO_CYAN));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(tube.left() + 2.0, c.y + r * 0.05_f32),
            Pos2::new(tube.right() - 2.0, tube.bottom() - 2.0),
        ),
        Rounding::same(1.5),
        WORK_EMERALD,
    );
    painter.line_segment(
        [
            Pos2::new(tube.left() - 2.0, tube.top()),
            Pos2::new(tube.right() + 2.0, tube.top()),
        ],
        Stroke::new(2.0_f32, color),
    );
}

fn draw_dock_logs(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    for idx in 0..3 {
        let y = c.y + (idx as f32 - 1.0_f32) * r * 0.48_f32;
        let x0 = c.x - r * 0.68_f32;
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(x0 + 2.0, y), Vec2::splat(3.2_f32)),
            0.5,
            AMBER_BRIGHT,
        );
        painter.line_segment(
            [Pos2::new(x0 + 7.0, y), Pos2::new(c.x + r * 0.72_f32, y)],
            Stroke::new(1.7_f32, color),
        );
    }
}

fn draw_dock_dispatch(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let frame = Rect::from_center_size(c, Vec2::splat(r * 1.45_f32));
    painter.rect_stroke(
        frame,
        Rounding::same(2.5),
        Stroke::new(1.7_f32, AMBER_BRIGHT),
    );
    painter.line_segment(
        [
            Pos2::new(c.x - r * 0.40_f32, c.y),
            Pos2::new(c.x + r * 0.40_f32, c.y),
        ],
        Stroke::new(2.0_f32, color),
    );
    painter.line_segment(
        [
            Pos2::new(c.x, c.y - r * 0.40_f32),
            Pos2::new(c.x, c.y + r * 0.40_f32),
        ],
        Stroke::new(2.0_f32, color),
    );
}
