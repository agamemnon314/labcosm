use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Institutional and safety rule toggles configurable per scenario (`S20.6` Layer 2).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstitutionProfile {
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enforce_skills: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enforce_credentials: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enforce_cleanliness: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub enforce_thermal_compromise: bool,
}

impl Default for InstitutionProfile {
    fn default() -> Self {
        Self {
            enforce_skills: true,
            enforce_credentials: true,
            enforce_cleanliness: true,
            enforce_thermal_compromise: true,
        }
    }
}

impl InstitutionProfile {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        self.enforce_skills
            && self.enforce_credentials
            && self.enforce_cleanliness
            && self.enforce_thermal_compromise
    }
}

/// Management and shift-schedule policy toggles for direct physical actions (`S20.6` Layer 3).
///
/// `WorkflowRuntime` always honors shift windows and fatigue hysteresis for task dispatch.
/// These flags control whether direct `PhysicalAction` commands are also gated by shift/fatigue.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulePolicy {
    #[serde(default, skip_serializing_if = "is_false")]
    pub enforce_shift_on_physical_actions: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub enforce_fatigue_rest_on_physical_actions: bool,
}

impl SchedulePolicy {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        !self.enforce_shift_on_physical_actions && !self.enforce_fatigue_rest_on_physical_actions
    }
}
