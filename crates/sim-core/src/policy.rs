use crate::hash::StateHash;
use crate::ids::{MaterialId, RecipeId, StationId};
use crate::jobs::OrderPriority;
use crate::scenario::StationKind;
use crate::spatial::GridPos;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoRestockRule {
    pub material_id: MaterialId,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub trigger_at_or_below: u64,
    pub order_qty: u64,
    #[serde(default)]
    pub lead_time_ms: u64,
    #[serde(default = "default_one_u8")]
    pub max_pending: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklogStandbyRule {
    pub station_kind: StationKind,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub activate_at_backlog: u16,
    #[serde(default)]
    pub drain_at_or_below: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirtyCleaningBoostRule {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_two_u16")]
    pub trigger_dirty_count: u16,
}

impl DirtyCleaningBoostRule {
    pub fn is_default(&self) -> bool {
        !self.enabled && self.trigger_dirty_count == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandingPolicySet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto_restock: Vec<AutoRestockRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backlog_standby: Vec<BacklogStandbyRule>,
    #[serde(default, skip_serializing_if = "DirtyCleaningBoostRule::is_default")]
    pub dirty_cleaning_boost: DirtyCleaningBoostRule,
}

impl StandingPolicySet {
    pub fn is_empty(&self) -> bool {
        self.auto_restock.is_empty()
            && self.backlog_standby.is_empty()
            && self.dirty_cleaning_boost.is_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScheduledIncidentDef {
    InjectStationFault {
        at_ms: SimTime,
        station_id: StationId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        auto_repair_after_ms: Option<u64>,
        reason_zh: String,
    },
    ArriveOrder {
        at_ms: SimTime,
        order_code: String,
        recipe_id: RecipeId,
        priority: OrderPriority,
    },
    SupplyDelivery {
        at_ms: SimTime,
        material_id: MaterialId,
        quantity: u64,
    },
}

impl ScheduledIncidentDef {
    pub fn at_ms(&self) -> SimTime {
        match self {
            Self::InjectStationFault { at_ms, .. }
            | Self::ArriveOrder { at_ms, .. }
            | Self::SupplyDelivery { at_ms, .. } => *at_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioDiagnostic {
    pub severity: String,
    pub code: String,
    pub message_zh: String,
    pub hint_zh: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<GridPos>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioValidationReport {
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_hash: Option<StateHash>,
    pub diagnostics: Vec<ScenarioDiagnostic>,
}

fn default_true() -> bool {
    true
}

fn default_one_u8() -> u8 {
    1
}

fn default_two_u16() -> u16 {
    2
}
