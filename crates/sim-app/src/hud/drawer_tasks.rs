use super::HudAction;
use super::task_dag::render_task_dag;
use super::{TasksUiState, TasksViewMode};
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, OK_GREEN, TEXT_MUTED, TEXT_PRIMARY,
    W2_CORAL, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::SelectedTarget;
use eframe::egui;
use sim_core::{
    CompositeStatus, TaskBlockReason, TaskId, TaskKind, TaskNodeView, TaskRecord, TaskStatus,
    WorldView,
};
use std::collections::HashMap;

pub(super) fn render_tasks_drawer(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: SelectedTarget,
    tasks_ui: &mut TasksUiState,
    actions: &mut Vec<HudAction>,
) {
    if !view.has_workflow && view.tasks.is_empty() {
        ui.colored_label(
            AUTO_CYAN,
            "当前为纯物理世界（未挂载 WorkflowRuntime 工作流引擎）。",
        );
        ui.label(
            egui::RichText::new(
                "请直接在下方检视面板或 [F6] 下发 PhysicalAction（移动/取放样/选装/启动/维修/培训/考核）或注入断供干预。",
            )
            .size(10.5)
            .color(TEXT_MUTED),
        );
        return;
    }
    ui.horizontal(|ui| {
        if theme::seg_button(ui, "工艺图谱 DAG", tasks_ui.mode == TasksViewMode::Dag).clicked()
        {
            tasks_ui.mode = TasksViewMode::Dag;
        }
        if theme::seg_button(ui, "清单列表", tasks_ui.mode == TasksViewMode::List).clicked() {
            tasks_ui.mode = TasksViewMode::List;
        }
        ui.label(
            egui::RichText::new(format!(
                "{}节点 / {}约束",
                view.tasks.len(),
                view.task_graph.edges.len()
            ))
            .size(10.0)
            .color(TEXT_MUTED),
        );
    });
    ui.add_space(3.0_f32);

    if tasks_ui.mode == TasksViewMode::Dag && view.task_graph.nodes.len() >= 2 {
        render_task_dag(ui, view, Some(selected), tasks_ui, actions);
        return;
    }

    let name_map = task_names(view);

    egui::ScrollArea::vertical()
        .id_salt("drawer_tasks_scroll")
        .show(ui, |ui| {
            render_composites_section(ui, view);
            render_atomic_tasks_section(ui, view, &name_map, actions);
            render_blocks_and_wait_section(ui, view, &name_map, actions);
        });
}

pub(super) fn task_names(view: &WorldView) -> HashMap<TaskId, &str> {
    let mut name_map: HashMap<TaskId, &str> = HashMap::new();
    for node in &view.task_graph.nodes {
        match node {
            TaskNodeView::Atomic { id, name, .. } | TaskNodeView::Composite { id, name, .. } => {
                name_map.insert(*id, name.as_str());
            }
        }
    }
    name_map
}

fn render_composites_section(ui: &mut egui::Ui, view: &WorldView) {
    let composites: Vec<&TaskNodeView> = view
        .task_graph
        .nodes
        .iter()
        .filter(|n| matches!(n, TaskNodeView::Composite { .. }))
        .collect();
    if composites.is_empty() {
        return;
    }
    ui.label(
        egui::RichText::new("复合工序总览")
            .strong()
            .size(11.0)
            .color(AUTO_CYAN),
    );
    for node in composites {
        let TaskNodeView::Composite {
            id,
            name,
            children,
            status,
            accrued_cost,
            ..
        } = node
        else {
            continue;
        };
        let (badge, col) = match status {
            CompositeStatus::Pending => ("待启动", TEXT_MUTED),
            CompositeStatus::Active { .. } => ("进行中", WORK_EMERALD),
            CompositeStatus::HoldingForEndGate { .. } => ("终点保持", WARN_YELLOW),
            CompositeStatus::Completed { .. } => ("已完工", INFO_BLUE),
            CompositeStatus::Cancelled { .. } => ("已取消", DANGER_RED),
            CompositeStatus::Expired { .. } => ("已超时", DANGER_RED),
            CompositeStatus::Skipped => ("已跳过", TEXT_MUTED),
        };
        let cost_yuan = accrued_cost.total_milli() as f64 / 1000.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{id} · {name} ({}项)", children.len()))
                    .size(11.0)
                    .color(TEXT_PRIMARY),
            );
            ui.colored_label(col, badge);
            if accrued_cost.total_milli() > 0 {
                ui.label(
                    egui::RichText::new(format!("¥{cost_yuan:.2}"))
                        .size(10.5)
                        .color(OK_GREEN),
                );
            }
        });
    }
    ui.separator();
}

fn render_atomic_tasks_section(
    ui: &mut egui::Ui,
    view: &WorldView,
    name_map: &HashMap<TaskId, &str>,
    actions: &mut Vec<HudAction>,
) {
    ui.label(
        egui::RichText::new("工序执行清单")
            .strong()
            .size(11.0)
            .color(AMBER_BRIGHT),
    );
    if view.tasks.is_empty() {
        ui.label(egui::RichText::new("当前无待执行工序").color(TEXT_MUTED));
        return;
    }
    for t in &view.tasks {
        let title = name_map
            .get(&t.id)
            .map(|s| (*s).to_owned())
            .unwrap_or_else(|| format_task_kind(t));
        let (status_label, col, can_cancel) = task_status_style(t);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{} · {title}", t.id))
                    .size(11.0)
                    .color(TEXT_PRIMARY),
            );
            ui.colored_label(col, status_label);
            if can_cancel {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::danger_button(ui, "取消").clicked() {
                        actions.push(HudAction::CancelTask(t.id));
                    }
                });
            }
        });
    }
}

fn render_blocks_and_wait_section(
    ui: &mut egui::Ui,
    view: &WorldView,
    name_map: &HashMap<TaskId, &str>,
    actions: &mut Vec<HudAction>,
) {
    if !view.task_blocks.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("排队与阻塞诊断")
                .strong()
                .size(11.0)
                .color(WARN_YELLOW),
        );
        for blk in &view.task_blocks {
            let reason_str = format_task_block_reason(&blk.reason);
            let label = name_map
                .get(&blk.task_id)
                .map(|n| format!("{} {n}", blk.task_id))
                .unwrap_or_else(|| blk.task_id.to_string());
            ui.horizontal(|ui| {
                ui.colored_label(WARN_YELLOW, format!("· {label} -> {reason_str}"));
                if let TaskBlockReason::RoomCleanlinessTooLow { room_id, .. } = blk.reason
                    && theme::seg_button(ui, "派发消杀", true).clicked()
                {
                    actions.push(HudAction::EnqueueRoomSanitize(room_id));
                }
            });
        }
    }
    if !view.wait_queue.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("设备排队队列")
                .strong()
                .size(11.0)
                .color(INFO_BLUE),
        );
        for req in &view.wait_queue {
            ui.colored_label(
                WARN_YELLOW,
                format!(
                    "· {} 正在等待 {}（{}）",
                    req.worker_id, req.station_id, req.task_id
                ),
            );
        }
    }
}

pub(super) fn format_task_kind(t: &TaskRecord) -> String {
    match t.kind {
        TaskKind::ManualCheck { duration_ticks } => format!("人工检查 {duration_ticks}t"),
        TaskKind::AutonomousSelfCheck {
            setup_ticks,
            auto_ticks,
        } => format!("自检 {setup_ticks}+{auto_ticks}t"),
        TaskKind::SampleProcess {
            sample_id,
            load_ticks,
            auto_ticks,
            unload_ticks,
            reagent_cost,
            ref followup,
            ..
        } => {
            let pipe = if followup.is_some() { "→" } else { "" };
            if reagent_cost > 0 {
                format!(
                    "{sample_id}{pipe} {load_ticks}+{auto_ticks}+{unload_ticks}t · 试剂{reagent_cost}"
                )
            } else {
                format!("{sample_id}{pipe} {load_ticks}+{auto_ticks}+{unload_ticks}t")
            }
        }
    }
}

pub(super) fn task_status_style(t: &TaskRecord) -> (&'static str, egui::Color32, bool) {
    match t.status {
        TaskStatus::Pending => ("待办排队", TEXT_MUTED, true),
        TaskStatus::Suspended { .. } => ("已挂起", WARN_YELLOW, !t.cancel_requested),
        TaskStatus::InProgress {
            worker_id,
            ref co_workers,
            ..
        } => {
            if !co_workers.is_empty() {
                ("多人协同", WORK_EMERALD, true)
            } else if worker_id.0 > 1 {
                ("副手执行", W2_CORAL, true)
            } else {
                ("人工执行", WORK_EMERALD, true)
            }
        }
        TaskStatus::AutonomousRunning { .. } => ("自动运行", AUTO_CYAN, !t.cancel_requested),
        TaskStatus::HoldingForEndGate {
            station_id: Some(_),
            worker_id: None,
            ..
        } => ("等待业务放行", WARN_YELLOW, !t.cancel_requested),
        TaskStatus::HoldingForEndGate { .. } => ("终点保持", WARN_YELLOW, !t.cancel_requested),
        TaskStatus::AwaitingUnload { .. } => ("待卸载", AUTO_CYAN, !t.cancel_requested),
        TaskStatus::Cancelling { .. } => ("安全归位", WARN_YELLOW, false),
        TaskStatus::Completed { .. } => ("已完成", INFO_BLUE, false),
        TaskStatus::Cancelled { .. } => ("已取消", DANGER_RED, false),
        TaskStatus::Expired { .. } => ("已超时", DANGER_RED, false),
        TaskStatus::Skipped => ("已跳过", TEXT_MUTED, false),
    }
}

pub(super) fn format_task_block_reason(reason: &TaskBlockReason) -> String {
    match reason {
        TaskBlockReason::MissingReagent {
            required,
            reservable,
        } => format!("缺试剂：需 {required} / 可用 {reservable}"),
        TaskBlockReason::MissingTypedReagent {
            reagent_id,
            required,
            reservable,
        } => format!("缺{reagent_id}：需 {required} / 可用 {reservable}"),
        TaskBlockReason::DownstreamStationBusy { station_id } => {
            format!("下游 {station_id} 占用中，等待转料")
        }
        TaskBlockReason::StationOutputBlocked {
            station_id,
            blocking_sample,
        } => format!("{station_id} 输出位被 {blocking_sample} 占用"),
        TaskBlockReason::EquipmentFault { station_id } => format!("{station_id} 故障停机"),
        TaskBlockReason::EquipmentUnderRepair { station_id } => format!("{station_id} 正在维修"),
        TaskBlockReason::EquipmentWithoutSupply { station_id } => format!("{station_id} 缺少供给"),
        TaskBlockReason::StationBusy { station_id } => format!("{station_id} 设备运行中"),
        TaskBlockReason::SampleUnavailable { sample_id } => {
            format!("样本 {sample_id} 正在使用中")
        }
        TaskBlockReason::BeforeReleaseTick { release_tick } => {
            format!("计划释放时间 t={release_tick}")
        }
        TaskBlockReason::WaitingPrecedence {
            predecessor,
            kind,
            earliest_tick,
        } => match earliest_tick {
            Some(t) => format!("依赖 {predecessor} ({}) 至 t={t}", kind.short_code()),
            None => format!("等待前置 {predecessor} ({})", kind.short_code()),
        },
        TaskBlockReason::HoldingEndGate {
            predecessor,
            kind,
            earliest_tick,
        } => match earliest_tick {
            Some(t) => format!("终点保持 {predecessor} ({}) 至 t={t}", kind.short_code()),
            None => format!("终点保持等待 {predecessor} ({})", kind.short_code()),
        },
        TaskBlockReason::CredentialRequired { station_id } => format!("{station_id} 缺少有效授权"),
        TaskBlockReason::NoQualifiedWorker { required_skills } => {
            format!("无人具备资质 {required_skills}")
        }
        TaskBlockReason::WorkerAttentionExceeded {
            required_permille,
            available_permille,
        } => format!("注意力不足：需 {required_permille}‰ / 余 {available_permille}‰"),
        TaskBlockReason::WorkerOffShift { next_on_duty_tick } => match next_on_duty_tick {
            Some(t) => format!("在岗人数不足（休班等待至 t={t}）"),
            None => "在岗人数不足（无可用班次）".to_owned(),
        },
        TaskBlockReason::WorkerFatigued {
            worker_id,
            fatigue_permille,
            resume_threshold_permille,
        } => format!(
            "{worker_id} 疲劳休整中（{fatigue_permille}‰ > 恢复阈值 {resume_threshold_permille}‰）"
        ),
        TaskBlockReason::WaitingBatchFormation {
            station_id,
            ready_units,
            min_units,
            earliest_dispatch_tick,
            ..
        } => match earliest_dispatch_tick {
            Some(t) => format!("{station_id} 集批中 {ready_units}/{min_units}（最晚 t={t}）"),
            None => format!("{station_id} 集批中 {ready_units}/{min_units}"),
        },
        TaskBlockReason::MachineNeedsCip {
            station_id,
            last_family,
        } => format!("{station_id} 需先清洗 CIP（上一家族 {last_family}）"),
        TaskBlockReason::MachineNeedsChangeover {
            station_id,
            current_family,
            required_family,
        } => format!("{station_id} 需切换配方（{current_family} -> {required_family}）"),
        TaskBlockReason::RoomCleanlinessTooLow {
            room_id,
            current_permille,
            required_permille,
        } => format!("{room_id} 洁净度不足：{current_permille}‰ < {required_permille}‰（需消杀）"),
        TaskBlockReason::SampleThermallyCompromised {
            sample_id,
            exposure_ticks,
            max_exposure_ticks,
        } => format!("样本 {sample_id} 温敏失活（暴露 {exposure_ticks}/{max_exposure_ticks}t）"),
        TaskBlockReason::OperationVersionRequired { station_id } => {
            format!("{station_id} 需要带版本的操作和指定参与人")
        }
        TaskBlockReason::Unreachable => "目标交互位不可达".to_owned(),
    }
}
