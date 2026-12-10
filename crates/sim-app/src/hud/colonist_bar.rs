use super::HudAction;
use super::widgets::track_rect;
use crate::art::{
    StationPortraitStatus, draw_researcher_portrait, draw_selection_brackets,
    draw_station_portrait_status, fatigue_bar_color,
};
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, GIZMO_BG, GIZMO_HOVER, INFO_BLUE, NAMEPLATE_BG, OK_GREEN,
    SLATE_BORDER, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::SelectedTarget;
use eframe::egui::{self, Color32, FontId, Margin, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{MachineState, ShiftSchedule, StationView, WorkerView, WorldView};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_colonist_bar(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    view: &WorldView,
    selected: SelectedTarget,
    now_secs: f64,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let wide = screen.width() >= 1180.0;
    let offset = if wide {
        Vec2::new(38.0, 10.0)
    } else {
        Vec2::new(0.0, 48.0)
    };
    let max_width = (screen.width() - if wide { 790.0 } else { 40.0 }).max(100.0);
    let colonist_area = egui::Area::new(egui::Id::new("hud_colonist_bar"))
        .anchor(egui::Align2::CENTER_TOP, offset)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(15, 20, 26, 214))
                .stroke(Stroke::new(1.0_f32, SLATE_BORDER))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::symmetric(8.0_f32, 5.0_f32))
                .show(ui, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("crew_equipment_roster")
                        .max_width(max_width)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for w in &view.workers {
                                    draw_worker_card(ui, view, w, selected, now_secs, actions);
                                }
                                ui.separator();
                                for station in &view.stations {
                                    draw_station_card(ui, station, selected, now_secs, actions);
                                }
                            });
                        });
                });
        });
    track_rect(
        screen,
        pointer,
        colonist_area.response.rect,
        pointer_over_hud,
    );
}

fn draw_worker_card(
    ui: &mut egui::Ui,
    view: &WorldView,
    w: &WorkerView,
    selected: SelectedTarget,
    now_secs: f64,
    actions: &mut Vec<HudAction>,
) {
    let is_sel = selected == SelectedTarget::Worker(w.id);
    let is_waiting = view.wait_queue.iter().any(|r| r.worker_id == w.id);
    let (card_rect, resp) = ui.allocate_exact_size(Vec2::new(78.0_f32, 86.0_f32), Sense::click());
    let painter = ui.painter_at(card_rect);
    let bg = if is_sel {
        Color32::from_rgb(42, 52, 66)
    } else if resp.hovered() {
        GIZMO_HOVER
    } else {
        GIZMO_BG
    };
    painter.rect_filled(card_rect, Rounding::same(2.0), bg);

    if let Some(shift) = &w.shift {
        draw_mini_shift_strip(&painter, card_rect, shift, view.now_tick.0);
    }

    let portrait_rect = Rect::from_min_max(
        card_rect.left_top() + Vec2::new(9.0_f32, 7.0_f32),
        Pos2::new(card_rect.right() - 9.0_f32, card_rect.bottom() - 29.0_f32),
    );
    draw_researcher_portrait(&painter, portrait_rect, w.id, w.role, w.busy && !w.moving);

    let (sub_txt, dot_col) = if w.gowning_ticks_left > 0 {
        ("更衣中", AUTO_CYAN)
    } else if w.recovering_fatigue {
        ("休整中", WARN_YELLOW)
    } else if w.moving {
        ("移动中", INFO_BLUE)
    } else if w.busy {
        ("操作中", WORK_EMERALD)
    } else if !w.on_duty {
        ("休班", Color32::from_rgb(180, 132, 74))
    } else if is_waiting {
        ("等候", WARN_YELLOW)
    } else {
        ("空闲", Color32::from_rgb(138, 152, 168))
    };
    painter.circle_filled(
        Pos2::new(card_rect.right() - 7.0_f32, card_rect.top() + 9.0_f32),
        3.5_f32,
        dot_col,
    );

    draw_worker_card_ergo_overlays(&painter, card_rect, w, view.now_tick);

    let name_band = Rect::from_min_max(
        Pos2::new(card_rect.left() + 1.0_f32, card_rect.bottom() - 28.0_f32),
        Pos2::new(card_rect.right() - 1.0_f32, card_rect.bottom() - 1.0_f32),
    );
    painter.rect_filled(name_band, 0.0, NAMEPLATE_BG);
    painter.text(
        Pos2::new(name_band.center().x, name_band.top() + 2.5_f32),
        egui::Align2::CENTER_TOP,
        &w.name,
        FontId::proportional(9.5),
        TEXT_PRIMARY,
    );
    painter.text(
        Pos2::new(name_band.center().x, name_band.bottom() - 2.5_f32),
        egui::Align2::CENTER_BOTTOM,
        sub_txt,
        FontId::proportional(8.5),
        dot_col,
    );

    painter.rect_stroke(
        card_rect,
        Rounding::same(2.0),
        Stroke::new(
            if is_sel { 1.6_f32 } else { 1.0_f32 },
            if is_sel { AMBER_BRIGHT } else { SLATE_BORDER },
        ),
    );
    if is_sel {
        draw_selection_brackets(
            &painter,
            card_rect.shrink(3.0_f32),
            AMBER_BRIGHT,
            0.0,
            now_secs,
        );
    }

    if resp.double_clicked() {
        actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
        actions.push(HudAction::FocusWorker(w.id));
    } else if resp.clicked() {
        actions.push(HudAction::SelectTarget(SelectedTarget::Worker(w.id)));
    }
    resp.on_hover_text(format!(
        "{} ({}) · 位置 ({},{}) · {} · 疲劳 {}%\n单击选中，双击镜头居中",
        w.name,
        w.id,
        w.pos.x,
        w.pos.y,
        w.gown.label_cn(),
        w.fatigue_permille / 10
    ));
}

fn draw_worker_card_ergo_overlays(
    painter: &egui::Painter,
    card_rect: Rect,
    w: &WorkerView,
    now_tick: sim_core::SimTick,
) {
    if !w.carried_samples.is_empty() {
        painter.text(
            Pos2::new(card_rect.left() + 5.0_f32, card_rect.top() + 7.0_f32),
            egui::Align2::LEFT_TOP,
            format!("管{}", w.carried_samples.len()),
            FontId::proportional(8.5),
            AUTO_CYAN,
        );
    }
    let cred_badge = if w
        .training
        .credentials
        .iter()
        .any(|c| c.expires_at.is_some_and(|exp| now_tick >= exp))
    {
        Some(("过期", DANGER_RED))
    } else if w.training.courses.iter().any(|c| c.assessed.is_none()) {
        Some(("待评", WARN_YELLOW))
    } else if !w.training.credentials.is_empty() {
        Some(("持证", OK_GREEN))
    } else {
        None
    };
    if let Some((tag, col)) = cred_badge {
        painter.text(
            Pos2::new(card_rect.right() - 4.0_f32, card_rect.bottom() - 39.0_f32),
            egui::Align2::RIGHT_TOP,
            tag,
            FontId::proportional(8.0),
            col,
        );
    }
    if !w.gown.is_default() {
        painter.text(
            Pos2::new(card_rect.left() + 5.0_f32, card_rect.bottom() - 39.0_f32),
            egui::Align2::LEFT_TOP,
            w.gown.short_cn(),
            FontId::proportional(8.2),
            AUTO_CYAN,
        );
    }
    if w.has_ergonomics {
        let ratio = (f32::from(w.fatigue_permille) / 1000.0_f32).clamp(0.0_f32, 1.0_f32);
        let f_bg = Rect::from_min_max(
            Pos2::new(card_rect.left() + 3.0_f32, card_rect.bottom() - 31.5_f32),
            Pos2::new(card_rect.right() - 3.0_f32, card_rect.bottom() - 29.0_f32),
        );
        painter.rect_filled(f_bg, 0.5, Color32::from_rgb(20, 26, 34));
        if ratio > 0.0 {
            painter.rect_filled(
                Rect::from_min_size(
                    f_bg.min,
                    Vec2::new((f_bg.width() * ratio).max(2.0), f_bg.height()),
                ),
                0.5,
                fatigue_bar_color(w),
            );
        }
    }
}

fn draw_mini_shift_strip(
    painter: &egui::Painter,
    card_rect: Rect,
    shift: &ShiftSchedule,
    now_tick: u64,
) {
    if shift.cycle_ticks == 0 {
        return;
    }
    let bar = Rect::from_min_max(
        Pos2::new(card_rect.left() + 2.0_f32, card_rect.top() + 2.0_f32),
        Pos2::new(card_rect.right() - 2.0_f32, card_rect.top() + 5.5_f32),
    );
    painter.rect_filled(bar, 1.0, Color32::from_rgb(18, 24, 32));
    let cyc = shift.cycle_ticks as f32;
    for win in &shift.on_duty {
        let x0 = bar.left() + bar.width() * (win.start_tick as f32 / cyc);
        let x1 = bar.left() + bar.width() * (win.end_tick as f32 / cyc);
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x0, bar.top()), Pos2::new(x1, bar.bottom())),
            0.5,
            WORK_EMERALD.gamma_multiply(0.85_f32),
        );
    }
    let phase_x = bar.left() + bar.width() * ((now_tick % shift.cycle_ticks) as f32 / cyc);
    painter.line_segment(
        [
            Pos2::new(phase_x, bar.top() - 1.0),
            Pos2::new(phase_x, bar.bottom() + 1.0),
        ],
        Stroke::new(1.5_f32, AMBER_BRIGHT),
    );
}

fn station_card_subtitle(station: &StationView) -> (String, Color32) {
    if station.service.job.is_some() {
        ("维修中".to_owned(), WARN_YELLOW)
    } else if station.service.fault {
        ("故障停机".to_owned(), DANGER_RED)
    } else if station.supply_interrupted {
        ("断供停机".to_owned(), DANGER_RED)
    } else if matches!(station.machine_state, MachineState::DirtyNeedsCip { .. }) {
        ("需清洗".to_owned(), WARN_YELLOW)
    } else if let Some(out_s) = station.output_sample
        && station.autonomous.is_none()
    {
        (format!("待卸 {out_s}"), WARN_YELLOW)
    } else if let Some(run) = &station.process {
        match run.stage {
            sim_core::ProcessStage::Loaded => ("待启动".to_owned(), WARN_YELLOW),
            sim_core::ProcessStage::Running => {
                (format!("余 {} 拍", run.ticks_remaining), AUTO_CYAN)
            }
            sim_core::ProcessStage::CompletedInChamber => ("腔内待取".to_owned(), WARN_YELLOW),
        }
    } else if let Some(auto) = &station.autonomous {
        (
            format!("自动 {}/{}", auto.ticks_spent, auto.total_auto_ticks),
            AUTO_CYAN,
        )
    } else if station.active_batch.is_some() {
        ("批运行".to_owned(), AUTO_CYAN)
    } else if station.occupied_by.is_some() {
        ("运行中".to_owned(), WORK_EMERALD)
    } else {
        ("待机".to_owned(), TEXT_MUTED)
    }
}

fn draw_station_card(
    ui: &mut egui::Ui,
    station: &StationView,
    selected: SelectedTarget,
    now_secs: f64,
    actions: &mut Vec<HudAction>,
) {
    let st_sel = selected == SelectedTarget::Station(station.id);
    let (st_rect, st_resp) = ui.allocate_exact_size(Vec2::new(76.0_f32, 86.0_f32), Sense::click());
    let st_painter = ui.painter_at(st_rect);
    st_painter.rect_filled(
        st_rect,
        Rounding::same(2.0),
        if st_sel {
            Color32::from_rgb(38, 52, 68)
        } else if st_resp.hovered() {
            GIZMO_HOVER
        } else {
            GIZMO_BG
        },
    );
    let st_icon_rect = Rect::from_min_max(
        st_rect.left_top() + Vec2::new(9.0_f32, 6.0_f32),
        Pos2::new(st_rect.right() - 9.0_f32, st_rect.bottom() - 29.0_f32),
    );
    draw_station_portrait_status(
        &st_painter,
        st_icon_rect,
        station.archetype,
        StationPortraitStatus::from_station(station),
    );
    let st_band = Rect::from_min_max(
        Pos2::new(st_rect.left() + 1.0_f32, st_rect.bottom() - 28.0_f32),
        Pos2::new(st_rect.right() - 1.0_f32, st_rect.bottom() - 1.0_f32),
    );
    st_painter.rect_filled(st_band, 0.0, NAMEPLATE_BG);
    let short_name: String = station.name.chars().take(5).collect();
    st_painter.text(
        Pos2::new(st_band.center().x, st_band.top() + 2.5_f32),
        egui::Align2::CENTER_TOP,
        short_name,
        FontId::proportional(9.2),
        TEXT_PRIMARY,
    );
    let (st_sub, st_col) = station_card_subtitle(station);
    st_painter.text(
        Pos2::new(st_band.center().x, st_band.bottom() - 2.5_f32),
        egui::Align2::CENTER_BOTTOM,
        st_sub,
        FontId::proportional(8.5),
        st_col,
    );
    st_painter.rect_stroke(
        st_rect,
        Rounding::same(2.0),
        Stroke::new(
            if st_sel { 1.6_f32 } else { 1.0_f32 },
            if st_sel { AMBER_BRIGHT } else { SLATE_BORDER },
        ),
    );
    if st_sel {
        draw_selection_brackets(
            &st_painter,
            st_rect.shrink(3.0_f32),
            AMBER_BRIGHT,
            0.0,
            now_secs,
        );
    }
    if st_resp.double_clicked() {
        actions.push(HudAction::SelectTarget(SelectedTarget::Station(station.id)));
        actions.push(HudAction::FocusStation(station.id));
    } else if st_resp.clicked() {
        actions.push(HudAction::SelectTarget(SelectedTarget::Station(station.id)));
    }
    st_resp.on_hover_text(format!(
        "{} ({})\n单击选中，双击镜头居中",
        station.name, station.id
    ));
}
