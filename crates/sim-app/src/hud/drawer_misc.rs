use super::HudAction;
use crate::theme::{
    self, AMBER, AMBER_BRIGHT, AUTO_CYAN, OK_GREEN, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW,
};
use crate::tween::SelectedTarget;
use eframe::egui;
use sim_core::WorldView;

pub(super) fn render_logs_drawer(ui: &mut egui::Ui, view: &WorldView) {
    egui::ScrollArea::vertical()
        .id_salt("drawer_logs_scroll")
        .show(ui, |ui| {
            if !view.completions.is_empty() || !view.cancellations.is_empty() {
                ui.label(
                    egui::RichText::new("近期完工与取消")
                        .strong()
                        .size(11.0)
                        .color(OK_GREEN),
                );
                for rec in view.completions.iter().rev().take(6) {
                    let auto_part = if rec.auto_ticks > 0 {
                        format!(" + 自动{}t", rec.auto_ticks)
                    } else {
                        String::new()
                    };
                    ui.colored_label(
                        OK_GREEN,
                        format!(
                            "· [完工] {} ({}) · 人工{}t{auto_part} · t=[{}, {})",
                            rec.job_id,
                            rec.worker_id,
                            rec.duration_ticks,
                            rec.start_tick,
                            rec.completed_tick
                        ),
                    );
                }
                for cre in view.cancellations.iter().rev().take(4) {
                    let id_str = cre
                        .task_id
                        .map(|t| t.to_string())
                        .or_else(|| cre.job_id.map(|j| j.to_string()))
                        .unwrap_or_else(|| "-".to_owned());
                    ui.colored_label(
                        WARN_YELLOW,
                        format!("· [取消] {id_str} 于 t={} 释放", cre.cancelled_tick),
                    );
                }
                ui.separator();
            }
            ui.label(
                egui::RichText::new("仿真事件时间轴")
                    .strong()
                    .size(11.0)
                    .color(AMBER_BRIGHT),
            );
            for entry in view.logs.iter().rev() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("[t={}]", entry.tick))
                            .monospace()
                            .size(10.5)
                            .color(AMBER),
                    );
                    ui.label(
                        egui::RichText::new(&entry.message)
                            .size(10.5)
                            .color(TEXT_PRIMARY),
                    );
                });
            }
        });
}

pub(super) fn render_dispatch_drawer(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: SelectedTarget,
    actions: &mut Vec<HudAction>,
) {
    let target_st = match selected {
        SelectedTarget::Station(sid) => view
            .stations
            .iter()
            .find(|s| s.id == sid)
            .unwrap_or(&view.station),
        SelectedTarget::Worker(_) => &view.station,
    };
    ui.label(
        egui::RichText::new(format!(
            "当前目标设备：{} ({})",
            target_st.name, target_st.id
        ))
        .strong()
        .size(11.0)
        .color(AMBER_BRIGHT),
    );
    ui.label(
        egui::RichText::new("用于手工压测：向选中设备直接插入传统单机/流水线工单")
            .size(10.0)
            .color(TEXT_MUTED),
    );
    ui.add_space(6.0_f32);

    ui.horizontal_wrapped(|ui| {
        if ui
            .button(format!(
                "新建人工检查 ({}t)",
                target_st.default_check_duration_ticks
            ))
            .on_hover_text("向选中设备加入一条全程人工检查任务并自动开始运行")
            .clicked()
        {
            actions.push(HudAction::EnqueueManualCheck);
        }
        if ui
            .button(format!(
                "新建自动自检 ({}+{}t)",
                target_st.default_auto_setup_ticks, target_st.default_auto_run_ticks
            ))
            .on_hover_text("人工启动后释放人员，由设备自主完成剩余运行")
            .clicked()
        {
            actions.push(HudAction::EnqueueAutonomousCheck);
        }
        if !view.samples.is_empty()
            && ui
                .button(if view.stations.len() >= 2 {
                    "新建样本流转 (A -> B)"
                } else {
                    "新建样本上机"
                })
                .on_hover_text("派工取用空闲样本上机处理")
                .clicked()
        {
            actions.push(HudAction::EnqueueSampleProcess);
        }
        if theme::danger_button(ui, "取消当前最活跃任务").clicked() {
            actions.push(HudAction::CancelMostRelevant);
        }
    });

    if !view.sops.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("标准工艺配方库 (SOP) 与批次投产")
                .strong()
                .size(11.0)
                .color(AUTO_CYAN),
        );
        for sop in &view.sops {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}（{}步 · {}样本槽）",
                        sop.id, sop.name, sop.step_count, sop.sample_slots
                    ))
                    .size(10.5)
                    .color(TEXT_PRIMARY),
                );
                if theme::seg_button(ui, "投产新批次", true).clicked() {
                    actions.push(HudAction::SubmitNextBatchOrder(sop.id));
                }
            });
        }
        for ord in &view.batch_orders {
            ui.label(
                egui::RichText::new(format!(
                    "· {} {} ({}) -> 复合节点 {}",
                    ord.id, ord.name, ord.sop_id, ord.root_task_id
                ))
                .size(10.0)
                .color(TEXT_MUTED),
            );
        }
    }
}
