use super::super::containers::{case_rect, draw_case, draw_container_glyph_protected};
use super::super::overlay::draw_world_fillable_bar;
use super::{BONE, BRASS, INK, TEAL, part, plate};
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, NAMEPLATE_BG, SLATE_BORDER, TEXT_PRIMARY, WALL_OUTLINE,
    WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    ContainerKind, EquipmentArchetype, MachineState, SampleLocation, StationOccupancy, StationView,
    StorageCondition, TaskBlockReason, WorkerView, WorldView,
};

#[derive(Clone, Copy)]
pub(super) struct RunProgress {
    ticks_spent: u64,
    total_auto_ticks: u64,
    auto_start_tick: sim_core::SimTick,
}

fn progress(station: &StationView) -> Option<RunProgress> {
    if let Some(p) = &station.process {
        return (p.stage == sim_core::ProcessStage::Running).then_some(RunProgress {
            ticks_spent: p.mode.auto_ticks.saturating_sub(p.ticks_remaining),
            total_auto_ticks: p.mode.auto_ticks,
            auto_start_tick: p.auto_start_tick,
        });
    }
    station.autonomous.as_ref().map(|p| RunProgress {
        ticks_spent: p.ticks_spent,
        total_auto_ticks: p.total_auto_ticks,
        auto_start_tick: p.auto_start_tick,
    })
}

pub(super) struct StationDrawCtx<'a> {
    pub bench: Rect,
    pub short_side: f32,
    pub tile: f32,
    pub auto: Option<RunProgress>,
    pub batch_running: bool,
    pub occ: Option<StationOccupancy>,
    pub human_active_worker: Option<&'a WorkerView>,
    pub repair_worker: Option<&'a WorkerView>,
    pub reserved_en_route: bool,
    pub output_blocked: bool,
    pub needs_cip: bool,
    pub fault: bool,
    pub under_repair: bool,
    pub supply_interrupted: bool,
    pub has_inside_sample: bool,
    pub accent: Color32,
}

impl StationDrawCtx<'_> {
    pub fn is_running(&self) -> bool {
        (self.auto.is_some() || self.batch_running || self.human_active_worker.is_some())
            && !self.fault
            && !self.supply_interrupted
    }
}

pub(super) fn build_station_ctx<'a>(
    cell_rect: Rect,
    view: &'a WorldView,
    station: &'a StationView,
) -> StationDrawCtx<'a> {
    let cell = cell_rect.width().min(cell_rect.height());
    let bench = cell_rect.shrink(cell * 0.06_f32);
    let auto = progress(station);
    let batch_running = station.active_batch.is_some();
    let occ = station.occupied_by;
    let human_active_worker = occ.and_then(|o| {
        view.workers
            .iter()
            .find(|w| w.id == o.worker_id && w.busy && !w.moving)
    });
    let repair_worker = station
        .service
        .job
        .and_then(|jid| view.workers.iter().find(|w| w.active_job_id == Some(jid)));
    let reserved_en_route = occ.is_some() && human_active_worker.is_none();
    let has_output = station.output_sample.is_some();
    let output_blocked = view.task_blocks.iter().any(|b| {
        matches!(
            b.reason,
            TaskBlockReason::StationOutputBlocked { station_id, .. } if station_id == station.id
        )
    });
    let needs_cip = matches!(station.machine_state, MachineState::DirtyNeedsCip { .. });
    let fault = station.service.fault;
    let under_repair = station.service.job.is_some();
    let supply_interrupted = station.supply_interrupted;
    let has_inside_sample = view.samples.iter().any(|s| {
        matches!(
            s.location,
            SampleLocation::InsideStation { station_id } if station_id == station.id
        )
    });
    let accent = if under_repair {
        WARN_YELLOW
    } else if fault || supply_interrupted || output_blocked {
        DANGER_RED
    } else if needs_cip || has_output {
        WARN_YELLOW
    } else if auto.is_some() || batch_running {
        AUTO_CYAN
    } else if human_active_worker.is_some() {
        WORK_EMERALD
    } else if reserved_en_route {
        BRASS
    } else {
        INK
    };
    StationDrawCtx {
        bench,
        short_side: cell,
        tile: cell_rect.width() / f32::from(station.footprint_size.width.max(1)),
        auto,
        batch_running,
        occ,
        human_active_worker,
        repair_worker,
        reserved_en_route,
        output_blocked,
        needs_cip,
        fault,
        under_repair,
        supply_interrupted,
        has_inside_sample,
        accent,
    }
}

pub(super) fn draw_station_chassis(
    painter: &egui::Painter,
    st: &StationDrawCtx<'_>,
    highlighted_by_dag: bool,
    archetype: EquipmentArchetype,
) -> Rect {
    super::super::contact(painter, st.bench);
    if highlighted_by_dag {
        painter.rect_stroke(
            st.bench.expand(3.5_f32),
            Rounding::same(7.0),
            Stroke::new(2.2_f32, AUTO_CYAN.gamma_multiply(0.82_f32)),
        );
    }
    if matches!(
        archetype,
        EquipmentArchetype::PilotBioreactor
            | EquipmentArchetype::DiskStackCentrifuge
            | EquipmentArchetype::ChromatographyColumn
            | EquipmentArchetype::PartsBinRack
            | EquipmentArchetype::GlasswareRack
            | EquipmentArchetype::SupplyRack
            | EquipmentArchetype::DisposableCentrifuge
            | EquipmentArchetype::MobileVesselCabinet
            | EquipmentArchetype::TrayRack
            | EquipmentArchetype::MixingVessel
            | EquipmentArchetype::MobileVessel
            | EquipmentArchetype::AnalyticalBench
            | EquipmentArchetype::SinkBench
    ) {
        // These are free-standing forms. Their own legs, frame or cabinet define the silhouette.
        let shadow = Rect::from_min_max(
            st.bench.lerp_inside(egui::vec2(0.09, 0.83)),
            st.bench.lerp_inside(egui::vec2(0.97, 0.99)),
        );
        painter.rect_filled(shadow, st.short_side * 0.07, Color32::from_black_alpha(48));
        return st.bench;
    }
    let r = st.bench;
    if matches!(
        archetype,
        EquipmentArchetype::Centrifuge
            | EquipmentArchetype::Bioreactor
            | EquipmentArchetype::ChromatographySkid
            | EquipmentArchetype::QcAnalyzer
            | EquipmentArchetype::ReportDesk
    ) {
        return r;
    }
    plate(painter, r, TEAL);
    let deck = Rect::from_min_max(r.min, r.max - Vec2::Y * st.short_side * 0.15);
    let desk = archetype == EquipmentArchetype::ReportDesk;
    plate(
        painter,
        deck,
        if desk {
            Color32::from_rgb(187, 210, 227)
        } else {
            BONE
        },
    );
    let seams = (r.width() / st.short_side * 1.5).round() as usize;
    for i in 1..seams {
        let x = r.left() + r.width() * i as f32 / seams as f32;
        painter.line_segment(
            [Pos2::new(x, deck.bottom()), Pos2::new(x, r.bottom())],
            (1., WALL_OUTLINE),
        );
    }
    if st.short_side > 32. {
        let fascia = Rect::from_min_max(deck.left_bottom(), r.max);
        for bay in 0..seams {
            let door = part(fascia, bay as f32 / seams as f32, 0., 1. / seams as f32, 1.);
            painter.rect_filled(
                part(door, 0.06, 0.12, 0.88, 0.13),
                0.,
                Color32::from_white_alpha(80),
            );
            if bay > 0 && !desk {
                for j in 0..4 {
                    painter.rect_filled(
                        part(door, 0.52 + j as f32 * 0.09, 0.35, 0.046, 0.42),
                        0.,
                        INK,
                    );
                }
            }
        }
        for x in [0.035, 0.965] {
            for y in [0.07, 0.93] {
                painter.circle_filled(
                    deck.lerp_inside(egui::vec2(x, y)),
                    st.short_side * 0.015,
                    TEAL,
                );
            }
        }
    }
    painter.rect_filled(part(r, 0.09, 0.90, 0.105, 0.036), 0., BRASS);
    deck
}

pub(super) fn draw_beacon_and_nameplate(
    painter: &egui::Painter,
    deck: Rect,
    station: &StationView,
    st: &StationDrawCtx<'_>,
    diagnostics: bool,
) {
    if st.supply_interrupted {
        painter.rect_filled(
            deck,
            Rounding::same(4.0),
            Color32::from_rgba_unmultiplied(12, 14, 20, 110),
        );
    }
    let lamp = st.bench.lerp_inside(egui::vec2(0.915, 0.92));
    painter.circle(
        lamp,
        (st.short_side * 0.044).clamp(1.4, 4.),
        st.accent,
        (0.8, INK),
    );
    draw_station_status_pills(painter, deck, st);
    if !diagnostics {
        return;
    }

    let text = painter.layout_no_wrap(
        station.name.clone(),
        FontId::proportional(9.5),
        TEXT_PRIMARY,
    );
    let label_center = Pos2::new(st.bench.center().x, st.bench.top() - 12.0_f32);
    let label_bg = Rect::from_center_size(label_center, text.size() + Vec2::new(8.0, 3.0));
    painter.rect_filled(label_bg, Rounding::same(2.0), NAMEPLATE_BG);
    painter.rect_stroke(
        label_bg,
        Rounding::same(2.0),
        Stroke::new(0.8_f32, SLATE_BORDER),
    );
    painter.galley(label_center - text.size() * 0.5, text, TEXT_PRIMARY);
}

fn draw_station_status_pills(painter: &egui::Painter, deck: Rect, st: &StationDrawCtx<'_>) {
    let mut y = deck.top() + 4.0_f32;
    let pills: &[(&str, Color32, Color32, Color32)] = &[
        (
            "维修",
            Color32::from_rgb(76, 56, 16),
            WARN_YELLOW,
            AMBER_BRIGHT,
        ),
        (
            "故障",
            Color32::from_rgb(84, 22, 26),
            DANGER_RED,
            DANGER_RED,
        ),
        (
            "断供",
            Color32::from_rgb(54, 24, 34),
            DANGER_RED,
            AMBER_BRIGHT,
        ),
        (
            "待CIP",
            Color32::from_rgb(76, 48, 14),
            WARN_YELLOW,
            AMBER_BRIGHT,
        ),
    ];
    let flags = [
        st.under_repair,
        st.fault && !st.under_repair,
        st.supply_interrupted,
        st.needs_cip,
    ];
    for ((label, bg, border, fg), active) in pills.iter().zip(flags) {
        if !active {
            continue;
        }
        let pill_r = Rect::from_min_size(
            Pos2::new(deck.left() + 4.0_f32, y),
            Vec2::new(34.0_f32, 13.0_f32),
        );
        painter.rect_filled(pill_r, Rounding::same(2.0), *bg);
        painter.rect_stroke(pill_r, Rounding::same(2.0), Stroke::new(1.0_f32, *border));
        painter.text(
            pill_r.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            FontId::proportional(8.5),
            *fg,
        );
        y += 15.0_f32;
    }
    if st.under_repair {
        let wc = Pos2::new(deck.right() - 12.0_f32, deck.top() + 14.0_f32);
        painter.line_segment(
            [wc + Vec2::new(-3.5, 3.5), wc + Vec2::new(3.5, -3.5)],
            Stroke::new(2.0_f32, AMBER_BRIGHT),
        );
        painter.circle_stroke(
            wc + Vec2::new(3.5, -3.5),
            2.5_f32,
            Stroke::new(1.2_f32, AMBER_BRIGHT),
        );
    }
}

pub(super) fn draw_sample_tray_and_status(
    painter: &egui::Painter,
    st: &StationDrawCtx<'_>,
    view: &WorldView,
    station: &StationView,
    subtick_alpha: f32,
    diagnostics: bool,
) {
    let tile = st.tile;
    if st.has_inside_sample {
        let bay = case_rect(st.bench.lerp_inside(egui::vec2(0.5, 0.77)), tile);
        plate(painter, bay.expand(1.5), INK);
        draw_case(painter, bay, true);
    }
    if let Some(out_id) = station.output_sample {
        let tray = case_rect(st.bench.max - Vec2::new(0.22, 0.24) * tile, tile);
        let fill = if st.output_blocked {
            DANGER_RED
        } else {
            WARN_YELLOW
        };
        painter.rect_filled(tray.expand(2.0_f32), Rounding::same(3.0), NAMEPLATE_BG);
        painter.rect_stroke(
            tray.expand(2.0_f32),
            Rounding::same(3.0),
            Stroke::new(1.1_f32, fill),
        );
        let out_smp = view.samples.iter().find(|s| s.id == out_id);
        let (kind, cond, prot) = out_smp.map_or(
            (ContainerKind::StandardTube, StorageCondition::Ambient, None),
            |s| (s.container, s.storage_condition, s.container_protection),
        );
        draw_case(painter, tray, true);
        if diagnostics {
            draw_container_glyph_protected(
                painter,
                tray.translate(Vec2::X * tile * 0.33),
                kind,
                cond,
                prot,
            );
        }
        if (diagnostics || st.output_blocked || out_smp.is_some_and(|s| s.thermally_compromised))
            && st.auto.is_none()
            && st.human_active_worker.is_none()
        {
            let tag = Rect::from_center_size(
                Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
                Vec2::new(st.bench.width() * 0.96_f32, 14.0_f32),
            );
            let compromised = out_smp.is_some_and(|s| s.thermally_compromised);
            let bg = if st.output_blocked || compromised {
                Color32::from_rgb(76, 24, 28)
            } else {
                Color32::from_rgb(56, 38, 12)
            };
            let stroke_col = if compromised { DANGER_RED } else { fill };
            painter.rect_filled(tag, Rounding::same(2.0), bg);
            painter.rect_stroke(tag, Rounding::same(2.0), Stroke::new(1.0_f32, stroke_col));
            let text = if compromised {
                format!("失活 {out_id}")
            } else if st.output_blocked {
                format!("阻塞 {out_id}")
            } else if let Some(s) = out_smp
                && let Some(max) = s.max_ambient_exposure_ticks
            {
                format!("待取 {out_id} {}/{max}t", s.ambient_exposure_ticks)
            } else {
                format!("待取 {out_id}")
            };
            painter.text(
                tag.center(),
                egui::Align2::CENTER_CENTER,
                text,
                FontId::proportional(9.2),
                if compromised {
                    DANGER_RED
                } else {
                    AMBER_BRIGHT
                },
            );
        }
    }

    if diagnostics {
        draw_station_progress_pill(painter, st, view, subtick_alpha);
    }
}

fn draw_station_progress_pill(
    painter: &egui::Painter,
    st: &StationDrawCtx<'_>,
    view: &WorldView,
    subtick_alpha: f32,
) {
    let pill_rect = Rect::from_center_size(
        Pos2::new(st.bench.center().x, st.bench.bottom() + 9.0_f32),
        Vec2::new((st.bench.width() * 0.94_f32).min(116.0_f32), 14.0_f32),
    );
    if st.under_repair {
        let (spent, total) = st
            .repair_worker
            .filter(|w| w.total_duration > 0)
            .map_or((0, 1), |w| (w.ticks_spent, w.total_duration));
        let ratio = (spent as f32 / total as f32).clamp(0.0_f32, 1.0_f32);
        let label = match st.repair_worker {
            Some(w) if w.total_duration > 0 => format!("维修 {} {spent}/{total}", w.id),
            Some(w) => format!("维修派往 {}", w.id),
            None => "维修中".to_owned(),
        };
        draw_world_fillable_bar(painter, pill_rect, ratio, WARN_YELLOW, &label);
    } else if st.fault || st.supply_interrupted {
        painter.rect_filled(
            pill_rect,
            Rounding::same(2.0),
            Color32::from_rgb(76, 22, 26),
        );
        painter.rect_stroke(
            pill_rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, DANGER_RED),
        );
        let label = if st.fault {
            "故障停机"
        } else {
            "断供停机"
        };
        painter.text(
            pill_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(9.5),
            AMBER_BRIGHT,
        );
    } else if let Some(auto_proc) = st.auto {
        let total = auto_proc.total_auto_ticks.max(1) as f32;
        let alpha_add = if view.paused || view.now_tick <= auto_proc.auto_start_tick {
            0.0_f32
        } else {
            subtick_alpha
        };
        let ratio = ((auto_proc.ticks_spent as f32 + alpha_add) / total).clamp(0.0_f32, 1.0_f32);
        draw_world_fillable_bar(
            painter,
            pill_rect,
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
            pill_rect,
            ratio,
            WORK_EMERALD,
            &format!("人工 {}/{}", w.ticks_spent, w.total_duration),
        );
    } else if st.reserved_en_route
        && let Some(occ_rec) = st.occ
    {
        painter.rect_filled(
            pill_rect,
            Rounding::same(2.0),
            Color32::from_rgb(56, 38, 12),
        );
        painter.rect_stroke(
            pill_rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, WARN_YELLOW),
        );
        painter.text(
            pill_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("已预约 · {}", occ_rec.worker_id),
            FontId::proportional(9.5),
            AMBER_BRIGHT,
        );
    }
}
