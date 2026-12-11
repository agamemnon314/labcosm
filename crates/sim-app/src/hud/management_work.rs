use super::{HudAction, TasksUiState, drawer_misc, drawer_tasks, task_dag};
use crate::app::selection::SelectedTarget;
use eframe::egui;
use sim_core::WorldView;

pub(crate) fn management_work(
    ui: &mut egui::Ui,
    v: &WorldView,
    selected: Option<&SelectedTarget>,
    tasks: &mut TasksUiState,
    graph: &mut bool,
    actions: &mut Vec<HudAction>,
) {
    if !v.has_workflow {
        return;
    }
    ui.horizontal(|ui| {
        ui.selectable_value(graph, false, "工作清单");
        ui.selectable_value(graph, true, "依赖图");
    });
    if *graph {
        if v.task_graph.nodes.is_empty() {
            ui.label("当前没有工作依赖");
        } else {
            task_dag::render_task_dag(
                ui,
                v,
                selected.and_then(SelectedTarget::portrait),
                tasks,
                actions,
            );
        }
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("work_orders")
        .max_height(ui.ctx().screen_rect().height() * 0.54)
        .show(ui, |ui| {
            if v.tasks.is_empty() {
                ui.label("目前没有工作，可在下方创建。");
            } else {
                let names = drawer_tasks::task_names(v);
                for task in &v.tasks {
                    let title = names
                        .get(&task.id)
                        .map(|name| (*name).to_owned())
                        .unwrap_or_else(|| drawer_tasks::format_task_kind(task));
                    let (status, color, can_cancel) = drawer_tasks::task_status_style(task);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(title);
                        ui.colored_label(color, status);
                        if can_cancel && ui.small_button("取消工作").clicked() {
                            actions.push(HudAction::CancelTask(task.id));
                        }
                    });
                }
            }
            ui.separator();
            ui.strong("创建工作");
            let station = selected.and_then(|target| {
                if let SelectedTarget::Station(id) = target {
                    Some(*id)
                } else {
                    None
                }
            });
            ui.menu_button(
                station
                    .and_then(|id| v.stations.iter().find(|s| s.id == id))
                    .map_or("选择目标设备", |s| s.name.as_str()),
                |ui| {
                    for s in &v.stations {
                        if ui.button(&s.name).clicked() {
                            actions.push(HudAction::SelectTarget(
                                crate::tween::SelectedTarget::Station(s.id),
                            ));
                            ui.close_menu();
                        }
                    }
                },
            );
            if let Some(s) = station.and_then(|id| v.stations.iter().find(|s| s.id == id)) {
                drawer_misc::station_orders(ui, v, s, actions);
            }
            if let Some(SelectedTarget::Room(room)) = selected
                && ui.button("创建所选房间的清洁工作").clicked()
            {
                actions.push(HudAction::EnqueueRoomSanitize(*room));
            }
            drawer_misc::render_sop_batch_orders(ui, v, actions);
        });
}
