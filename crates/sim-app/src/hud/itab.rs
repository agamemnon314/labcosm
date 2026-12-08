use super::{HudAction, InspectTab};
use crate::theme::{
    self, AMBER, AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, OK_GREEN, TEXT_MUTED,
    TEXT_PRIMARY, W2_CORAL, WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui;
use sim_core::{SampleLocation, TaskBlockReason, TaskKind, TaskRecord, TaskStatus, WorldView};

pub(super) fn render_itab_contents(
    ui: &mut egui::Ui,
    tab: InspectTab,
    view: &WorldView,
    actions: &mut Vec<HudAction>,
) {
    match tab {
        InspectTab::Bills => render_bills_tab(ui, view, actions),
        InspectTab::History => render_history_tab(ui, view),
        InspectTab::Logs => render_logs_tab(ui, view),
    }
}

fn format_task_kind(t: &TaskRecord) -> String {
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

fn task_status_style(t: &TaskRecord) -> (&'static str, egui::Color32, bool) {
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
                ("W2执行中", W2_CORAL, true)
            } else {
                ("人工执行", WORK_EMERALD, true)
            }
        }
        TaskStatus::AutonomousRunning { .. } => ("自动运行", AUTO_CYAN, !t.cancel_requested),
        TaskStatus::HoldingForEndGate { .. } => ("终点保持", WARN_YELLOW, !t.cancel_requested),
        TaskStatus::AwaitingUnload { .. } => ("待卸载", AUTO_CYAN, !t.cancel_requested),
        TaskStatus::Cancelling { .. } => ("安全归位", WARN_YELLOW, false),
        TaskStatus::Completed { .. } => ("已完成", INFO_BLUE, false),
        TaskStatus::Cancelled { .. } => ("已取消", DANGER_RED, false),
        TaskStatus::Expired { .. } => ("已超时", DANGER_RED, false),
        TaskStatus::Skipped => ("已跳过", TEXT_MUTED, false),
    }
}

fn render_bills_tab(ui: &mut egui::Ui, view: &WorldView, actions: &mut Vec<HudAction>) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("生产任务单 / Bills & 预约等待")
                .strong()
                .size(12.0)
                .color(AMBER_BRIGHT),
        );
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("itab_bills_scroll")
        .show(ui, |ui| {
            if view.tasks.is_empty() {
                ui.label(egui::RichText::new("当前无任务单").color(TEXT_MUTED));
            } else {
                for t in &view.tasks {
                    let kind_label = format_task_kind(t);
                    let (status_label, col, can_cancel) = task_status_style(t);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} · {kind_label}", t.id))
                                .monospace()
                                .size(11.0),
                        );
                        ui.colored_label(col, status_label);
                        if can_cancel {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::danger_button(ui, "取消").clicked() {
                                        actions.push(HudAction::CancelTask(t.id));
                                    }
                                },
                            );
                        }
                    });
                }
            }
            render_bills_extras(ui, view);
        });
}

fn render_bills_extras(ui: &mut egui::Ui, view: &WorldView) {
    if !view.task_blocks.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("阻塞原因 / Backpressure & Shortage")
                .strong()
                .size(11.0)
                .color(DANGER_RED),
        );
        for blk in &view.task_blocks {
            let reason_str = format_task_block_reason(&blk.reason);
            ui.colored_label(WARN_YELLOW, format!("· {} -> {reason_str}", blk.task_id));
        }
    }
    if !view.samples.is_empty() {
        ui.separator();
        ui.label(
            egui::RichText::new("物理样本唯一去向 (ThingOwner)")
                .strong()
                .size(11.0)
                .color(AUTO_CYAN),
        );
        for s in &view.samples {
            let loc_str = match s.location {
                SampleLocation::StorageSlot { slot_id } => format!("在架 {slot_id}"),
                SampleLocation::CarriedBy { worker_id } => format!("携行中 {worker_id}"),
                SampleLocation::InsideStation { station_id } => format!("机内 {station_id}"),
                SampleLocation::StationOutput { station_id } => format!("待取输出 {station_id}"),
            };
            ui.label(
                egui::RichText::new(format!("· {} {} -> {loc_str}", s.id, s.name))
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
        }
    }
    if let Some(r) = &view.reagent {
        ui.separator();
        ui.colored_label(
            OK_GREEN,
            format!(
                "试剂守恒 {} · 收{}=库{}+在途{}+耗{} (已约{})",
                r.name,
                r.total_received,
                r.in_stock,
                r.carried_unconsumed,
                r.total_consumed,
                r.reserved_in_stock
            ),
        );
    }
    render_bills_extras_tail(ui, view);
}

fn format_task_block_reason(reason: &TaskBlockReason) -> String {
    match reason {
        TaskBlockReason::MissingReagent {
            required,
            reservable,
        } => format!("缺料：需 {required} / 可约 {reservable}"),
        TaskBlockReason::MissingTypedReagent {
            reagent_id,
            required,
            reservable,
        } => format!("缺{reagent_id}：需 {required} / 可约 {reservable}"),
        TaskBlockReason::DownstreamStationBusy { station_id } => {
            format!("下游 {station_id} 忙占用，等待转移")
        }
        TaskBlockReason::StationOutputBlocked {
            station_id,
            blocking_sample,
        } => format!("{station_id} 输出位被 {blocking_sample} 滞留阻塞"),
        TaskBlockReason::StationBusy { station_id } => format!("{station_id} 正在执行中"),
        TaskBlockReason::SampleUnavailable { sample_id } => {
            format!("样本 {sample_id} 尚在占用或移动中")
        }
        TaskBlockReason::BeforeReleaseTick { release_tick } => {
            format!("未到释放时间 t={release_tick}")
        }
        TaskBlockReason::WaitingPrecedence {
            predecessor,
            kind,
            earliest_tick,
        } => match earliest_tick {
            Some(t) => format!("等待前置 {predecessor} ({}) 至 t={t}", kind.short_code()),
            None => format!("等待前置 {predecessor} ({})", kind.short_code()),
        },
        TaskBlockReason::HoldingEndGate {
            predecessor,
            kind,
            earliest_tick,
        } => match earliest_tick {
            Some(t) => format!(
                "终点保持等待 {predecessor} ({}) 至 t={t}",
                kind.short_code()
            ),
            None => format!("终点保持等待 {predecessor} ({})", kind.short_code()),
        },
        TaskBlockReason::NoQualifiedWorker { required_skills } => {
            format!("无人具备资质 {required_skills}")
        }
        TaskBlockReason::WorkerAttentionExceeded {
            required_permille,
            available_permille,
        } => {
            format!("注意力配额不足：需 {required_permille}‰ / 余 {available_permille}‰")
        }
        TaskBlockReason::WorkerOffShift { next_on_duty_tick } => match next_on_duty_tick {
            Some(t) => format!("在岗人数不足（休班等待至 t={t}）"),
            None => "在岗人数不足（相关人员无在岗班次）".to_owned(),
        },
        TaskBlockReason::WaitingBatchFormation {
            station_id,
            ready_units,
            min_units,
            earliest_dispatch_tick,
            ..
        } => match earliest_dispatch_tick {
            Some(t) => format!("{station_id} 等批中 {ready_units}/{min_units}（超时于 t={t}）"),
            None => format!("{station_id} 等批中 {ready_units}/{min_units}"),
        },
        TaskBlockReason::MachineNeedsCip {
            station_id,
            last_family,
        } => format!("{station_id} 需先执行 CIP（上一家族 {last_family}）"),
        TaskBlockReason::MachineNeedsChangeover {
            station_id,
            current_family,
            required_family,
        } => format!("{station_id} 家族切换阻塞（{current_family} != {required_family}）"),
        TaskBlockReason::Unreachable => "目标交互格不可达".to_owned(),
    }
}

fn render_bills_extras_tail(ui: &mut egui::Ui, view: &WorldView) {
    if !view.wait_queue.is_empty() {
        ui.separator();
        for req in &view.wait_queue {
            ui.colored_label(
                WARN_YELLOW,
                format!(
                    "等候 FIFO: {} · {} 申请 {}",
                    req.id, req.worker_id, req.task_id
                ),
            );
        }
    }
    super::task_graph_ui::render_task_graph_summary(ui, view);
}

fn render_history_tab(ui: &mut egui::Ui, view: &WorldView) {
    ui.label(
        egui::RichText::new("完成与取消历史")
            .strong()
            .size(12.0)
            .color(AMBER_BRIGHT),
    );
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("itab_hist_scroll")
        .show(ui, |ui| {
            if view.completions.is_empty() && view.cancellations.is_empty() {
                ui.label(egui::RichText::new("尚无完工或取消记录").color(TEXT_MUTED));
                return;
            }
            for rec in view.completions.iter().rev() {
                let auto_part = if rec.auto_ticks > 0 {
                    format!("+自{}", rec.auto_ticks)
                } else {
                    String::new()
                };
                ui.label(
                    egui::RichText::new(format!(
                        "[完工] {} ({}) · 步{}+人{}{auto_part} · t=[{}, {})",
                        rec.job_id,
                        rec.worker_id,
                        rec.walk_ticks,
                        rec.duration_ticks,
                        rec.start_tick,
                        rec.completed_tick
                    ))
                    .monospace()
                    .size(11.0)
                    .color(OK_GREEN),
                );
            }
            for cre in view.cancellations.iter().rev() {
                let id_str = cre
                    .task_id
                    .map(|t| t.to_string())
                    .or_else(|| cre.job_id.map(|j| j.to_string()))
                    .unwrap_or_else(|| "-".to_owned());
                ui.colored_label(
                    WARN_YELLOW,
                    format!("[取消] {id_str} 于 t={} 取消释放", cre.cancelled_tick),
                );
            }
        });
}

fn render_logs_tab(ui: &mut egui::Ui, view: &WorldView) {
    ui.label(
        egui::RichText::new("内核确定性事件日志")
            .strong()
            .size(12.0)
            .color(AMBER_BRIGHT),
    );
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("itab_logs_scroll")
        .show(ui, |ui| {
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
