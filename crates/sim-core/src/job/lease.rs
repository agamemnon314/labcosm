use crate::ids::{SampleId, StationId, TaskId};
use crate::task::ReagentAmount;
use serde::{Deserialize, Serialize};

/// Unified multi-resource reservation lease held by one active [`super::Job`] (`S11.3+`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobLease {
    #[serde(default)]
    pub tasks: Vec<TaskId>,
    #[serde(default)]
    pub station: Option<StationId>,
    #[serde(default)]
    pub samples: Vec<SampleId>,
    #[serde(default)]
    pub reserved_reagents: Vec<ReagentAmount>,
    #[serde(default)]
    pub attention_permille: u16,
}
