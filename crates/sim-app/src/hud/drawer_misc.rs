use super::HudAction;
use super::physical_controls::format_physical_event_cn;
use super::presets::ScenarioPreset;
use crate::theme::{self, AMBER, AMBER_BRIGHT, AUTO_CYAN, OK_GREEN, TEXT_PRIMARY, WARN_YELLOW};
use crate::tween::SelectedTarget;
use eframe::egui;
use sim_core::WorldView;

pub(super) fn render_logs_drawer(ui: &mut egui::Ui, view: &WorldView) {
    egui::ScrollArea::vertical()
        .id_salt("drawer_logs_scroll")
        .show(ui, |ui| {
            if !view.physical_events.is_empty() {
                ui.label(
                    egui::RichText::new(format!(
                        "物理事实事件流（{} 条）",
                        view.physical_events.len()
                    ))
                    .strong()
                    .size(11.0)
                    .color(AUTO_CYAN),
                );
                for ev in view.physical_events.iter().rev().take(36) {
                    let (msg, col) = format_physical_event_cn(ev);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("[t={}]", ev.tick.0))
                                .monospace()
                                .size(10.0)
                                .color(AMBER),
                        );
                        ui.label(egui::RichText::new(msg).size(10.5).color(col));
                    });
                }
                ui.separator();
            }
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

fn render_physical_dispatch_panel(
    ui: &mut egui::Ui,
    view: &WorldView,
    is_scripted_preset: bool,
    demo_script_enabled: bool,
    selected: SelectedTarget,
    actions: &mut Vec<HudAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("纯物理操作台（零工作流订单）")
                .strong()
                .size(11.0)
                .color(AUTO_CYAN),
        );
        if is_scripted_preset {
            let lbl = if demo_script_enabled {
                "模式: 自动演示脚本 (点击切手动)"
            } else {
                "模式: 手动物理操作 (点击恢复脚本)"
            };
            if theme::seg_button(ui, lbl, !demo_script_enabled).clicked() {
                actions.push(HudAction::ToggleDemoScript);
            }
        }
    });
    ui.add_space(4.0_f32);
    if let SelectedTarget::Station(id) = selected
        && let Some(st) = view.stations.iter().find(|s| s.id == id)
        && ui
            .button(if st.supply_interrupted {
                "恢复供给"
            } else {
                "注入断供"
            })
            .clicked()
    {
        actions.push(HudAction::ApplyIntervention(
            sim_core::WorldIntervention::SetStationSupply {
                station_id: id,
                available: st.supply_interrupted,
            },
        ));
    }
}

pub(super) fn render_dispatch_drawer(
    ui: &mut egui::Ui,
    view: &WorldView,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    selected: SelectedTarget,
    actions: &mut Vec<HudAction>,
) {
    let is_scripted_preset = preset.supports_demo();
    if is_scripted_preset || !view.has_workflow {
        render_physical_dispatch_panel(
            ui,
            view,
            is_scripted_preset,
            demo_script_enabled,
            selected,
            actions,
        );
        return;
    }

    let SelectedTarget::Station(id) = selected else {
        ui.label("请选择目标设备");
        return;
    };
    let Some(target_st) = view.stations.iter().find(|s| s.id == id) else {
        return;
    };
    ui.strong(&target_st.name);
    station_orders(ui, view, target_st, actions);
    render_sop_batch_orders(ui, view, actions);
}

pub(super) fn station_orders(
    ui: &mut egui::Ui,
    view: &WorldView,
    target_st: &sim_core::StationView,
    actions: &mut Vec<HudAction>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(format!(
                "新建人工检查 ({}t)",
                target_st.default_check_duration_ticks
            ))
            .on_hover_text("向所选设备提交全程人工检查，由现场调度安排人员")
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
    });
    if view.samples.is_empty() {
        ui.label("现场没有样品，暂时无法创建样品处理或流转工作。");
        return;
    }
    ui.menu_button("新建样本上机", |ui| {
        for sample in &view.samples {
            if ui.button(&sample.name).clicked() {
                actions.push(HudAction::EnqueueSampleProcess(
                    target_st.id,
                    sample.id,
                    None,
                ));
                ui.close_menu();
            }
        }
    });
    if view.stations.len() > 1 {
        ui.menu_button("新建样本流转", |ui| {
            for sample in &view.samples {
                ui.menu_button(&sample.name, |ui| {
                    for next in view.stations.iter().filter(|st| st.id != target_st.id) {
                        if ui
                            .button(format!("{} → {}", target_st.name, next.name))
                            .clicked()
                        {
                            actions.push(HudAction::EnqueueSampleProcess(
                                target_st.id,
                                sample.id,
                                Some(next.id),
                            ));
                            ui.close_menu();
                        }
                    }
                });
            }
        });
    }
}

pub(super) fn render_sop_batch_orders(
    ui: &mut egui::Ui,
    view: &WorldView,
    actions: &mut Vec<HudAction>,
) {
    if view.sops.is_empty() {
        return;
    }
    ui.separator();
    ui.strong("标准工艺与批次投产");
    for sop in &view.sops {
        ui.push_id(sop.id, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{}（{} 步 · {} 个样品）",
                    sop.name, sop.step_count, sop.sample_slots
                ));
                let key = ui.id().with("batch-members");
                let pass = ui.ctx().cumulative_pass_nr();
                if view.samples.len() < sop.sample_slots {
                    ui.label(format!(
                        "需 {} 份样品，现场有 {} 份",
                        sop.sample_slots,
                        view.samples.len()
                    ));
                    return;
                }
                ui.menu_button("选择批次样品", |ui| {
                    let mut members = ui
                        .data_mut(|d| d.get_temp::<(u64, Vec<sim_core::SampleId>)>(key))
                        .filter(|(seen, _)| seen.saturating_add(1) >= pass)
                        .map(|(_, members)| members)
                        .unwrap_or_default();
                    for s in &view.samples {
                        let mut checked = members.contains(&s.id);
                        if ui.checkbox(&mut checked, &s.name).changed() {
                            if checked {
                                members.push(s.id);
                            } else {
                                members.retain(|id| *id != s.id);
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            members.len() == sop.sample_slots,
                            egui::Button::new("投产所选样品"),
                        )
                        .clicked()
                    {
                        actions.push(HudAction::SubmitNextBatchOrder(
                            sop.id,
                            std::mem::take(&mut members),
                        ));
                        ui.close_menu();
                    }
                    ui.data_mut(|d| d.insert_temp(key, (pass, members)));
                });
            })
        });
    }
    for ord in &view.batch_orders {
        ui.label(format!("已建批次 · {}", ord.name));
    }
}
