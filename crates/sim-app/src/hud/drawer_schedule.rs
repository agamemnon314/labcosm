use super::HudAction;
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, INFO_BLUE, SLATE_BORDER, SLATE_INPUT, TEXT_MUTED, TEXT_PRIMARY,
    WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{DispatchPolicy, ShiftSchedule, WorkerView, WorldView};

pub(super) fn render_schedule_drawer(
    ui: &mut egui::Ui,
    view: &WorldView,
    actions: &mut Vec<HudAction>,
) {
    egui::ScrollArea::vertical()
        .id_salt("drawer_schedule_scroll")
        .show(ui, |ui| {
            render_policy_switcher(ui, view, actions);
            ui.separator();
            ui.label(
                egui::RichText::new("人员班次时间表（ONI / RimWorld 周期视图）")
                    .strong()
                    .size(11.0)
                    .color(AUTO_CYAN),
            );
            ui.add_space(3.0_f32);
            for w in &view.workers {
                render_worker_shift_row(ui, w, view.now_tick.0);
                ui.add_space(4.0_f32);
            }
        });
}

fn render_policy_switcher(ui: &mut egui::Ui, view: &WorldView, actions: &mut Vec<HudAction>) {
    if !view.has_workflow {
        ui.colored_label(
            AUTO_CYAN,
            "纯物理世界模式：未挂载中央调度策略（仅保留人员班次表观测）",
        );
        return;
    }
    ui.label(
        egui::RichText::new("中央调度策略")
            .strong()
            .size(11.0)
            .color(AMBER_BRIGHT),
    );
    ui.horizontal(|ui| {
        let is_util = matches!(view.dispatch_policy, DispatchPolicy::Utility);
        let is_fifo = matches!(view.dispatch_policy, DispatchPolicy::Fifo);
        if theme::seg_button(ui, "智能效用优先 (Utility)", is_util)
            .on_hover_text("综合工位紧迫度、优先级与距离效用打分，支持 PreemptResume 抢占插单")
            .clicked()
        {
            actions.push(HudAction::SetDispatchPolicy(DispatchPolicy::Utility));
        }
        if theme::seg_button(ui, "先到先服务 (FIFO)", is_fifo)
            .on_hover_text("严格按工序创建时间与编号顺序依次派工，不进行高优抢占")
            .clicked()
        {
            actions.push(HudAction::SetDispatchPolicy(DispatchPolicy::Fifo));
        }
    });
    let hint = match &view.dispatch_policy {
        DispatchPolicy::Utility => {
            "当前：综合紧迫度/优先级择优，并遵守所有前置、CIP 与班次硬约束。"
        }
        DispatchPolicy::Fifo => {
            "当前：按创建时间与单号 FIFO 稳定派工，并遵守所有前置、CIP 与班次硬约束。"
        }
        DispatchPolicy::FixedOrder { task_order, .. } => {
            ui.colored_label(
                AUTO_CYAN,
                format!(
                    "当前：外部固定排程序列（{} 项，仍遵守硬约束仲裁）。",
                    task_order.len()
                ),
            );
            return;
        }
    };
    ui.label(egui::RichText::new(hint).size(10.0).color(TEXT_MUTED));
}

fn render_worker_shift_row(ui: &mut egui::Ui, w: &WorkerView, now_tick: u64) {
    ui.horizontal(|ui| {
        let (duty_txt, duty_col) = if w.on_duty {
            ("当班", WORK_EMERALD)
        } else {
            ("休班", WARN_YELLOW)
        };
        ui.label(
            egui::RichText::new(format!("{} {}", w.id, w.name))
                .size(11.0)
                .color(TEXT_PRIMARY),
        );
        ui.colored_label(duty_col, duty_txt);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "注意力 {}‰ · 托盘 {}/{}",
                    w.active_attention_permille,
                    w.carried_samples.len(),
                    w.tray_capacity
                ))
                .size(10.0)
                .color(TEXT_MUTED),
            );
        });
    });

    if let Some(shift) = &w.shift {
        draw_full_shift_bar(ui, shift, now_tick);
    } else {
        let w_px = ui.available_width().max(120.0_f32);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w_px, 16.0_f32), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(
            rect,
            Rounding::same(2.0),
            INFO_BLUE.gamma_multiply(0.28_f32),
        );
        p.rect_stroke(
            rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, INFO_BLUE.gamma_multiply(0.60_f32)),
        );
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "全天候执勤（无班次限制）",
            FontId::proportional(9.5),
            TEXT_PRIMARY,
        );
    }
}

fn draw_full_shift_bar(ui: &mut egui::Ui, shift: &ShiftSchedule, now_tick: u64) {
    if shift.cycle_ticks == 0 {
        return;
    }
    let w_px = ui.available_width().max(120.0_f32);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w_px, 18.0_f32), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(2.0), SLATE_INPUT);
    let cyc = shift.cycle_ticks as f32;
    for win in &shift.on_duty {
        let x0 = rect.left() + rect.width() * (win.start_tick as f32 / cyc);
        let x1 = rect.left() + rect.width() * (win.end_tick as f32 / cyc);
        let seg = Rect::from_min_max(
            Pos2::new(x0, rect.top() + 2.0),
            Pos2::new(x1, rect.bottom() - 2.0),
        );
        p.rect_filled(
            seg,
            Rounding::same(1.5),
            WORK_EMERALD.gamma_multiply(0.70_f32),
        );
        if seg.width() >= 28.0_f32 {
            p.text(
                seg.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}..{}", win.start_tick, win.end_tick),
                FontId::monospace(9.0),
                Color32::WHITE,
            );
        }
    }
    let phase = now_tick % shift.cycle_ticks;
    let cursor_x = rect.left() + rect.width() * (phase as f32 / cyc);
    p.line_segment(
        [
            Pos2::new(cursor_x, rect.top()),
            Pos2::new(cursor_x, rect.bottom()),
        ],
        Stroke::new(2.0_f32, AMBER_BRIGHT),
    );
    p.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, SLATE_BORDER),
    );
    let windows_desc = shift
        .on_duty
        .iter()
        .map(|win| format!("[{},{})", win.start_tick, win.end_tick))
        .collect::<Vec<_>>()
        .join(", ");
    resp.on_hover_text(format!(
        "循环周期 {} ticks · 当前相位 {phase}/{}\n在岗时段：{windows_desc}",
        shift.cycle_ticks, shift.cycle_ticks
    ));
}
