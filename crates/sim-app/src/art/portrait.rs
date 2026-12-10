use super::palette::palette_for;
use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, WARN_YELLOW, WORK_EMERALD};
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{EquipmentArchetype, StationView, WorkerId, WorkerRole};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StationPortraitStatus {
    Idle,
    Occupied,
    AutoRunning,
    Fault,
    SupplyInterrupted,
    UnderRepair,
}

impl StationPortraitStatus {
    #[must_use]
    pub fn from_station(station: &StationView) -> Self {
        if station.service.job.is_some() {
            Self::UnderRepair
        } else if station.service.fault {
            Self::Fault
        } else if station.supply_interrupted {
            Self::SupplyInterrupted
        } else if station.process.is_some()
            || station.autonomous.is_some()
            || station.active_batch.is_some()
        {
            Self::AutoRunning
        } else if station.occupied_by.is_some() {
            Self::Occupied
        } else {
            Self::Idle
        }
    }
}

/// Renders a stylized researcher portrait bust inside `ColonistBar` or `InspectPane`.
pub fn draw_researcher_portrait(
    painter: &egui::Painter,
    rect: Rect,
    worker_id: WorkerId,
    role: WorkerRole,
    is_working: bool,
) {
    let pal = palette_for(worker_id);
    let outline = Color32::from_rgb(20, 26, 34);
    let s = (rect.width().min(rect.height()) / 44.0_f32).clamp(0.55_f32, 1.5_f32);
    let c = rect.center() + Vec2::new(0.0_f32, 2.0_f32 * s);

    let torso = Rect::from_center_size(
        Pos2::new(c.x, c.y + 11.5_f32 * s),
        Vec2::new(28.0_f32 * s, 16.0_f32 * s),
    );
    painter.rect_filled(torso, Rounding::same(8.0_f32 * s), pal.coat);
    painter.rect_stroke(
        torso,
        Rounding::same(8.0_f32 * s),
        Stroke::new(1.3_f32, outline),
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(torso.left() + 3.0_f32 * s, torso.top() + 1.0_f32 * s),
            Pos2::new(torso.right() - 3.0_f32 * s, torso.top() + 6.5_f32 * s),
        ),
        Rounding::same(3.0_f32 * s),
        pal.trim,
    );

    let head_c = Pos2::new(c.x, c.y - 3.5_f32 * s);
    let hr = 9.5_f32 * s;
    painter.circle_filled(head_c, hr, pal.skin);
    painter.circle_stroke(head_c, hr, Stroke::new(1.3_f32, outline));
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(head_c.x - hr * 0.96_f32, head_c.y - hr * 1.04_f32),
            Pos2::new(head_c.x + hr * 0.96_f32, head_c.y - hr * 0.12_f32),
        ),
        Rounding::same(5.0_f32 * s),
        pal.hair,
    );
    let eye = Color32::from_rgb(24, 30, 38);
    painter.circle_filled(
        Pos2::new(head_c.x - 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    painter.circle_filled(
        Pos2::new(head_c.x + 3.1_f32 * s, head_c.y + 1.8_f32 * s),
        1.3_f32 * s,
        eye,
    );
    draw_portrait_role_badge(painter, torso, head_c, hr, s, role, pal.trim);
    if is_working {
        painter.circle_filled(
            Pos2::new(c.x + 11.0_f32 * s, c.y + 6.0_f32 * s),
            3.0_f32 * s,
            WORK_EMERALD,
        );
    }
}

fn draw_portrait_role_badge(
    painter: &egui::Painter,
    torso: Rect,
    head_c: Pos2,
    hr: f32,
    s: f32,
    role: WorkerRole,
    trim: Color32,
) {
    match role {
        WorkerRole::ProcessEngineer => {
            painter.line_segment(
                [
                    Pos2::new(head_c.x - hr * 0.85_f32, head_c.y - hr * 0.3_f32),
                    Pos2::new(head_c.x + hr * 0.85_f32, head_c.y - hr * 0.3_f32),
                ],
                Stroke::new(2.0_f32 * s, trim),
            );
            painter.rect_stroke(
                Rect::from_center_size(
                    Pos2::new(head_c.x, head_c.y + 1.8_f32 * s),
                    Vec2::new(10.5_f32 * s, 3.8_f32 * s),
                ),
                1.2,
                Stroke::new(1.0_f32, AUTO_CYAN),
            );
        }
        WorkerRole::PurificationSpecialist => {
            painter.line_segment(
                [
                    Pos2::new(torso.left() + 4.0_f32 * s, torso.top() + 5.0_f32 * s),
                    Pos2::new(torso.right() - 4.0_f32 * s, torso.bottom() - 2.0_f32 * s),
                ],
                Stroke::new(1.8_f32 * s, AUTO_CYAN),
            );
        }
        WorkerRole::QcAnalyst => {
            let st = Stroke::new(1.0_f32, Color32::from_rgb(64, 82, 102));
            for sx in [-3.1_f32, 3.1_f32] {
                painter.rect_stroke(
                    Rect::from_center_size(
                        Pos2::new(head_c.x + sx * s, head_c.y + 1.8_f32 * s),
                        Vec2::new(4.2_f32 * s, 3.2_f32 * s),
                    ),
                    1.0,
                    st,
                );
            }
        }
        WorkerRole::LabTechnician => {
            painter.line_segment(
                [
                    Pos2::new(head_c.x - hr * 0.8_f32, head_c.y - hr * 0.2_f32),
                    Pos2::new(head_c.x + hr * 0.8_f32, head_c.y - hr * 0.2_f32),
                ],
                Stroke::new(1.6_f32 * s, AMBER_BRIGHT),
            );
        }
        WorkerRole::Generalist => {}
    }
}

/// Renders an archetype-aware miniature equipment icon for the top bar & InspectPane.
pub fn draw_station_portrait(
    painter: &egui::Painter,
    rect: Rect,
    archetype: EquipmentArchetype,
    auto_running: bool,
    occupied: bool,
) {
    let status = if auto_running {
        StationPortraitStatus::AutoRunning
    } else if occupied {
        StationPortraitStatus::Occupied
    } else {
        StationPortraitStatus::Idle
    };
    draw_station_portrait_status(painter, rect, archetype, status);
}

/// Renders an archetype-aware miniature equipment icon reflecting fault/outage/repair state.
pub fn draw_station_portrait_status(
    painter: &egui::Painter,
    rect: Rect,
    archetype: EquipmentArchetype,
    status: StationPortraitStatus,
) {
    let accent = match status {
        StationPortraitStatus::UnderRepair => WARN_YELLOW,
        StationPortraitStatus::Fault | StationPortraitStatus::SupplyInterrupted => DANGER_RED,
        StationPortraitStatus::AutoRunning => AUTO_CYAN,
        StationPortraitStatus::Occupied => WORK_EMERALD,
        StationPortraitStatus::Idle => INFO_BLUE,
    };
    let box_r = rect.shrink(rect.width() * 0.12_f32);
    painter.rect_filled(box_r, Rounding::same(4.0), Color32::from_rgb(34, 46, 58));
    painter.rect_stroke(box_r, Rounding::same(4.0), Stroke::new(1.4_f32, accent));

    match archetype {
        EquipmentArchetype::Incubator
        | EquipmentArchetype::PilotBioreactor
        | EquipmentArchetype::DiskStackCentrifuge
        | EquipmentArchetype::ChromatographyColumn
        | EquipmentArchetype::MixingVessel
        | EquipmentArchetype::MobileVessel
        | EquipmentArchetype::PartsBinRack
        | EquipmentArchetype::GlasswareRack
        | EquipmentArchetype::SupplyRack
        | EquipmentArchetype::DisposableCentrifuge
        | EquipmentArchetype::MobileVesselCabinet
        | EquipmentArchetype::TrayRack
        | EquipmentArchetype::AnalyticalBench
        | EquipmentArchetype::SinkBench
        | EquipmentArchetype::FiltrationSkid
        | EquipmentArchetype::Balance
        | EquipmentArchetype::PartsWasher
        | EquipmentArchetype::SteamSterilizer => {
            super::utility_equipment::draw(painter, box_r, archetype, accent)
        }
        EquipmentArchetype::Bioreactor => draw_bioreactor_portrait(painter, box_r, accent),
        EquipmentArchetype::ChromatographySkid => {
            let col_r = Rect::from_center_size(
                Pos2::new(box_r.left() + box_r.width() * 0.28_f32, box_r.center().y),
                Vec2::new(5.5_f32, box_r.height() * 0.72_f32),
            );
            painter.rect_filled(col_r, Rounding::same(2.0), Color32::from_rgb(206, 232, 246));
            painter.rect_stroke(col_r, Rounding::same(2.0), Stroke::new(1.0_f32, accent));
            draw_mini_wave(painter, box_r, accent, true);
        }
        EquipmentArchetype::Centrifuge => draw_centrifuge_portrait(painter, box_r, accent),
        EquipmentArchetype::BiosafetyCabinet => {
            let hood = box_r.shrink(3.5_f32);
            painter.rect_filled(hood, Rounding::same(2.0), Color32::from_rgb(20, 42, 54));
            painter.line_segment(
                [
                    Pos2::new(hood.left(), hood.top() + 3.0),
                    Pos2::new(hood.right(), hood.top() + 3.0),
                ],
                Stroke::new(1.6_f32, AUTO_CYAN),
            );
            painter.line_segment(
                [
                    Pos2::new(hood.left() + 3.0, hood.bottom() - 2.0),
                    Pos2::new(hood.right() - 4.0, hood.top() + 5.0),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(186, 230, 253, 140)),
            );
        }
        EquipmentArchetype::QcAnalyzer | EquipmentArchetype::DiagnosticBench => {
            draw_mini_wave(painter, box_r, accent, false);
            painter.circle_filled(
                Pos2::new(box_r.left() + box_r.width() * 0.24_f32, box_r.center().y),
                4.2_f32,
                accent.gamma_multiply(0.85_f32),
            );
        }
        EquipmentArchetype::MixerBench => {
            let flask = Rect::from_center_size(
                box_r.center(),
                Vec2::new(box_r.width() * 0.45_f32, box_r.height() * 0.56_f32),
            );
            painter.rect_filled(flask, Rounding::same(3.0), WORK_EMERALD);
            painter.rect_stroke(
                flask,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::WHITE),
            );
        }
        EquipmentArchetype::ReportDesk => {
            let scr = box_r.shrink(4.0_f32);
            painter.rect_filled(scr, Rounding::same(2.0), Color32::from_rgb(16, 30, 46));
            for i in 0..3 {
                let y = scr.top() + 3.5_f32 + i as f32 * 4.5_f32;
                painter.line_segment(
                    [
                        Pos2::new(scr.left() + 3.0, y),
                        Pos2::new(scr.right() - 3.0, y),
                    ],
                    Stroke::new(1.3_f32, accent),
                );
            }
        }
    }
}

fn draw_bioreactor_portrait(painter: &egui::Painter, box_r: Rect, accent: Color32) {
    let vessel = Rect::from_center_size(
        Pos2::new(box_r.left() + box_r.width() * 0.42_f32, box_r.center().y),
        Vec2::new(box_r.width() * 0.42_f32, box_r.height() * 0.72_f32),
    );
    painter.rect_filled(vessel, Rounding::same(4.0), Color32::from_rgb(16, 44, 52));
    painter.rect_stroke(vessel, Rounding::same(4.0), Stroke::new(1.1_f32, accent));
    painter.line_segment(
        [vessel.center_top(), vessel.center_bottom()],
        Stroke::new(1.1_f32, WORK_EMERALD),
    );
    painter.line_segment(
        [
            Pos2::new(vessel.left() + 2.0, vessel.center().y + 2.0),
            Pos2::new(vessel.right() - 2.0, vessel.center().y + 2.0),
        ],
        Stroke::new(1.5_f32, WORK_EMERALD),
    );
}

fn draw_centrifuge_portrait(painter: &egui::Painter, box_r: Rect, accent: Color32) {
    let c = box_r.center();
    let r = box_r.width().min(box_r.height()) * 0.34_f32;
    painter.circle_filled(c, r, Color32::from_rgb(16, 26, 36));
    painter.circle_stroke(c, r, Stroke::new(1.3_f32, accent));
    for k in 0..3 {
        let ang = k as f32 * (std::f32::consts::TAU / 3.0_f32);
        let p = c + Vec2::new(ang.cos(), ang.sin()) * (r * 0.56_f32);
        painter.line_segment([c, p], Stroke::new(1.3_f32, AMBER_BRIGHT));
        painter.circle_filled(p, 1.6_f32, accent);
    }
}

fn draw_mini_wave(painter: &egui::Painter, box_r: Rect, accent: Color32, tall_peak: bool) {
    let scr = Rect::from_min_max(
        Pos2::new(
            box_r.left() + box_r.width() * 0.44_f32,
            box_r.top() + 5.0_f32,
        ),
        Pos2::new(box_r.right() - 4.0_f32, box_r.bottom() - 5.0_f32),
    );
    painter.rect_filled(scr, Rounding::same(2.0), Color32::from_rgb(10, 20, 30));
    let peak_x = if tall_peak {
        scr.center().x + 1.0_f32
    } else {
        scr.center().x - 1.0_f32
    };
    painter.line_segment(
        [
            Pos2::new(scr.left() + 2.0_f32, scr.bottom() - 4.0_f32),
            Pos2::new(peak_x, scr.top() + 3.5_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
    painter.line_segment(
        [
            Pos2::new(peak_x, scr.top() + 3.5_f32),
            Pos2::new(scr.right() - 2.0_f32, scr.bottom() - 4.0_f32),
        ],
        Stroke::new(1.4_f32, accent),
    );
}
