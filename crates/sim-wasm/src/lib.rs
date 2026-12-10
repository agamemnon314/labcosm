#![forbid(unsafe_code)]
#![warn(clippy::too_many_lines)]

use sim_core::{
    Command, MAX_SAFE_SIM_TICK, PhysicalAction, ScenarioDef, SimTick, StationId, WorkerId, World,
    WorldIntervention,
};
use wasm_bindgen::prelude::*;

fn js_err(msg: impl Into<String>) -> JsValue {
    JsValue::from_str(&msg.into())
}

fn checked_js_tick(raw: f64) -> Result<SimTick, JsValue> {
    if !raw.is_finite() || raw < 0.0 || raw.fract() != 0.0 {
        return Err(js_err(format!(
            "invalid simulation tick {raw}: must be a non-negative finite integer"
        )));
    }
    if raw > (MAX_SAFE_SIM_TICK as f64) {
        return Err(js_err(format!(
            "simulation tick {raw} exceeds MAX_SAFE_SIM_TICK ({MAX_SAFE_SIM_TICK})"
        )));
    }
    SimTick::new(raw as u64).map_err(js_err)
}

#[wasm_bindgen]
pub struct WasmWorld {
    inner: World,
}

#[wasm_bindgen]
impl WasmWorld {
    #[wasm_bindgen(constructor)]
    pub fn from_scenario_json(scenario_json: &str) -> Result<WasmWorld, JsValue> {
        let scenario: ScenarioDef = serde_json::from_str(scenario_json)
            .map_err(|e| js_err(format!("scenario JSON parse error: {e}")))?;
        let world = World::new(scenario).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn physical_only(scenario_json: &str) -> Result<WasmWorld, JsValue> {
        let scenario: sim_core::PhysicalScenarioDef = serde_json::from_str(scenario_json)
            .map_err(|e| js_err(format!("physical blueprint parse error: {e}")))?;
        let inner = World::new_physical_only(scenario).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner })
    }

    pub fn default_s1() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s1_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s2() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s2_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s6() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s6_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s7() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s7_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s8() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s8_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s9() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s9_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s10_pipeline() -> Result<WasmWorld, JsValue> {
        let world =
            World::new(ScenarioDef::s10_pipeline_default()).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s10_backpressure() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s10_backpressure_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s11_1() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s11_1_task_graph_gpr_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s11_2() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s11_2_batch_and_cip_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s11_3() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s11_3_bioprocess_flagship_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s12() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s12_coop_shift_lab_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s13() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s13_multicell_bioreactor_lab_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s14() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s14_cleanroom_airlock_lab_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s15() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s15_cold_chain_and_sop_lab_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s16() -> Result<WasmWorld, JsValue> {
        let world = World::new(ScenarioDef::s16_gowning_and_fatigue_lab_default())
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s17() -> Result<WasmWorld, JsValue> {
        let world = World::new_physical_only(ScenarioDef::s17_physical().split().0)
            .map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn default_s20() -> Result<WasmWorld, JsValue> {
        let scenario: ScenarioDef =
            serde_json::from_str(include_str!("../../../scenarios/demos/s20_facilities.json"))
                .map_err(|e| js_err(format!("s20 scenario JSON parse error: {e}")))?;
        let world =
            World::new_physical_only(scenario.split().0).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn load_snapshot_json(snapshot_json: &str) -> Result<WasmWorld, JsValue> {
        let world = World::load_snapshot_json(snapshot_json).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn save_snapshot_json(&self) -> Result<String, JsValue> {
        self.inner
            .save_snapshot_json()
            .map_err(|e| js_err(e.to_string()))
    }

    pub fn try_replace_from_snapshot_json(&mut self, snapshot_json: &str) -> Result<(), JsValue> {
        self.inner
            .try_replace_from_snapshot_json(snapshot_json)
            .map_err(|e| js_err(e.to_string()))
    }

    pub fn apply_command_json(&mut self, cmd_json: &str) -> Result<String, JsValue> {
        let cmd: Command = serde_json::from_str(cmd_json)
            .map_err(|e| js_err(format!("command JSON parse error: {e}")))?;
        let outcome = self.inner.apply_command(cmd);
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn submit_action_json(&mut self, action_json: &str) -> Result<String, JsValue> {
        let action: PhysicalAction = serde_json::from_str(action_json)
            .map_err(|e| js_err(format!("physical action JSON parse error: {e}")))?;
        let outcome = self.inner.apply_command(Command::SubmitAction { action });
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn apply_intervention_json(&mut self, intervention_json: &str) -> Result<String, JsValue> {
        let intervention: WorldIntervention = serde_json::from_str(intervention_json)
            .map_err(|e| js_err(format!("intervention JSON parse error: {e}")))?;
        let outcome = self.inner.apply_intervention(intervention);
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn start_manual_check(
        &mut self,
        worker_id: u32,
        station_id: u32,
        duration_ticks: Option<u32>,
    ) -> Result<String, JsValue> {
        let outcome = self.inner.apply_command(Command::StartManualCheck {
            worker_id: WorkerId(worker_id),
            station_id: StationId(station_id),
            duration_ticks: duration_ticks.map(u64::from),
        });
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn step_tick(&mut self) -> u64 {
        self.inner.step_tick().0
    }

    pub fn advance_to(&mut self, target_tick: f64) -> Result<u64, JsValue> {
        let target = checked_js_tick(target_tick)?;
        self.inner
            .advance_to(target)
            .map_err(|e| js_err(e.to_string()))
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.inner.set_paused(paused);
    }

    pub fn view_json(&self) -> Result<String, JsValue> {
        let view = self.inner.view();
        serde_json::to_string(&view).map_err(|e| js_err(e.to_string()))
    }

    pub fn state_digest(&self) -> String {
        self.inner.state_digest()
    }
}
