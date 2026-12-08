use super::MainDrawer;
use super::widgets::track_rect;
use crate::art::{GizmoIcon, draw_gizmo_icon};
use crate::theme::{
    self, AMBER_BRIGHT, AMBER_DARK_BG, AUTO_CYAN, GIZMO_BG, GIZMO_HOVER, SLATE_BORDER, TEXT_MUTED,
    TEXT_PRIMARY, WARN_YELLOW,
};
use eframe::egui::{self, Color32, FontId, Key, Margin, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{TaskStatus, WorldView};

pub(super) fn render_dock_bar(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    view: &WorldView,
    pane_w: f32,
    open_drawer: &mut Option<MainDrawer>,
    pointer_over_hud: &mut bool,
) {
    let kb_free = !ctx.wants_keyboard_input();
    for (key, drawer) in [
        (Key::F1, MainDrawer::Tasks),
        (Key::F2, MainDrawer::Schedule),
        (Key::F3, MainDrawer::Materials),
        (Key::F4, MainDrawer::Logs),
        (Key::F6, MainDrawer::Dispatch),
    ] {
        if kb_free && ctx.input(|i| i.key_pressed(key)) {
            *open_drawer = if *open_drawer == Some(drawer) {
                None
            } else {
                Some(drawer)
            };
        }
    }

    let left_edge = 12.0_f32 + pane_w + 14.0_f32;
    let right_edge = (screen.width() - 294.0_f32).max(left_edge + 320.0_f32);
    let mid_x = (left_edge + right_edge) * 0.5_f32;
    let offset_x = mid_x - screen.center().x;

    let btn_w = ((right_edge - left_edge - 46.0_f32) / 5.0_f32).clamp(74.0_f32, 98.0_f32);
    let dock_area = egui::Area::new(egui::Id::new("hud_main_dock"))
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(offset_x, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            theme::rw_window_frame()
                .inner_margin(Margin::symmetric(6.0_f32, 5.0_f32))
                .show(ui, |ui| {
                    render_dock_buttons(ui, view, btn_w, open_drawer);
                });
        });
    track_rect(screen, pointer, dock_area.response.rect, pointer_over_hud);
}

fn render_dock_buttons(
    ui: &mut egui::Ui,
    view: &WorldView,
    btn_w: f32,
    open_drawer: &mut Option<MainDrawer>,
) {
    let active_tasks = view
        .tasks
        .iter()
        .filter(|t| {
            !matches!(
                t.status,
                TaskStatus::Completed { .. }
                    | TaskStatus::Cancelled { .. }
                    | TaskStatus::Expired { .. }
                    | TaskStatus::Skipped
            )
        })
        .count();
    let off_duty_cnt = view.workers.iter().filter(|w| !w.on_duty).count();
    let mat_cnt = view
        .reagent_catalog
        .len()
        .max(usize::from(view.reagent.is_some()))
        + view.samples.len();
    let log_cnt = view.logs.len();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0_f32;
        let specs = [
            (
                MainDrawer::Tasks,
                GizmoIcon::DockTasks,
                "任务流程",
                "F1",
                (active_tasks > 0).then(|| active_tasks.to_string()),
                if view.task_blocks.is_empty() {
                    AUTO_CYAN
                } else {
                    WARN_YELLOW
                },
                "查看复合工序、原子任务、阻塞诊断与排队队列 [F1]",
            ),
            (
                MainDrawer::Schedule,
                GizmoIcon::DockSchedule,
                "排班策略",
                "F2",
                (off_duty_cnt > 0).then(|| format!("休{off_duty_cnt}")),
                WARN_YELLOW,
                "切换中央调度策略（效用 / FIFO）与班次时间表 [F2]",
            ),
            (
                MainDrawer::Materials,
                GizmoIcon::DockMaterials,
                "物料样本",
                "F3",
                (mat_cnt > 0).then(|| mat_cnt.to_string()),
                AUTO_CYAN,
                "管理试剂库存、快速补料与物理样本位置追踪 [F3]",
            ),
            (
                MainDrawer::Logs,
                GizmoIcon::DockLogs,
                "运行日志",
                "F4",
                Some(log_cnt.to_string()),
                TEXT_MUTED,
                "查看完工历史与核内确定性事件日志 [F4]",
            ),
            (
                MainDrawer::Dispatch,
                GizmoIcon::DockDispatch,
                "插单调试",
                "F6",
                None,
                AMBER_BRIGHT,
                "针对选中设备手动下发检查/流转调试工单 [F6]",
            ),
        ];
        for (drawer, icon, title, hk, badge, badge_col, tip) in specs {
            let is_open = *open_drawer == Some(drawer);
            if draw_dock_tab(
                ui,
                btn_w,
                icon,
                title,
                hk,
                badge.as_deref(),
                badge_col,
                is_open,
                tip,
            ) {
                *open_drawer = if is_open { None } else { Some(drawer) };
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_dock_tab(
    ui: &mut egui::Ui,
    width: f32,
    icon: GizmoIcon,
    title: &str,
    hotkey: &str,
    badge: Option<&str>,
    badge_col: Color32,
    active: bool,
    tooltip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 46.0_f32), Sense::click());
    let p = ui.painter_at(rect);
    let bg = if active {
        AMBER_DARK_BG
    } else if resp.hovered() {
        GIZMO_HOVER
    } else {
        GIZMO_BG
    };
    p.rect_filled(rect, Rounding::same(2.0), bg);
    p.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(
            if active { 1.4_f32 } else { 1.0_f32 },
            if active || resp.hovered() {
                AMBER_BRIGHT
            } else {
                SLATE_BORDER
            },
        ),
    );
    if active {
        p.line_segment(
            [
                Pos2::new(rect.left() + 3.0_f32, rect.top() + 2.0_f32),
                Pos2::new(rect.right() - 3.0_f32, rect.top() + 2.0_f32),
            ],
            Stroke::new(2.2_f32, AMBER_BRIGHT),
        );
    }

    p.text(
        Pos2::new(rect.left() + 5.0_f32, rect.top() + 4.0_f32),
        egui::Align2::LEFT_TOP,
        hotkey,
        FontId::monospace(8.5),
        TEXT_MUTED,
    );
    if let Some(b) = badge {
        p.text(
            Pos2::new(rect.right() - 5.0_f32, rect.top() + 4.0_f32),
            egui::Align2::RIGHT_TOP,
            b,
            FontId::monospace(9.0),
            badge_col,
        );
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.center().y - 6.0_f32),
        Vec2::splat(20.0_f32),
    );
    let fg = if active { AMBER_BRIGHT } else { TEXT_PRIMARY };
    draw_gizmo_icon(&p, icon_rect, icon, fg);
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 4.0_f32),
        egui::Align2::CENTER_BOTTOM,
        title,
        FontId::proportional(10.5),
        fg,
    );
    resp.on_hover_text(tooltip).clicked()
}
