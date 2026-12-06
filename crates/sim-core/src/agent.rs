use crate::ids::{MaterialId, RecipeId};
use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandDomain {
    Policy,
    Director,
    Meta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityLevel {
    /// Operational manager / external AI agent: only CommandDomain::Policy allowed.
    AgentPolicy,
    /// Sandbox director with God Mode unlocked: Policy + Director + Meta allowed.
    DirectorGodMode,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAffordance {
    pub action_key: String,
    pub domain: CommandDomain,
    pub allowed: bool,
    pub reason_code: String,
    pub reason_zh: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalActionSpace {
    pub authority: AuthorityLevel,
    pub god_mode_active: bool,
    pub god_mode_tainted: bool,
    pub entity_affordances: BTreeMap<String, Vec<ActionAffordance>>,
    pub available_recipe_ids: Vec<RecipeId>,
    pub available_material_ids: Vec<MaterialId>,
    pub global_actions: Vec<ActionAffordance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentScorecard {
    pub now_ms: SimTime,
    pub completed_orders: usize,
    pub total_orders: usize,
    pub in_progress_orders: usize,
    pub blocked_orders: usize,
    pub mean_completed_cycle_ms: Option<u64>,
    pub total_worker_slack_count: u32,
    pub pending_dirty_stations: usize,
    pub god_mode_tainted: bool,
}
