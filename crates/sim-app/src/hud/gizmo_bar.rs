use super::HudAction;
use super::widgets::track_rect;
use crate::art::{GizmoIcon, draw_gizmo_icon};
use crate::theme::{
    AMBER_BRIGHT, AMBER_DARK_BG, GIZMO_BG, GIZMO_DISABLED, GIZMO_HOVER, NAMEPLATE_BG, SLATE_BORDER,
    SLATE_BORDER_LIGHT, TEXT_MUTED, TEXT_PRIMARY,
};
use eframe::egui::{self, Color32, FontId, Key, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{TaskStatus, WorldView};

struct GizmoSpec<'a> {
    icon: GizmoIcon,
    label: &'a str,
    hotkey_label: &'a str,
    top_right: Option<&'a str>,
    enabled: bool,
    tooltip: &'a str,
    hotkey: Key,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_gizmo_bar(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    view: &WorldView,
    pane_w: f32,
    has_snapshot: bool,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let gizmo_start_x = 12.0_f32 + pane_w + 10.0_f32;
    let time_box_w = 246.0_f32;
    let avail_gizmo_w = (screen.width() - gizmo_start_x - time_box_w - 22.0_f32).max(200.0_f32);
    let has_samples = !view.samples.is_empty();
    let has_reagent = view.reagent.is_some();
    let tile_count = 8usize + usize::from(has_samples) + usize::from(has_reagent);
    let max_tile_fit = ((avail_gizmo_w - ((tile_count.saturating_sub(1)) as f32 * 4.0_f32))
        / tile_count as f32)
        .floor();
    let tile_size = max_tile_fit.clamp(50.0_f32, 68.0_f32);
    let can_cancel = view.tasks.iter().any(|t| {
        matches!(
            t.status,
            TaskStatus::Pending
                | TaskStatus::Suspended { .. }
                | TaskStatus::InProgress { .. }
                | TaskStatus::AutonomousRunning { .. }
                | TaskStatus::HoldingForEndGate { .. }
                | TaskStatus::AwaitingUnload { .. }
        ) && !t.cancel_requested
    }) || view.workers.iter().any(|w| w.active_job_id.is_some());

    let gizmo_area = egui::Area::new(egui::Id::new("hud_gizmos"))
        .anchor(
            egui::Align2::LEFT_BOTTOM,
            Vec2::new(gizmo_start_x, -12.0_f32),
        )
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_max_width(avail_gizmo_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0_f32);
                render_gizmo_buttons(
                    ui,
                    view,
                    tile_size,
                    has_samples,
                    has_reagent,
                    has_snapshot,
                    can_cancel,
                    actions,
                );
            });
        });
    track_rect(screen, pointer, gizmo_area.response.rect, pointer_over_hud);
}

#[allow(clippy::too_many_arguments)]
fn render_gizmo_buttons(
    ui: &mut egui::Ui,
    view: &WorldView,
    tile_size: f32,
    has_samples: bool,
    has_reagent: bool,
    has_snapshot: bool,
    can_cancel: bool,
    actions: &mut Vec<HudAction>,
) {
    let manual_tr = format!("{}t", view.station.default_check_duration_ticks);
    let manual_tip = format!(
        "添加人工检查任务（{} ticks），自动空闲调度人员并启动播放",
        view.station.default_check_duration_ticks
    );
    let auto_tr = format!(
        "{}+{}t",
        view.station.default_auto_setup_ticks, view.station.default_auto_run_ticks
    );
    let auto_tip = format!(
        "添加人机分离自检任务：人工启动 {}t 后人员释放，设备独立运行 {}t",
        view.station.default_auto_setup_ticks, view.station.default_auto_run_ticks
    );

    if draw_gizmo_tile(
        ui,
        tile_size,
        GizmoSpec {
            icon: GizmoIcon::ManualCheck,
            label: "人工检查",
            hotkey_label: "1",
            top_right: Some(&manual_tr),
            enabled: true,
            tooltip: &manual_tip,
            hotkey: Key::Num1,
        },
    ) {
        actions.push(HudAction::EnqueueManualCheck);
    }
    if draw_gizmo_tile(
        ui,
        tile_size,
        GizmoSpec {
            icon: GizmoIcon::AutonomousCheck,
            label: "自动自检",
            hotkey_label: "2",
            top_right: Some(&auto_tr),
            enabled: true,
            tooltip: &auto_tip,
            hotkey: Key::Num2,
        },
    ) {
        actions.push(HudAction::EnqueueAutonomousCheck);
    }
    if has_samples
        && draw_gizmo_tile(
            ui,
            tile_size,
            GizmoSpec {
                icon: GizmoIcon::SampleProcess,
                label: "样本流转",
                hotkey_label: "3",
                top_right: if view.stations.len() >= 2 {
                    Some("A→B")
                } else {
                    None
                },
                enabled: true,
                tooltip: "新建样本取放加工任务（自动适配当前单站 S8/S9 或双站 A→B 流水线）",
                hotkey: Key::Num3,
            },
        )
    {
        actions.push(HudAction::EnqueueSampleProcess);
    }
    if has_reagent
        && draw_gizmo_tile(
            ui,
            tile_size,
            GizmoSpec {
                icon: GizmoIcon::RestockReagent,
                label: "补料 +1",
                hotkey_label: "G",
                top_right: None,
                enabled: true,
                tooltip: "补给 +1 份试剂入库（即时唤醒因 MissingReagent 阻塞的排队任务）",
                hotkey: Key::G,
            },
        )
    {
        actions.push(HudAction::RestockReagent);
    }
    render_utility_gizmos(ui, tile_size, has_snapshot, can_cancel, actions);
}

fn render_utility_gizmos(
    ui: &mut egui::Ui,
    tile_size: f32,
    has_snapshot: bool,
    can_cancel: bool,
    actions: &mut Vec<HudAction>,
) {
    let tiles = [
        (
            GizmoIcon::SaveSnapshot,
            "快存 S7",
            "F5",
            true,
            "保存当前世界状态 JSON 快照（含在途路径/自主读秒/样本与台账）",
            Key::F5,
            HudAction::QuickSaveSnapshot,
        ),
        (
            GizmoIcon::LoadSnapshot,
            "读档 S7",
            "F9",
            has_snapshot,
            if has_snapshot {
                "恢复上一次保存的 S7 快照并继续推进"
            } else {
                "尚未保存快照，请先按快存 S7 [F5]"
            },
            Key::F9,
            HudAction::QuickLoadSnapshot,
        ),
        (
            GizmoIcon::CancelTask,
            "取消任务",
            "C",
            can_cancel,
            if can_cancel {
                "尝试取消当前活跃/待办任务（已携样本将安全归位，自检按规则拒绝）"
            } else {
                "当前没有可取消的活跃或待办任务"
            },
            Key::C,
            HudAction::CancelMostRelevant,
        ),
        (
            GizmoIcon::StepOne,
            "单步 +1t",
            ".",
            true,
            "暂停并精确推进一步（+1 tick，1 tick = 1s）",
            Key::Period,
            HudAction::StepOne,
        ),
        (
            GizmoIcon::StepFive,
            "推进 +5t",
            ">",
            true,
            "暂停并连续推进 5 个确定性 Tick",
            Key::CloseBracket,
            HudAction::StepFive,
        ),
        (
            GizmoIcon::ResetScene,
            "重置实验",
            "R",
            true,
            "重置当前预设场景至 t=0 初始状态",
            Key::R,
            HudAction::ResetWorld,
        ),
    ];
    for (icon, label, hotkey_label, enabled, tooltip, hotkey, action) in tiles {
        if draw_gizmo_tile(
            ui,
            tile_size,
            GizmoSpec {
                icon,
                label,
                hotkey_label,
                top_right: None,
                enabled,
                tooltip,
                hotkey,
            },
        ) {
            actions.push(action);
        }
    }
}

fn draw_gizmo_tile(ui: &mut egui::Ui, size: f32, spec: GizmoSpec<'_>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter_at(rect);

    let bg = if !spec.enabled {
        GIZMO_DISABLED
    } else if resp.is_pointer_button_down_on() {
        AMBER_DARK_BG
    } else if resp.hovered() {
        GIZMO_HOVER
    } else {
        GIZMO_BG
    };
    let border = if !spec.enabled {
        SLATE_BORDER
    } else if resp.hovered() {
        AMBER_BRIGHT
    } else {
        SLATE_BORDER_LIGHT
    };
    let icon_col = if spec.enabled {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };

    painter.rect_filled(rect, Rounding::same(2.0), bg);
    painter.rect_stroke(rect, Rounding::same(2.0), Stroke::new(1.2_f32, border));

    let icon_area = Rect::from_min_max(
        rect.left_top() + Vec2::new(6.0_f32, 12.0_f32),
        Pos2::new(rect.right() - 6.0_f32, rect.bottom() - 20.0_f32),
    );
    draw_gizmo_icon(&painter, icon_area, spec.icon, icon_col);

    painter.text(
        rect.left_top() + Vec2::new(4.0_f32, 2.0_f32),
        egui::Align2::LEFT_TOP,
        spec.hotkey_label,
        FontId::monospace(9.5),
        if spec.enabled {
            TEXT_MUTED
        } else {
            Color32::from_rgb(80, 90, 102)
        },
    );

    if let Some(tr) = spec.top_right {
        let tr_rect = Rect::from_min_max(
            Pos2::new(rect.right() - 34.0_f32, rect.top() + 2.0_f32),
            Pos2::new(rect.right() - 2.0_f32, rect.top() + 14.0_f32),
        );
        painter.rect_filled(tr_rect, Rounding::same(1.5), NAMEPLATE_BG);
        painter.text(
            tr_rect.center(),
            egui::Align2::CENTER_CENTER,
            tr,
            FontId::monospace(8.5),
            AMBER_BRIGHT,
        );
    }

    let label_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 1.0_f32, rect.bottom() - 18.0_f32),
        Pos2::new(rect.right() - 1.0_f32, rect.bottom() - 1.0_f32),
    );
    painter.rect_filled(
        label_rect,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: 2.0,
            se: 2.0,
        },
        NAMEPLATE_BG,
    );
    painter.text(
        label_rect.center(),
        egui::Align2::CENTER_CENTER,
        spec.label,
        FontId::proportional(if size < 66.0_f32 { 9.5 } else { 10.5 }),
        if spec.enabled {
            TEXT_PRIMARY
        } else {
            TEXT_MUTED
        },
    );

    let key_triggered = spec.enabled
        && !ui.ctx().wants_keyboard_input()
        && ui.ctx().input(|i| i.key_pressed(spec.hotkey));

    let clicked = resp.clicked();
    resp.on_hover_text(spec.tooltip);
    (spec.enabled && clicked) || key_triggered
}
