use super::HudAction;
use super::widgets::draw_panel_fillable_bar;
use crate::art::{
    StationPortraitStatus, draw_researcher_portrait, draw_station_portrait_status,
    fatigue_bar_color,
};
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, INFO_BLUE, OK_GREEN, TEXT_MUTED, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::SelectedTarget;
use eframe::egui::{self, Sense, Vec2};
use sim_core::{
    BatchProcessMode, FatigueStage, MachineState, PhysicalAction, SkillMask, StationId,
    StationView, TaskStatus, WorkerId, WorkerView, WorldView,
};

pub(super) fn render_inspect_pane_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: SelectedTarget,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    match selected {
        SelectedTarget::Station(sid) => {
            render_station_inspect(ui, view, sid, subtick_alpha, actions);
        }
        SelectedTarget::Worker(wid) => render_worker_inspect(ui, view, wid, subtick_alpha, actions),
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0_f32;
            ui.label(egui::RichText::new("切换:").size(10.5).color(TEXT_MUTED));
            for st in &view.stations {
                if theme::seg_button(
                    ui,
                    &format!("{}", st.id),
                    selected == SelectedTarget::Station(st.id),
                )
                .clicked()
                {
                    actions.push(HudAction::SelectTarget(SelectedTarget::Station(st.id)));
                }
            }
            ui.separator();
            for w in &view.workers {
                if theme::seg_button(
                    ui,
                    &format!("{}", w.id),
                    selected == SelectedTarget::Worker(w.id),
                )
                .clicked()
                {
                    actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
                }
            }
        });
    });
}

fn render_station_inspect(
    ui: &mut egui::Ui,
    view: &WorldView,
    sid: StationId,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    let st = view
        .stations
        .iter()
        .find(|s| s.id == sid)
        .unwrap_or(&view.station);
    super::physical_status::station(ui, view, st);
    let batch_tag = match st.batch_spec.mode {
        BatchProcessMode::Single => "单工位",
        BatchProcessMode::ParallelBatch => "并行批设备",
        BatchProcessMode::SerialBatch { .. } => "串行批设备",
    };
    let clean_tag = match &st.machine_state {
        MachineState::CleanReady if st.is_busy => "洁净".to_owned(),
        MachineState::CleanReady => "洁净待机".to_owned(),
        MachineState::Configured {
            cycles_used,
            max_cycles,
            ..
        } => format!("已配制 {cycles_used}/{max_cycles}轮"),
        MachineState::DirtyNeedsCip { cycles_used, .. } => format!("待CIP清洗 ({cycles_used}轮)"),
    };
    ui.horizontal(|ui| {
        let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
        let p_status = if st.service.job.is_some() {
            StationPortraitStatus::UnderRepair
        } else if st.service.fault {
            StationPortraitStatus::Fault
        } else if st.supply_interrupted {
            StationPortraitStatus::SupplyInterrupted
        } else if st.process.is_some() || st.autonomous.is_some() || st.active_batch.is_some() {
            StationPortraitStatus::AutoRunning
        } else if st.occupied_by.is_some() {
            StationPortraitStatus::Occupied
        } else {
            StationPortraitStatus::Idle
        };
        draw_station_portrait_status(&ui.painter_at(icon_r), icon_r, st.archetype, p_status);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} ({}) · {}",
                    st.name,
                    st.id,
                    st.archetype.label_cn()
                ))
                .strong()
                .size(13.5)
                .color(AMBER_BRIGHT),
            );
            let ports = st
                .all_interaction_spots()
                .iter()
                .map(|p| format!("({},{})", p.x, p.y))
                .collect::<Vec<_>>()
                .join("/");
            ui.label(
                egui::RichText::new(format!(
                    "{batch_tag} · {clean_tag} · {}×{} · 端口 {ports}",
                    st.footprint_size.width, st.footprint_size.height
                ))
                .size(10.5)
                .color(TEXT_MUTED),
            );
            if let Some(rm) = view
                .rooms
                .iter()
                .find(|r| r.cells.contains(&st.footprint_pos))
            {
                ui.horizontal(|ui| {
                    let pct = f32::from(rm.cleanliness_permille) * 0.1_f32;
                    let req = f32::from(rm.min_cleanliness_permille) * 0.1_f32;
                    let dirty = rm.min_cleanliness_permille > 0
                        && rm.cleanliness_permille < rm.min_cleanliness_permille;
                    ui.colored_label(
                        if dirty { WARN_YELLOW } else { INFO_BLUE },
                        format!("{} {} · 洁净 {pct:.1}%/{req:.0}%", rm.id, rm.name),
                    );
                    if dirty && theme::seg_button(ui, "消杀", true).clicked() {
                        if view.has_workflow {
                            actions.push(HudAction::EnqueueRoomSanitize(rm.id));
                        } else {
                            actions.push(HudAction::SubmitPhysicalAction(
                                PhysicalAction::SanitizeRoom {
                                    worker_id: view.worker.id,
                                    room_id: rm.id,
                                    duration_ticks: 3,
                                },
                            ));
                        }
                    }
                });
            }
        });
    });
    ui.add_space(5.0_f32);
    render_station_status_body(ui, view, st, subtick_alpha, actions);
    super::physical_controls::render_station_physical_controls(ui, view, st, actions);
}

fn render_station_status_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    st: &StationView,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    let claimants: Vec<_> = view
        .reservations
        .iter()
        .filter(|r| r.station_id == st.id)
        .collect();
    if let Some(run) = &st.process {
        let stage = match run.stage {
            sim_core::ProcessStage::Loaded => "已装入 · 待启动",
            sim_core::ProcessStage::Running if st.service.job.is_some() => "维修中 · 进度已保留",
            sim_core::ProcessStage::Running if st.service.fault => "故障停机 · 等待维修",
            sim_core::ProcessStage::Running => "自主运行",
            sim_core::ProcessStage::CompletedInChamber => "已完成 · 腔内待取",
        };
        ui.colored_label(AUTO_CYAN, format!("{} · {stage}", run.id));
        let total = run.mode.auto_ticks;
        let spent = total.saturating_sub(run.ticks_remaining);
        draw_panel_fillable_bar(
            ui,
            spent as f32 / total.max(1) as f32,
            AUTO_CYAN,
            &format!("{spent}/{total} 拍"),
        );
    } else if let Some(auto) = &st.autonomous {
        let alpha_add = if view.paused || view.now_tick <= auto.auto_start_tick {
            0.0_f32
        } else {
            subtick_alpha
        };
        let ratio = ((auto.ticks_spent as f32 + alpha_add) / auto.total_auto_ticks.max(1) as f32)
            .clamp(0.0_f32, 1.0_f32);
        ui.colored_label(
            AUTO_CYAN,
            format!(
                "设备自主运行 {} · 人员已释放（余 {} ticks）",
                auto.task_id, auto.ticks_remaining
            ),
        );
        draw_panel_fillable_bar(
            ui,
            ratio,
            AUTO_CYAN,
            &format!("自动阶段 {}/{}", auto.ticks_spent, auto.total_auto_ticks),
        );
    } else if let Some(batch) = &st.active_batch {
        let spent = batch.total_auto_ticks.saturating_sub(batch.ticks_remaining);
        let ratio = (spent as f32 / batch.total_auto_ticks.max(1) as f32).clamp(0.0_f32, 1.0_f32);
        ui.colored_label(
            AUTO_CYAN,
            format!(
                "批运行中（{} 个任务成员 · 余 {} ticks）",
                batch.members.len(),
                batch.ticks_remaining
            ),
        );
        draw_panel_fillable_bar(
            ui,
            ratio,
            AUTO_CYAN,
            &format!("批处理进度 {spent}/{}", batch.total_auto_ticks),
        );
    } else if let Some(out_smp) = st.output_sample {
        ui.colored_label(
            WARN_YELLOW,
            format!("输出位暂存 {out_smp} · 等待研究人员卸载归位"),
        );
    } else if claimants.len() > 1 {
        let names = claimants
            .iter()
            .map(|r| r.claimant.to_string())
            .collect::<Vec<_>>()
            .join("+");
        let task_str = claimants[0]
            .task_id
            .map(|t| t.to_string())
            .unwrap_or_default();
        ui.colored_label(
            WORK_EMERALD,
            format!(
                "多人协同作业中 · {names} ({}/{}) · {task_str}",
                claimants.len(),
                claimants[0].max_claimants
            ),
        );
        if let Some(tid) = claimants[0].task_id
            && task_is_cancellable(view, tid)
            && theme::danger_button(ui, "取消协同任务").clicked()
        {
            actions.push(HudAction::CancelTask(tid));
        }
    } else if let Some(occ) = st.occupied_by {
        render_single_occupied_station(ui, view, occ.worker_id, occ.job_id, subtick_alpha, actions);
    } else {
        ui.colored_label(OK_GREEN, "设备空闲 · 可接受排程任务或人工检查");
    }
}

fn render_single_occupied_station(
    ui: &mut egui::Ui,
    view: &WorldView,
    wid: WorkerId,
    jid: sim_core::JobId,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    let holder = view.workers.iter().find(|w| w.id == wid);
    let active_tid = view.tasks.iter().find_map(|t| match t.status {
        TaskStatus::InProgress { job_id, .. } if job_id == jid => Some(t.id),
        _ => None,
    });
    if let Some(w) = holder
        && w.busy
        && !w.moving
        && w.total_duration > 0
    {
        let ratio = ((w.ticks_spent as f32 + if view.paused { 0.0_f32 } else { subtick_alpha })
            / w.total_duration as f32)
            .clamp(0.0_f32, 1.0_f32);
        ui.horizontal(|ui| {
            ui.colored_label(
                WORK_EMERALD,
                format!(
                    "人工操作中 · {} 执行 {}（余 {}t）",
                    w.name, jid, w.ticks_remaining
                ),
            );
            if let Some(tid) = active_tid
                && task_is_cancellable(view, tid)
                && theme::danger_button(ui, "取消").clicked()
            {
                actions.push(HudAction::CancelTask(tid));
            }
        });
        draw_panel_fillable_bar(
            ui,
            ratio,
            WORK_EMERALD,
            &format!("操作进度 {}/{}", w.ticks_spent, w.total_duration),
        );
    } else {
        ui.colored_label(WARN_YELLOW, format!("在途预约中 · {wid} 正在前往设备"));
    }
}

fn render_worker_inspect(
    ui: &mut egui::Ui,
    view: &WorldView,
    wid: WorkerId,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    let Some(w) = view.workers.iter().find(|w| w.id == wid) else {
        return;
    };
    super::physical_status::worker(ui, w, view.now_tick);
    let shift_txt = match &w.shift {
        Some(_) if w.on_duty => "当班执勤",
        Some(_) => "休班时段",
        None => "全天候执勤",
    };
    let skills_txt = format_skills_cn(w.skills);
    ui.horizontal(|ui| {
        let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
        draw_researcher_portrait(
            &ui.painter_at(icon_r),
            icon_r,
            w.id,
            w.role,
            w.busy && !w.moving,
        );
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} ({}) · {} · {shift_txt}",
                    w.name,
                    w.id,
                    w.role.label_cn()
                ))
                .strong()
                .size(13.0)
                .color(AMBER_BRIGHT),
            );
            ui.label(
                egui::RichText::new(format!(
                    "位置 ({},{}) · 防护:{} · 资质:{skills_txt} · 注意力 {}‰",
                    w.pos.x,
                    w.pos.y,
                    w.gown.label_cn(),
                    w.active_attention_permille
                ))
                .size(10.5)
                .color(TEXT_MUTED),
            );
        });
    });
    if w.has_ergonomics {
        let ratio = (f32::from(w.fatigue_permille) / 1000.0_f32).clamp(0.0_f32, 1.0_f32);
        let stage = FatigueStage::from_permille(w.fatigue_permille, 750);
        let bar_col = fatigue_bar_color(w);
        let rest_tag = if w.recovering_fatigue {
            " · 休整恢复中"
        } else {
            ""
        };
        draw_panel_fillable_bar(
            ui,
            ratio,
            bar_col,
            &format!(
                "疲劳度 {:.1}% · {}{rest_tag}",
                f32::from(w.fatigue_permille) * 0.1_f32,
                stage.label_cn()
            ),
        );
    }
    ui.add_space(5.0_f32);
    render_worker_activity_body(ui, view, w, subtick_alpha, actions);
    super::physical_controls::render_worker_physical_controls(ui, view, w, actions);
}

fn render_worker_activity_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    w: &WorkerView,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    if let Some(jid) = w.active_job_id {
        let active_tid = view.tasks.iter().find_map(|t| match &t.status {
            TaskStatus::InProgress {
                worker_id,
                co_workers,
                ..
            } if *worker_id == w.id || co_workers.iter().any(|(cw, _)| *cw == w.id) => Some(t.id),
            _ => None,
        });
        if w.moving {
            ui.horizontal(|ui| {
                ui.colored_label(
                    INFO_BLUE,
                    format!(
                        "移动前往工位 ({jid}) · 剩余 {} 格（随后作业 {}t）",
                        w.path_remaining.len(),
                        w.ticks_remaining
                    ),
                );
                if let Some(tid) = active_tid
                    && task_is_cancellable(view, tid)
                    && theme::danger_button(ui, "取消").clicked()
                {
                    actions.push(HudAction::CancelTask(tid));
                }
            });
        } else {
            let ratio = if w.total_duration > 0 {
                ((w.ticks_spent as f32 + if view.paused { 0.0_f32 } else { subtick_alpha })
                    / w.total_duration as f32)
                    .clamp(0.0_f32, 1.0_f32)
            } else {
                0.0_f32
            };
            ui.horizontal(|ui| {
                ui.colored_label(
                    WORK_EMERALD,
                    format!(
                        "在位操作 ({jid}) · 进度 {}/{}（余 {}t）",
                        w.ticks_spent, w.total_duration, w.ticks_remaining
                    ),
                );
                if let Some(tid) = active_tid
                    && task_is_cancellable(view, tid)
                    && theme::danger_button(ui, "取消").clicked()
                {
                    actions.push(HudAction::CancelTask(tid));
                }
            });
            draw_panel_fillable_bar(
                ui,
                ratio,
                WORK_EMERALD,
                &format!("工时进度 {}/{}", w.ticks_spent, w.total_duration),
            );
        }
    } else if w.recovering_fatigue {
        ui.colored_label(
            WARN_YELLOW,
            format!(
                "状态: 前往休息区/休整恢复中（当前疲劳 {:.1}%，降至恢复阈值后自动复工）",
                f32::from(w.fatigue_permille) * 0.1_f32
            ),
        );
    } else if view.wait_queue.iter().any(|r| r.worker_id == w.id) {
        ui.colored_label(WARN_YELLOW, "状态: 排队等待设备释放");
    } else if !w.on_duty {
        ui.colored_label(
            WARN_YELLOW,
            "状态: 休班时段待命（下一当班时段自动恢复接单）",
        );
    } else {
        ui.colored_label(TEXT_MUTED, "状态: 空闲待命（随时可接下一件工序）");
    }
}

fn task_is_cancellable(view: &WorldView, tid: sim_core::TaskId) -> bool {
    view.tasks.iter().find(|t| t.id == tid).is_some_and(|t| {
        !t.cancel_requested
            && !matches!(
                t.status,
                TaskStatus::Cancelling { .. }
                    | TaskStatus::Completed { .. }
                    | TaskStatus::Cancelled { .. }
                    | TaskStatus::Expired { .. }
                    | TaskStatus::Skipped
            )
    })
}

fn format_skills_cn(mask: SkillMask) -> String {
    if mask == SkillMask::ALL {
        return "全能".to_owned();
    }
    let mut parts = Vec::new();
    for (flag, name) in [
        (SkillMask::UPSTREAM, "上游"),
        (SkillMask::PURIFICATION, "纯化"),
        (SkillMask::ANALYTICAL, "分析"),
        (SkillMask::DOCUMENTATION, "文档"),
        (SkillMask::ENGINEERING, "工程"),
    ] {
        if mask.satisfies(flag) {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        "通用".to_owned()
    } else {
        parts.join("/")
    }
}
