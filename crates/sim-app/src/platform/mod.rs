use crate::assets::CustomScenarioEntry;
use eframe::egui;
use sim_core::scenario::Scenario;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    WizardScenario,
    WorldSnapshot,
    AgentReplay,
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use native as imp;
#[cfg(target_arch = "wasm32")]
use web as imp;

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    imp::load_cjk_font_bytes()
}

pub fn load_custom_scenarios() -> Vec<CustomScenarioEntry> {
    imp::load_custom_scenarios()
}

pub fn save_custom_scenario(scenario: &Scenario) -> Result<String, String> {
    imp::save_custom_scenario(scenario)
}

pub fn delete_custom_scenario(id: &str) {
    imp::delete_custom_scenario(id);
}

pub fn trigger_open_json_dialog(ctx: &egui::Context, kind: ImportKind) {
    imp::trigger_open_json_dialog(ctx, kind);
}

pub fn poll_opened_json() -> Option<(ImportKind, Result<String, String>)> {
    imp::poll_opened_json()
}

pub fn save_json_dialog(default_name: &str, json_text: &str) -> Result<Option<String>, String> {
    imp::save_json_dialog(default_name, json_text)
}

pub fn can_quit_app() -> bool {
    imp::can_quit_app()
}
