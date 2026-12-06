#![forbid(unsafe_code)]

use sim_core::{
    AuthorityLevel, Command, CommandLogFile, MAX_SAFE_SIM_TIME_MS, Scenario, ScenarioDiagnostic,
    ScenarioValidationReport, SimTime, Snapshot, World,
};
use wasm_bindgen::prelude::*;

fn js_err(msg: impl Into<String>) -> JsValue {
    JsValue::from_str(&msg.into())
}

fn checked_js_ms(raw: f64) -> Result<SimTime, JsValue> {
    if !raw.is_finite() || raw < 0.0 || raw.fract() != 0.0 {
        return Err(js_err(format!(
            "invalid simulation time {raw}: must be a non-negative finite integer"
        )));
    }
    if raw > (MAX_SAFE_SIM_TIME_MS as f64) {
        return Err(js_err(format!(
            "simulation time {raw} exceeds MAX_SAFE_SIM_TIME_MS ({MAX_SAFE_SIM_TIME_MS})"
        )));
    }
    SimTime::new(raw as u64).map_err(js_err)
}

#[wasm_bindgen]
pub struct WasmWorld {
    inner: World,
}

#[wasm_bindgen]
impl WasmWorld {
    #[wasm_bindgen(constructor)]
    pub fn from_scenario_json(scenario_json: &str) -> Result<WasmWorld, JsValue> {
        let scenario: Scenario = serde_json::from_str(scenario_json)
            .map_err(|e| js_err(format!("scenario JSON parse error: {e}")))?;
        let world = World::new(scenario).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn from_snapshot_json(snapshot_json: &str) -> Result<WasmWorld, JsValue> {
        let snap: Snapshot = serde_json::from_str(snapshot_json)
            .map_err(|e| js_err(format!("snapshot JSON parse error: {e}")))?;
        let world = World::restore(snap).map_err(|e| js_err(e.to_string()))?;
        Ok(Self { inner: world })
    }

    pub fn advance_to(&mut self, target_ms: f64) -> Result<String, JsValue> {
        let target = checked_js_ms(target_ms)?;
        let report = self
            .inner
            .advance_to(target)
            .map_err(|e| js_err(e.to_string()))?;
        serde_json::to_string(&report).map_err(|e| js_err(e.to_string()))
    }

    pub fn advance_next_event(&mut self) -> Result<String, JsValue> {
        let report_opt = self
            .inner
            .advance_next_event()
            .map_err(|e| js_err(e.to_string()))?;
        serde_json::to_string(&report_opt).map_err(|e| js_err(e.to_string()))
    }

    pub fn apply_command_json(&mut self, command_json: &str) -> Result<String, JsValue> {
        let cmd: Command = serde_json::from_str(command_json)
            .map_err(|e| js_err(format!("command JSON parse error: {e}")))?;
        let outcome = self
            .inner
            .apply_command_now(cmd)
            .map_err(|e| js_err(e.to_string()))?;
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn apply_ui_command_json(&mut self, command_json: &str) -> Result<String, JsValue> {
        let cmd: Command = serde_json::from_str(command_json)
            .map_err(|e| js_err(format!("command JSON parse error: {e}")))?;
        let authority = if matches!(cmd, Command::SetGodMode { .. }) || self.inner.god_mode() {
            AuthorityLevel::DirectorGodMode
        } else {
            AuthorityLevel::AgentPolicy
        };
        let outcome = self
            .inner
            .apply_command_checked(cmd, authority)
            .map_err(|e| js_err(e.to_string()))?;
        serde_json::to_string(&outcome).map_err(|e| js_err(e.to_string()))
    }

    pub fn legal_actions_json(&self, as_agent_only: bool) -> Result<String, JsValue> {
        let auth = if as_agent_only || !self.inner.god_mode() {
            AuthorityLevel::AgentPolicy
        } else {
            AuthorityLevel::DirectorGodMode
        };
        let space = self.inner.legal_actions(auth);
        serde_json::to_string(&space).map_err(|e| js_err(e.to_string()))
    }

    pub fn export_scenario_json(
        &self,
        scenario_id: &str,
        name_zh: &str,
    ) -> Result<String, JsValue> {
        let sc = self
            .inner
            .export_as_scenario(scenario_id.to_string(), name_zh.to_string());
        serde_json::to_string_pretty(&sc).map_err(|e| js_err(e.to_string()))
    }

    pub fn view_json(&self) -> Result<String, JsValue> {
        let view = self.inner.view();
        serde_json::to_string(&view).map_err(|e| js_err(e.to_string()))
    }

    pub fn snapshot_json(&self) -> Result<String, JsValue> {
        let snap = self.inner.snapshot().map_err(|e| js_err(e.to_string()))?;
        serde_json::to_string(&snap).map_err(|e| js_err(e.to_string()))
    }

    /// Transactional snapshot import: leaves `self.inner` intact on any parse/validation error.
    pub fn import_snapshot_json(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        let snap: Snapshot = serde_json::from_str(snapshot_json)
            .map_err(|e| js_err(format!("snapshot JSON parse error: {e}")))?;
        let candidate = World::restore(snap).map_err(|e| js_err(e.to_string()))?;
        self.inner = candidate;
        self.view_json()
    }

    pub fn command_log_json(&self) -> Result<String, JsValue> {
        let log = self.inner.command_log();
        serde_json::to_string(&log).map_err(|e| js_err(e.to_string()))
    }

    pub fn state_hash(&self) -> String {
        self.inner.state_hash().0
    }

    pub fn now_ms(&self) -> f64 {
        self.inner.now().as_u64() as f64
    }

    pub fn fork_world(&self) -> WasmWorld {
        Self {
            inner: self.inner.fork(),
        }
    }
}

#[wasm_bindgen]
pub fn replay_scenario_json(
    scenario_json: &str,
    command_log_json: &str,
    until_ms: f64,
) -> Result<String, JsValue> {
    let scenario: Scenario = serde_json::from_str(scenario_json)
        .map_err(|e| js_err(format!("scenario JSON parse error: {e}")))?;
    let log: CommandLogFile = serde_json::from_str(command_log_json)
        .map_err(|e| js_err(format!("command log JSON parse error: {e}")))?;
    let target = checked_js_ms(until_ms)?;
    let (_w, report) =
        World::replay_from_scenario(scenario, &log, target).map_err(|e| js_err(e.to_string()))?;
    serde_json::to_string(&report).map_err(|e| js_err(e.to_string()))
}

#[wasm_bindgen]
pub fn compare_branches_json(
    snapshot_json: &str,
    branch_a_name: &str,
    branch_a_log_json: &str,
    branch_b_name: &str,
    branch_b_log_json: &str,
    until_ms: f64,
) -> Result<String, JsValue> {
    let snap: Snapshot = serde_json::from_str(snapshot_json)
        .map_err(|e| js_err(format!("snapshot JSON parse error: {e}")))?;
    let log_a: CommandLogFile = serde_json::from_str(branch_a_log_json)
        .map_err(|e| js_err(format!("branch A command log JSON parse error: {e}")))?;
    let log_b: CommandLogFile = serde_json::from_str(branch_b_log_json)
        .map_err(|e| js_err(format!("branch B command log JSON parse error: {e}")))?;
    let target = checked_js_ms(until_ms)?;
    let report =
        World::compare_branches(snap, branch_a_name, &log_a, branch_b_name, &log_b, target)
            .map_err(|e| js_err(e.to_string()))?;
    serde_json::to_string(&report).map_err(|e| js_err(e.to_string()))
}

#[wasm_bindgen]
pub fn validate_scenario_json(scenario_json: &str) -> Result<String, JsValue> {
    let report = match serde_json::from_str::<Scenario>(scenario_json) {
        Ok(sc) => sc.validate_report(),
        Err(e) => ScenarioValidationReport {
            valid: false,
            scenario_hash: None,
            diagnostics: vec![ScenarioDiagnostic {
                severity: "error".to_string(),
                code: "JSON_PARSE_ERROR".to_string(),
                message_zh: format!("剧本 JSON 解析失败: {e}"),
                hint_zh: "检查字段格式、类型或枚举名是否正确。".to_string(),
                entity_id: None,
                pos: None,
            }],
        },
    };
    serde_json::to_string(&report).map_err(|e| js_err(e.to_string()))
}
