mod common;
mod downstream;
mod support;
mod upstream;

use self::common::{
    build_station_ctx, draw_beacon_and_nameplate, draw_sample_tray_and_status, draw_station_chassis,
};
use super::{BONE, BRASS, INK, LIT, RIM, TEAL, part, plate};
use crate::camera::CameraProjection;
use eframe::egui::{self, Painter, Pos2, Rect, Vec2};
use sim_core::{EquipmentArchetype, StationView, WorldView};

pub(crate) fn draw_station(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    station: &StationView,
    highlighted_by_dag: bool,
    subtick_alpha: f32,
) {
    let cell_rect = proj.footprint_rect(station.footprint_pos, station.footprint_size);
    if !painter.clip_rect().intersects(cell_rect.expand(30.)) {
        return;
    }
    let st = build_station_ctx(cell_rect, view, station);
    let deck = draw_station_chassis(painter, &st, highlighted_by_dag, station.archetype);
    match station.archetype {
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
            super::utility_equipment::draw(painter, deck, station.archetype, st.accent)
        }
        EquipmentArchetype::Bioreactor => upstream::draw_bioreactor(painter, deck, &st),
        EquipmentArchetype::BiosafetyCabinet => {
            upstream::draw_biosafety_cabinet(painter, deck, &st);
        }
        EquipmentArchetype::MixerBench => upstream::draw_mixer_bench(painter, deck, &st),
        EquipmentArchetype::Centrifuge => downstream::draw_centrifuge(painter, deck, &st),
        EquipmentArchetype::ChromatographySkid => {
            downstream::draw_chromatography_skid(painter, deck, &st);
        }
        EquipmentArchetype::QcAnalyzer => support::draw_qc_analyzer(painter, deck, &st),
        EquipmentArchetype::ReportDesk => support::draw_report_desk(painter, deck, &st),
        EquipmentArchetype::DiagnosticBench => {
            support::draw_diagnostic_bench(painter, deck, &st);
        }
    }
    draw_beacon_and_nameplate(painter, deck, station, &st, proj.diagnostics);
    draw_sample_tray_and_status(painter, &st, view, station, subtick_alpha, proj.diagnostics);
}

fn rotor(p: &Painter, c: Pos2, u: f32, covered: bool) {
    for (r, col) in [(1., INK), (0.94, BONE), (0.82, RIM), (0.78, INK)] {
        p.circle_filled(c, u * r, col);
    }
    for i in 0..10 {
        let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 10.);
        if !covered {
            p.line_segment([c + d * u * 0.25, c + d * u * 0.64], (u * 0.20, RIM));
        }
        if u > 12. {
            p.circle_filled(c + d * u * 0.88, u * 0.042, INK);
        }
    }
    if covered {
        p.circle_filled(c, u * 0.71, egui::Color32::from_rgb(157, 157, 143));
        p.circle_stroke(c, u * 0.55, (u * 0.05, BONE));
    }
    p.circle_filled(c, u * 0.22, BRASS);
    p.circle_filled(c, u * 0.14, INK);
}

fn controls(p: &Painter, r: Rect, active: bool) {
    plate(p, r, INK);
    for (i, h) in [0.25, 0.5, 0.7, 0.3, 0.65, 0.5, 0.25, 0.2]
        .into_iter()
        .enumerate()
    {
        let col = if active {
            crate::theme::AUTO_CYAN
        } else {
            TEAL
        };
        p.rect_filled(
            part(r, 0.09 + i as f32 * 0.107, 0.88 - h, 0.057, h),
            0.,
            col,
        );
    }
}
