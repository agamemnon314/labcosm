use super::HudAction;
use super::widgets::draw_panel_fillable_bar;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, OK_GREEN, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW,
    WORK_EMERALD,
};
use eframe::egui;
use sim_core::{MachineState, SampleLocation, WorldView};

pub(crate) fn render_materials_drawer(
    ui: &mut egui::Ui,
    view: &WorldView,
    actions: &mut Vec<HudAction>,
) {
    egui::ScrollArea::vertical()
        .id_salt("drawer_materials_scroll")
        .show(ui, |ui| {
            render_reagents_section(ui, view, actions);
            render_samples_section(ui, view);
            render_station_states_section(ui, view);
        });
}

fn render_reagents_section(ui: &mut egui::Ui, view: &WorldView, actions: &mut Vec<HudAction>) {
    ui.label(
        egui::RichText::new("试剂消耗与台账守恒")
            .strong()
            .size(11.0)
            .color(OK_GREEN),
    );
    if !view.reagent_catalog.is_empty() {
        for r in &view.reagent_catalog {
            let total = r.total_received.saturating_add(r.total_produced).max(1);
            let ratio = (r.in_stock as f32 / total as f32).clamp(0.0_f32, 1.0_f32);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} {}", r.id, r.name))
                        .size(11.0)
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("补料 +1")
                        .on_hover_text(format!("向 {} 补给 +1 份入库", r.name))
                        .clicked()
                    {
                        actions.push(HudAction::RestockTypedReagent(r.id));
                    }
                });
            });
            draw_panel_fillable_bar(
                ui,
                ratio,
                if r.reservable == 0 {
                    DANGER_RED
                } else {
                    WORK_EMERALD
                },
                &format!(
                    "在库 {} · 可用 {} · 在途 {} · 已耗 {}",
                    r.in_stock, r.reservable, r.carried_unconsumed, r.total_consumed
                ),
            );
            ui.add_space(3.0_f32);
        }
    } else if let Some(r) = &view.reagent {
        let total = r.total_received.max(1);
        let ratio = (r.in_stock as f32 / total as f32).clamp(0.0_f32, 1.0_f32);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&r.name).size(11.0).color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("补料 +1").clicked() {
                    actions.push(HudAction::RestockReagent);
                }
            });
        });
        draw_panel_fillable_bar(
            ui,
            ratio,
            if r.reservable == 0 {
                DANGER_RED
            } else {
                WORK_EMERALD
            },
            &format!(
                "在库 {} · 可用 {} · 在途 {} · 已耗 {}",
                r.in_stock, r.reservable, r.carried_unconsumed, r.total_consumed
            ),
        );
    } else {
        ui.label(egui::RichText::new("当前场景未配置试剂库存").color(TEXT_MUTED));
    }
}

fn render_samples_section(ui: &mut egui::Ui, view: &WorldView) {
    ui.separator();
    ui.label(
        egui::RichText::new("物理样本去向追踪")
            .strong()
            .size(11.0)
            .color(AUTO_CYAN),
    );
    if view.samples.is_empty() {
        ui.label(egui::RichText::new("当前场景无追踪样本管").color(TEXT_MUTED));
        return;
    }
    for c in &view.quantities.containers {
        ui.label(format!(
            "容器 {} · {} / {} 单位",
            c.carrier, c.units, c.capacity
        ));
    }
    for r in &view.quantities.readings {
        ui.label(format!(
            "t{} · 仪器 {} · 容器 {} · 读数 {}",
            r.tick.0, r.input.station, r.input.carrier, r.value
        ));
    }
    for s in &view.samples {
        let (loc_str, col) = match s.location {
            SampleLocation::StorageSlot { slot_id } => (format!("样本架 {slot_id}"), TEXT_PRIMARY),
            SampleLocation::CarriedBy { worker_id } => {
                (format!("由 {worker_id} 携行中"), AUTO_CYAN)
            }
            SampleLocation::InsideStation { station_id } => {
                (format!("设备 {station_id} 处理中"), WORK_EMERALD)
            }
            SampleLocation::StationOutput { station_id } => {
                (format!("{station_id} 输出位待卸载"), WARN_YELLOW)
            }
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("· {} {}", s.id, s.name))
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
            ui.colored_label(col, loc_str);
        });
        if let Some((source, condition)) = s.protection {
            use sim_core::ProtectionSource::*;
            let source = match source {
                Ambient => "周围环境",
                Room => "房间设施",
                Chamber => "设备腔体",
                Slot => "独立储位",
                Container => "随身容器",
            };
            ui.small(format!("当前保护来自{source} · {}", condition.label_cn()));
        }
        if let Some(max) = s.max_ambient_exposure_ticks {
            let ratio =
                (s.ambient_exposure_ticks as f32 / max.max(1) as f32).clamp(0.0_f32, 1.0_f32);
            let bar_col = if s.thermally_compromised {
                DANGER_RED
            } else if ratio >= 0.65_f32 {
                WARN_YELLOW
            } else {
                AUTO_CYAN
            };
            let label = if s.thermally_compromised {
                format!(
                    "已温敏失活 · 暴露 {}/{max}t ({})",
                    s.ambient_exposure_ticks,
                    s.storage_condition.label_cn()
                )
            } else {
                format!(
                    "冷链暴露预算 {}/{max}t · {}",
                    s.ambient_exposure_ticks,
                    s.storage_condition.label_cn()
                )
            };
            draw_panel_fillable_bar(ui, ratio, bar_col, &label);
            ui.add_space(2.0_f32);
        }
    }
}

fn render_station_states_section(ui: &mut egui::Ui, view: &WorldView) {
    ui.separator();
    ui.label(
        egui::RichText::new("设备工艺与洁净状态")
            .strong()
            .size(11.0)
            .color(AMBER_BRIGHT),
    );
    for st in &view.stations {
        let (state_str, col) = match &st.machine_state {
            MachineState::CleanReady => ("洁净待机".to_owned(), OK_GREEN),
            MachineState::Configured {
                family_id,
                cycles_used,
                max_cycles,
            } => (
                format!("已配制 {family_id} ({cycles_used}/{max_cycles}轮)"),
                AUTO_CYAN,
            ),
            MachineState::DirtyNeedsCip {
                last_family,
                cycles_used,
            } => (
                format!("待清洗 CIP（上一家族 {last_family} · {cycles_used}轮）"),
                WARN_YELLOW,
            ),
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("· {} {}", st.id, st.name))
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
            ui.colored_label(col, state_str);
        });
    }
}
