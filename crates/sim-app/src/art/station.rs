use super::overlay::draw_world_fillable_bar;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, NAMEPLATE_BG, SLATE_BORDER, TEXT_PRIMARY, WALL_OUTLINE,
    WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    AutonomousProcess, SampleLocation, StationOccupancy, StationView, TaskBlockReason, WorkerView,
    WorldView,
};

struct StationDrawState<'a> {
    bench: Rect,
    cell: f32,
    auto: Option<&'a AutonomousProcess>,
    occ: Option<StationOccupancy>,
    human_active_worker: Option<&'a WorkerView>,
    reserved_en_route: bool,
    output_blocked: bool,
    has_inside_sample: bool,
    accent: Color32,
    chassis_fill: Color32,
}

fn build_station_state<'a>(
    cell_rect: Rect,
    view: &'a WorldView,
    station: &'a StationView,
) -> StationDrawState<'a> {
    let cell = cell_rect.width();
    let bench = cell_rect.shrink(cell * 0.06_f32);
    let auto = station.autonomous.as_ref();
    let occ = station.occupied_by;
    let human_active_worker = occ.and_then(|o| {
        view.workers
            .iter()
            .find(|w| w.id == o.worker_id && w.busy && !w.moving)
    });
    let reserved_en_route = occ.is_some() && human_active_worker.is_none();
    let has_output = station.output_sample.is_some();
    let output_blocked = view.task_blocks.iter().any(|b| {
        matches!(
            b.reason,
            TaskBlockReason::StationOutputBlocked { station_id, .. } if station_id == station.id
        )
    });
    let has_inside_sample = view.samples.iter().any(|s| {
        matches!(
            s.location,
            SampleLocation::InsideStation { station_id } if station_id == station.id
        )
    });
    let (accent, chassis_fill) = if output_blocked {
        (DANGER_RED, Color32::from_rgb(66, 38, 42))
    } else if has_output {
        (WARN_YELLOW, Color32::from_rgb(60, 56, 40))
    } else if auto.is_some() {
        (AUTO_CYAN, Color32::from_rgb(36, 56, 78))
    } else if human_active_worker.is_some() {
        (WORK_EMERALD, Color32::from_rgb(42, 62, 74))
    } else if reserved_en_route {
        (WARN_YELLOW, Color32::from_rgb(56, 64, 74))
    } else if station.id.0 >= 2 {
        (
            Color32::from_rgb(168, 152, 224),
            Color32::from_rgb(54, 52, 76),
        )
    } else {
        (
            Color32::from_rgb(138, 154, 170),
            Color32::from_rgb(52, 63, 76),
        )
    };
    StationDrawState {
        bench,
        cell,
        auto,
        occ,
        human_active_worker,
        reserved_en_route,
        output_blocked,
        has_inside_sample,
        accent,
        chassis_fill,
    }
}

pub(super) fn draw_diagnostic_station(
    painter: &egui::Painter,
    cell_rect: Rect,
    view: &WorldView,
    station: &StationView,
    now_secs: f64,
    subtick_alpha: f32,
) {
    let st = build_station_state(cell_rect, view, station);
    let deck = draw_station_chassis(painter, &st);
    draw_carousel(painter, deck, &st, now_secs);
    draw_oscilloscope_crt(painter, deck, &st, now_secs);
    draw_beacon_and_nameplate(
        painter, deck, st.bench, st.cell, st.accent, station, &st, now_secs,
    );
    draw_sample_tray_and_status(painter, &st, view, station, subtick_alpha);
}

fn draw_station_chassis(painter: &egui::Painter, st: &StationDrawState<'_>) -> Rect {
    painter.rect_filled(
        st.bench
            .translate(Vec2::new(st.cell * 0.05_f32, st.cell * 0.08_f32)),
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 95),
    );
    painter.rect_filled(st.bench, Rounding::same(5.0), Color32::from_rgb(34, 42, 52));
    let deck = Rect::from_min_max(
        st.bench.left_top(),
        Pos2::new(st.bench.right(), st.bench.bottom() - st.cell * 0.13_f32),
    );
    painter.rect_filled(deck, Rounding::same(4.0), st.chassis_fill);
    painter.rect_stroke(
        st.bench,
        Rounding::same(5.0),
        Stroke::new(1.8_f32, WALL_OUTLINE),
    );
    painter.rect_stroke(
        deck.shrink(1.0_f32),
        Rounding::same(3.0),
        Stroke::new(1.0_f32, st.accent.gamma_multiply(0.65_f32)),
    );

    let vent_y = deck.bottom() + st.cell * 0.05_f32;
    for i in 0..4 {
        let vx = st.bench.left() + st.cell * 0.14_f32 + i as f32 * (st.cell * 0.16_f32);
        painter.line_segment(
            [
                Pos2::new(vx, vent_y),
                Pos2::new(vx + st.cell * 0.09_f32, vent_y),
            ],
            Stroke::new(1.4_f32, Color32::from_rgb(20, 26, 34)),
        );
    }
    deck
}

fn draw_carousel(painter: &egui::Painter, deck: Rect, st: &StationDrawState<'_>, now_secs: f64) {
    let carousel_center = Pos2::new(deck.left() + deck.width() * 0.25_f32, deck.center().y);
    let carousel_r = (deck.width() * 0.18_f32).max(8.0_f32);
    painter.circle_filled(carousel_center, carousel_r, Color32::from_rgb(22, 30, 40));
    painter.circle_stroke(
        carousel_center,
        carousel_r,
        Stroke::new(1.2_f32, Color32::from_rgb(92, 110, 128)),
    );
    let rot_offset = if st.auto.is_some() {
        (now_secs * 2.2) as f32
    } else if st.human_active_worker.is_some() {
        (now_secs * 1.1) as f32
    } else {
        0.0_f32
    };
    let vial_colors = [AUTO_CYAN, WORK_EMERALD, AMBER_BRIGHT];
    for (idx, vc) in vial_colors.iter().enumerate() {
        let ang = rot_offset + idx as f32 * (std::f32::consts::TAU / 3.0_f32);
        let vp = carousel_center + Vec2::new(ang.cos(), ang.sin()) * (carousel_r * 0.48_f32);
        painter.circle_filled(vp, (carousel_r * 0.24_f32).max(2.2_f32), *vc);
    }
    if st.auto.is_some() || st.human_active_worker.is_some() {
        let arm_ang = -rot_offset * 1.6_f32;
        painter.line_segment(
            [
                carousel_center,
                carousel_center + Vec2::new(arm_ang.cos(), arm_ang.sin()) * (carousel_r * 0.85_f32),
            ],
            Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(240, 253, 255, 190)),
        );
    }
}

fn draw_oscilloscope_crt(
    painter: &egui::Painter,
    deck: Rect,
    st: &StationDrawState<'_>,
    now_secs: f64,
) {
    let screen = Rect::from_min_max(
        Pos2::new(
            deck.left() + deck.width() * 0.47_f32,
            deck.top() + st.cell * 0.09_f32,
        ),
        Pos2::new(
            deck.right() - st.cell * 0.08_f32,
            deck.bottom() - st.cell * 0.10_f32,
        ),
    );
    painter.rect_filled(screen, Rounding::same(3.0), Color32::from_rgb(10, 20, 30));
    painter.rect_stroke(
        screen,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, st.accent.gamma_multiply(0.8_f32)),
    );
    painter.line_segment(
        [
            Pos2::new(screen.left() + 2.0_f32, screen.center().y),
            Pos2::new(screen.right() - 2.0_f32, screen.center().y),
        ],
        Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 36)),
    );

    let steps = 14usize;
    let mut wave_pts = Vec::with_capacity(steps);
    let inner_s = screen.shrink(3.0_f32);
    for i in 0..steps {
        let u = i as f32 / (steps - 1) as f32;
        let x = inner_s.left() + u * inner_s.width();
        let amp = if st.auto.is_some() {
            inner_s.height() * 0.34_f32
        } else if st.human_active_worker.is_some() {
            inner_s.height() * 0.25_f32
        } else {
            inner_s.height() * 0.08_f32
        };
        let speed = if st.auto.is_some() { 7.5 } else { 4.2 };
        let y_off = (u * 11.0_f32 - (now_secs * speed) as f32).sin() * amp;
        wave_pts.push(Pos2::new(x, inner_s.center().y + y_off));
    }
    let trace_col = if st.auto.is_some() {
        AUTO_CYAN
    } else if st.human_active_worker.is_some() {
        WORK_EMERALD
    } else {
        Color32::from_rgba_unmultiplied(94, 130, 152, 160)
    };
    for pair in wave_pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(1.5_f32, trace_col));
    }
    if st.auto.is_some() {
        let sweep_u = ((now_secs * 0.85) as f32).fract();
        let sweep_x = inner_s.left() + sweep_u * inner_s.width();
        painter.line_segment(
            [
                Pos2::new(sweep_x, inner_s.top()),
                Pos2::new(sweep_x, inner_s.bottom()),
            ],
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(186, 230, 253, 180)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_beacon_and_nameplate(
    painter: &egui::Painter,
    deck: Rect,
    bench: Rect,
    cell: f32,
    accent: Color32,
    station: &StationView,
    st: &StationDrawState<'_>,
    now_secs: f64,
) {
    let beacon_pulse = if st.auto.is_some() || st.human_active_worker.is_some() {
        ((now_secs * 5.0).sin() as f32 * 0.25_f32 + 0.75_f32).clamp(0.4_f32, 1.0_f32)
    } else {
        0.7_f32
    };
    let beacon_pos = Pos2::new(deck.right() - 6.0_f32, deck.top() + 5.0_f32);
    painter.circle_filled(
        beacon_pos,
        4.5_f32,
        accent.gamma_multiply(0.28_f32 * beacon_pulse),
    );
    painter.circle_filled(beacon_pos, 2.3_f32, accent.gamma_multiply(beacon_pulse));

    let label_center = Pos2::new(bench.center().x, bench.top() - 12.0_f32);
    let label_bg = Rect::from_center_size(label_center, Vec2::new(cell * 1.18_f32, 14.0_f32));
    painter.rect_filled(label_bg, Rounding::same(2.0), NAMEPLATE_BG);
    painter.rect_stroke(
        label_bg,
        Rounding::same(2.0),
        Stroke::new(0.8_f32, SLATE_BORDER),
    );
    painter.text(
        label_center,
        egui::Align2::CENTER_CENTER,
        &station.name,
        FontId::proportional(9.5),
        TEXT_PRIMARY,
    );
}

fn draw_sample_tray_and_status(
    painter: &egui::Painter,
    st: &StationDrawState<'_>,
    view: &WorldView,
    station: &StationView,
    subtick_alpha: f32,
) {
    if st.has_inside_sample {
        let dot = Pos2::new(
            st.bench.left() + st.cell * 0.16_f32,
            st.bench.top() + st.cell * 0.16_f32,
        );
        painter.circle_filled(dot, st.cell * 0.07_f32, AUTO_CYAN);
        painter.circle_stroke(dot, st.cell * 0.07_f32, Stroke::new(1.0_f32, TEXT_PRIMARY));
    }
    if let Some(out_id) = station.output_sample {
        let tray = Rect::from_center_size(
            Pos2::new(
                st.bench.right() - st.cell * 0.14_f32,
                st.bench.bottom() - st.cell * 0.24_f32,
            ),
            Vec2::new(st.cell * 0.20_f32, st.cell * 0.28_f32),
        );
        let fill = if st.output_blocked {
            DANGER_RED
        } else {
            WARN_YELLOW
        };
        painter.rect_filled(tray, Rounding::same(3.0), fill);
        painter.rect_stroke(
            tray,
            Rounding::same(3.0),
            Stroke::new(1.1_f32, WALL_OUTLINE),
        );
        if st.auto.is_none() && st.human_active_worker.is_none() {
            let tag = Rect::from_center_size(
                Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
                Vec2::new(st.bench.width() * 0.96_f32, 14.0_f32),
            );
            let bg = if st.output_blocked {
                Color32::from_rgb(76, 24, 28)
            } else {
                Color32::from_rgb(56, 38, 12)
            };
            painter.rect_filled(tag, Rounding::same(2.0), bg);
            painter.rect_stroke(tag, Rounding::same(2.0), Stroke::new(1.0_f32, fill));
            painter.text(
                tag.center(),
                egui::Align2::CENTER_CENTER,
                if st.output_blocked {
                    format!("阻塞 {out_id}")
                } else {
                    format!("待取 {out_id}")
                },
                FontId::proportional(9.2),
                AMBER_BRIGHT,
            );
        }
    }

    draw_station_progress_pill(painter, st, view, subtick_alpha);
}

fn draw_station_progress_pill(
    painter: &egui::Painter,
    st: &StationDrawState<'_>,
    view: &WorldView,
    subtick_alpha: f32,
) {
    if let Some(auto_proc) = st.auto {
        let total = auto_proc.total_auto_ticks.max(1) as f32;
        let alpha_add = if view.paused || view.now_tick <= auto_proc.auto_start_tick {
            0.0_f32
        } else {
            subtick_alpha
        };
        let ratio = ((auto_proc.ticks_spent as f32 + alpha_add) / total).clamp(0.0_f32, 1.0_f32);
        draw_world_fillable_bar(
            painter,
            Rect::from_center_size(
                Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
                Vec2::new(st.bench.width() * 0.96_f32, 14.0_f32),
            ),
            ratio,
            AUTO_CYAN,
            &format!(
                "自动 {}/{}",
                auto_proc.ticks_spent, auto_proc.total_auto_ticks
            ),
        );
    } else if let Some(w) = st.human_active_worker
        && w.total_duration > 0
    {
        let total = w.total_duration as f32;
        let alpha_add = if view.paused { 0.0_f32 } else { subtick_alpha };
        let ratio = ((w.ticks_spent as f32 + alpha_add) / total).clamp(0.0_f32, 1.0_f32);
        draw_world_fillable_bar(
            painter,
            Rect::from_center_size(
                Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
                Vec2::new(st.bench.width() * 0.96_f32, 14.0_f32),
            ),
            ratio,
            WORK_EMERALD,
            &format!("人工 {}/{}", w.ticks_spent, w.total_duration),
        );
    } else if st.reserved_en_route
        && let Some(occ_rec) = st.occ
    {
        let badge_rect = Rect::from_center_size(
            Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
            Vec2::new(st.bench.width() * 0.92_f32, 14.0_f32),
        );
        painter.rect_filled(
            badge_rect,
            Rounding::same(2.0),
            Color32::from_rgb(56, 38, 12),
        );
        painter.rect_stroke(
            badge_rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, WARN_YELLOW),
        );
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("已预约 · {}", occ_rec.worker_id),
            FontId::proportional(9.5),
            AMBER_BRIGHT,
        );
    }
}
