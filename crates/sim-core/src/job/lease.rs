use crate::ids::{SampleId, StationId};
use crate::material::ReagentAmount;
use serde::{Deserialize, Serialize};

/// Unified multi-resource reservation lease held by one active [`super::Job`] (`S11.3+`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobLease {
    /// Immutable physical load plan, computed before the first pickup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub batch_members: Vec<crate::BatchMemberRun>,
    #[serde(default)]
    pub station: Option<StationId>,
    #[serde(default)]
    pub samples: Vec<SampleId>,
    #[serde(default)]
    pub reserved_reagents: Vec<ReagentAmount>,
    #[serde(default)]
    pub attention_permille: u16,
}
