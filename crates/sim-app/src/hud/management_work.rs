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
            work_list(ui, v, actions);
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

fn work_list(ui: &mut egui::Ui, v: &WorldView, actions: &mut Vec<HudAction>) {
    if v.task_graph.nodes.is_empty() && v.tasks.is_empty() {
        ui.label("目前没有工作，可在下方创建。");
        return;
    }
    let names = drawer_tasks::task_names(v);
    let stations: std::collections::HashMap<_, _> =
        v.stations.iter().map(|s| (s.id, s.name.as_str())).collect();
    for task in &v.tasks {
        let name = names.get(&task.id).copied();
        let title = work_title(v, task, name, stations.get(&task.station_id).copied());
        let (status, color, can_cancel) = drawer_tasks::task_status_style(task);
        ui.push_id(task.id, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(title);
                ui.colored_label(color, status);
                if can_cancel && ui.small_button("取消工作").clicked() {
                    actions.push(HudAction::CancelTask(task.id));
                }
            })
        });
    }
    if v.task_graph
        .nodes
        .iter()
        .any(|n| matches!(n, sim_core::TaskNodeView::Composite { .. }))
    {
        ui.collapsing("复合工序详情", |ui| {
            drawer_tasks::render_composites_section(ui, v)
        });
    }
    if !v.task_blocks.is_empty() || !v.wait_queue.is_empty() {
        ui.collapsing("等待与阻塞详情", |ui| {
            drawer_tasks::render_blocks_and_wait_section(ui, v, &names, actions)
        });
    }
}

fn work_title(
    v: &WorldView,
    task: &sim_core::TaskRecord,
    name: Option<&str>,
    station: Option<&str>,
) -> String {
    // Legacy standalone tasks get a generated graph name in Core. Show their physical subject instead.
    let activity = if let Some(name) = name.filter(|n| *n != format!("Task {}", task.id.0)) {
        name.to_owned()
    } else {
        match task.kind {
            sim_core::TaskKind::ManualCheck { .. } => "人工检查".to_owned(),
            sim_core::TaskKind::AutonomousSelfCheck { .. } => "自动自检".to_owned(),
            sim_core::TaskKind::SampleProcess { sample_id, .. } => v
                .samples
                .iter()
                .find(|s| s.id == sample_id)
                .map_or_else(|| "样品处理".to_owned(), |s| format!("处理 {}", s.name)),
        }
    };
    match station {
        Some(s) => format!("{activity} · {s}"),
        None => activity,
    }
}
