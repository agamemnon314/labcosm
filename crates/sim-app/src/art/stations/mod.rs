mod common;
mod downstream;
mod support;
mod upstream;

use self::common::{
    build_station_ctx, draw_beacon_and_nameplate, draw_sample_tray_and_status, draw_station_chassis,
};
use eframe::egui::{self, Rect};
use sim_core::{EquipmentArchetype, StationView, WorldView};

pub(crate) fn draw_station(
    painter: &egui::Painter,
    cell_rect: Rect,
    view: &WorldView,
    station: &StationView,
    highlighted_by_dag: bool,
    now_secs: f64,
    subtick_alpha: f32,
) {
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
        EquipmentArchetype::Bioreactor => upstream::draw_bioreactor(painter, deck, &st, now_secs),
        EquipmentArchetype::BiosafetyCabinet => {
            upstream::draw_biosafety_cabinet(painter, deck, &st, now_secs);
        }
        EquipmentArchetype::MixerBench => upstream::draw_mixer_bench(painter, deck, &st, now_secs),
        EquipmentArchetype::Centrifuge => downstream::draw_centrifuge(painter, deck, &st, now_secs),
        EquipmentArchetype::ChromatographySkid => {
            downstream::draw_chromatography_skid(painter, deck, &st, now_secs);
        }
        EquipmentArchetype::QcAnalyzer => support::draw_qc_analyzer(painter, deck, &st, now_secs),
        EquipmentArchetype::ReportDesk => support::draw_report_desk(painter, deck, &st, now_secs),
        EquipmentArchetype::DiagnosticBench => {
            support::draw_diagnostic_bench(painter, deck, &st, now_secs);
        }
    }
    let tile = cell_rect.width() / f32::from(station.footprint_size.width.max(1));
    if tile >= 24.0 || st.is_running() || st.fault || st.under_repair || st.supply_interrupted {
        draw_beacon_and_nameplate(painter, deck, station, &st, now_secs);
    }
    draw_sample_tray_and_status(painter, &st, view, station, subtick_alpha);
}
