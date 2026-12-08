use crate::theme::{
    AUTO_CYAN, DANGER_RED, INFO_BLUE, OK_GREEN, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui;
use sim_core::{BatchProcessMode, CompositeStatus, MachineState, TaskNodeView, WorldView};

pub(super) fn render_task_graph_summary(ui: &mut egui::Ui, view: &WorldView) {
    let composites: Vec<&TaskNodeView> = view
        .task_graph
        .nodes
        .iter()
        .filter(|n| matches!(n, TaskNodeView::Composite { .. }))
        .collect();
    if !composites.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("复合任务跨度 / Composite Task Spans")
                .strong()
                .size(11.0)
                .color(AUTO_CYAN),
        );
        for node in composites {
            if let TaskNodeView::Composite {
                id,
                name,
                children,
                status,
                accrued_cost,
                ..
            } = node
            {
                let (st_str, col) = match status {
                    CompositeStatus::Pending => ("待启动", TEXT_MUTED),
                    CompositeStatus::Active { started_tick } => {
                        return_active_label(
                            ui,
                            *id,
                            name,
                            children.len(),
                            *started_tick,
                            accrued_cost.total_milli(),
                        );
                        continue;
                    }
                    CompositeStatus::HoldingForEndGate { .. } => ("终点保持", WARN_YELLOW),
                    CompositeStatus::Completed {
                        started_tick,
                        completed_tick,
                    } => {
                        ui.colored_label(
                            INFO_BLUE,
                            format!(
                                "· {id} [{name}] 已完成 [{started_tick}, {completed_tick}) · 成本 {}m",
                                accrued_cost.total_milli()
                            ),
                        );
                        continue;
                    }
                    CompositeStatus::Cancelled { .. } => ("已取消", DANGER_RED),
                    CompositeStatus::Expired { .. } => ("已超时", DANGER_RED),
                    CompositeStatus::Skipped => ("已跳过", TEXT_MUTED),
                };
                ui.colored_label(
                    col,
                    format!("· {id} [{name}] ({} 子项) -> {st_str}", children.len()),
                );
            }
        }
    }

    render_cost_and_reagents(ui, view);
}

fn render_cost_and_reagents(ui: &mut egui::Ui, view: &WorldView) {
    let c = &view.cost_summary;
    if c.total_milli() != 0 {
        ui.separator();
        ui.label(
            egui::RichText::new(format!(
                "总成本 {}m（固{}+机{}+人{}+料{}+延{}+窗{}）",
                c.total_milli(),
                c.fixed_cost_milli,
                c.facility_cost_milli,
                c.labor_cost_milli,
                c.material_cost_milli,
                c.tardiness_cost_milli,
                c.window_penalty_milli
            ))
            .size(10.5)
            .color(OK_GREEN),
        );
    }

    if !view.reagent_catalog.is_empty()
        && view.reagent_catalog.len() > usize::from(view.reagent.is_some())
    {
        ui.separator();
        for r in &view.reagent_catalog {
            ui.label(
                egui::RichText::new(format!(
                    "· {} {}：收{}+产{}=库{}+在途{}+耗{}",
                    r.id,
                    r.name,
                    r.total_received,
                    r.total_produced,
                    r.in_stock,
                    r.carried_unconsumed,
                    r.total_consumed
                ))
                .size(10.5)
                .color(TEXT_PRIMARY),
            );
        }
    }
    render_station_batch_states(ui, view);
}

fn render_station_batch_states(ui: &mut egui::Ui, view: &WorldView) {
    let interesting: Vec<&sim_core::StationView> = view
        .stations
        .iter()
        .filter(|s| {
            !matches!(s.batch_spec.mode, BatchProcessMode::Single)
                || !matches!(s.machine_state, MachineState::CleanReady)
                || s.active_batch.is_some()
        })
        .collect();
    if interesting.is_empty() {
        return;
    }
    ui.separator();
    for w in &view.workers {
        if w.tray_capacity > 1 || !w.carried_samples.is_empty() || w.active_attention_permille > 0 {
            ui.label(
                egui::RichText::new(format!(
                    "· {} {}：托盘 {}/{} · 注意力 {}‰",
                    w.id,
                    w.name,
                    w.carried_samples.len(),
                    w.tray_capacity,
                    w.active_attention_permille
                ))
                .size(10.5)
                .color(AUTO_CYAN),
            );
        }
    }
    for st in interesting {
        let state_str = match &st.machine_state {
            MachineState::CleanReady => "CleanReady".to_owned(),
            MachineState::Configured {
                family_id,
                cycles_used,
                max_cycles,
            } => format!("已配制 {family_id} ({cycles_used}/{max_cycles})"),
            MachineState::DirtyNeedsCip {
                last_family,
                cycles_used,
            } => format!("需 CIP（{last_family} · {cycles_used} 轮）"),
        };
        let batch_str = st.active_batch.as_ref().map_or_else(String::new, |b| {
            format!(" · 批运行 {}/{}t", b.ticks_remaining, b.total_auto_ticks)
        });
        let color = match st.machine_state {
            MachineState::DirtyNeedsCip { .. } => DANGER_RED,
            MachineState::Configured { .. } => INFO_BLUE,
            MachineState::CleanReady => OK_GREEN,
        };
        ui.colored_label(
            color,
            format!("· {} {} 状态: {state_str}{batch_str}", st.id, st.name),
        );
    }
}

fn return_active_label(
    ui: &mut egui::Ui,
    id: sim_core::TaskId,
    name: &str,
    child_count: usize,
    started_tick: sim_core::SimTick,
    cost_milli: i64,
) {
    ui.colored_label(
        WORK_EMERALD,
        format!(
            "· {id} [{name}] 进行中（t={started_tick} 起，{child_count} 项，成本 {cost_milli}m）"
        ),
    );
}
