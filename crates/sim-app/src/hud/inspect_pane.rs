use super::HudAction;
use super::widgets::draw_panel_fillable_bar;
use crate::art::{draw_researcher_portrait, draw_station_portrait};
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, INFO_BLUE, OK_GREEN, TEXT_MUTED, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::SelectedTarget;
use eframe::egui::{self, Sense, Vec2};
use sim_core::{StationId, WorkerId, WorldView};

pub(super) fn render_inspect_pane_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: SelectedTarget,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
) {
    match selected {
        SelectedTarget::Station(sid) => render_station_inspect(ui, view, sid, subtick_alpha),
        SelectedTarget::Worker(wid) => render_worker_inspect(ui, view, wid, subtick_alpha),
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("快选:").size(10.5).color(TEXT_MUTED));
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

fn render_station_inspect(ui: &mut egui::Ui, view: &WorldView, sid: StationId, subtick_alpha: f32) {
    let st = view
        .stations
        .iter()
        .find(|s| s.id == sid)
        .unwrap_or(&view.station);
    ui.horizontal(|ui| {
        let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
        draw_station_portrait(
            &ui.painter_at(icon_r),
            icon_r,
            st.autonomous.is_some(),
            st.occupied_by.is_some(),
        );
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(format!("{} ({})", st.name, st.id))
                    .strong()
                    .size(13.5)
                    .color(AMBER_BRIGHT),
            );
            ui.label(
                egui::RichText::new(format!(
                    "占地 ({},{}) · 操作位 ({},{}) · 人工 {}t / 自检 {}+{}t",
                    st.footprint_pos.x,
                    st.footprint_pos.y,
                    st.interaction_pos.x,
                    st.interaction_pos.y,
                    st.default_check_duration_ticks,
                    st.default_auto_setup_ticks,
                    st.default_auto_run_ticks,
                ))
                .size(10.5)
                .color(TEXT_MUTED),
            );
        });
    });
    ui.add_space(5.0_f32);
    render_station_status_body(ui, view, st, subtick_alpha);
}

fn render_station_status_body(
    ui: &mut egui::Ui,
    view: &WorldView,
    st: &sim_core::StationView,
    subtick_alpha: f32,
) {
    if let Some(auto) = &st.autonomous {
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
                "自主运行中 {} · 人员已释放，剩余 {}t",
                auto.task_id, auto.ticks_remaining
            ),
        );
        draw_panel_fillable_bar(
            ui,
            ratio,
            AUTO_CYAN,
            &format!(
                "自主推进 {}/{} ticks",
                auto.ticks_spent, auto.total_auto_ticks
            ),
        );
    } else if let Some(out_smp) = st.output_sample {
        ui.colored_label(
            WARN_YELLOW,
            format!("输出位滞留 {out_smp} · 设备锁定等待卸载/转移后释放"),
        );
    } else if let Some(occ) = st.occupied_by {
        let holder = view.workers.iter().find(|w| w.id == occ.worker_id);
        if let Some(w) = holder
            && w.busy
            && !w.moving
            && w.total_duration > 0
        {
            let ratio = ((w.ticks_spent as f32
                + if view.paused { 0.0_f32 } else { subtick_alpha })
                / w.total_duration as f32)
                .clamp(0.0_f32, 1.0_f32);
            ui.colored_label(
                WORK_EMERALD,
                format!(
                    "人工操作占用 · {} 执行 {}（余 {}t）",
                    occ.worker_id, occ.job_id, w.ticks_remaining
                ),
            );
            draw_panel_fillable_bar(
                ui,
                ratio,
                WORK_EMERALD,
                &format!("人工工时 {}/{} ticks", w.ticks_spent, w.total_duration),
            );
        } else {
            ui.colored_label(
                WARN_YELLOW,
                format!(
                    "在途预约占用 (1/1) · {} / {} 正在前往操作位",
                    occ.worker_id, occ.job_id
                ),
            );
        }
    } else {
        ui.colored_label(OK_GREEN, "设备状态: 空闲 (0/1) · 可接受人工或自动指令");
    }
}

fn render_worker_inspect(ui: &mut egui::Ui, view: &WorldView, wid: WorkerId, subtick_alpha: f32) {
    let Some(w) = view.workers.iter().find(|w| w.id == wid) else {
        return;
    };
    ui.horizontal(|ui| {
        let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(36.0_f32), Sense::hover());
        draw_researcher_portrait(&ui.painter_at(icon_r), icon_r, w.id, w.busy && !w.moving);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(format!("{} ({})", w.name, w.id))
                    .strong()
                    .size(13.5)
                    .color(AMBER_BRIGHT),
            );
            ui.label(
                egui::RichText::new(format!(
                    "网格位置: ({}, {}) · {} · 点击头像可切回设备",
                    w.pos.x,
                    w.pos.y,
                    w.cur_toil_kind.as_deref().unwrap_or("待命状态")
                ))
                .size(10.5)
                .color(TEXT_MUTED),
            );
        });
    });
    ui.add_space(6.0_f32);
    if let Some(jid) = w.active_job_id {
        if w.moving {
            ui.colored_label(
                INFO_BLUE,
                format!(
                    "状态: 沿规划路径前往操作位 ({}) · 剩余 {} 格（随后作业 {}t）",
                    jid,
                    w.path_remaining.len(),
                    w.ticks_remaining
                ),
            );
        } else {
            let ratio = if w.total_duration > 0 {
                ((w.ticks_spent as f32 + if view.paused { 0.0_f32 } else { subtick_alpha })
                    / w.total_duration as f32)
                    .clamp(0.0_f32, 1.0_f32)
            } else {
                0.0_f32
            };
            ui.colored_label(
                WORK_EMERALD,
                format!(
                    "状态: 在位操作 ({}) · 进度 {}/{} ticks（余 {}t）",
                    jid, w.ticks_spent, w.total_duration, w.ticks_remaining
                ),
            );
            draw_panel_fillable_bar(
                ui,
                ratio,
                WORK_EMERALD,
                &format!("操作进度 {}/{}", w.ticks_spent, w.total_duration),
            );
        }
    } else if view.wait_queue.iter().any(|r| r.worker_id == w.id) {
        ui.colored_label(WARN_YELLOW, "状态: 等候设备释放中（FIFO 请求排队）");
    } else if !w.on_duty {
        ui.colored_label(
            WARN_YELLOW,
            "状态: 休班待命（当前处于非执勤时段，不接新派工）",
        );
    } else {
        ui.colored_label(TEXT_MUTED, "状态: 空闲（已释放，随时可接下一件工作）");
    }
}
