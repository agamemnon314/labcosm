use crate::ids::{FamilyId, ReagentId, SampleId, SkillMask, StationId};
use crate::material::FollowupStep;
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

fn default_worker_count() -> u8 {
    1
}

fn default_attention_permille() -> u16 {
    1000
}

fn default_unload_ticks() -> u64 {
    1
}

fn default_batch_units() -> u32 {
    1
}

/// Dimension 1: Physical facility / workbench binding for an atomic task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FacilityTarget {
    /// No station reservation required (e.g., report writing, remote review).
    Unbound {
        #[serde(default)]
        work_pos: Option<GridPos>,
    },
    /// Bound to one specific station.
    Station { station_id: StationId },
    /// Bound to any available station from an ordered candidate pool (`Alternative`).
    CandidateStations { station_ids: Vec<StationId> },
}

impl Default for FacilityTarget {
    fn default() -> Self {
        Self::Unbound { work_pos: None }
    }
}

/// Whether completing autonomous processing releases the station immediately or blocks until output unload.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationHoldPolicy {
    #[default]
    ReleaseOnEnd,
    HoldUntilOutputCleared,
}

/// Functional role of an atomic task at its target station (`S11.2+`) or room (`S14+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacilityRole {
    #[default]
    Process,
    CleanInPlace,
    RoomSanitize,
}

/// Batch capacity demand & `[MBS+TW]` formation threshold (`S11.2+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchDemand {
    #[serde(default = "default_batch_units")]
    pub units: u32,
    #[serde(default = "default_batch_units")]
    pub min_batch_units: u32,
    #[serde(default)]
    pub max_wait_ticks: Option<u64>,
}

impl Default for BatchDemand {
    fn default() -> Self {
        Self {
            units: 1,
            min_batch_units: 1,
            max_wait_ticks: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacilitySpec {
    #[serde(default)]
    pub target: FacilityTarget,
    #[serde(default)]
    pub hold_policy: StationHoldPolicy,
    #[serde(default)]
    pub family_id: Option<FamilyId>,
    #[serde(default)]
    pub role: FacilityRole,
    #[serde(default)]
    pub batch: BatchDemand,
}

/// Dimension 2: Personnel headcount, skill mask, and cognitive attention demand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonnelSpec {
    #[serde(default = "default_worker_count")]
    pub worker_count: u8,
    #[serde(default = "SkillMask::all")]
    pub required_skills: SkillMask,
    #[serde(default = "default_attention_permille")]
    pub attention_permille: u16,
}

impl Default for PersonnelSpec {
    fn default() -> Self {
        Self {
            worker_count: 1,
            required_skills: SkillMask::ALL,
            attention_permille: 1000,
        }
    }
}

/// Typed reagent quantity for consumption or production.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReagentAmount {
    pub reagent_id: ReagentId,
    pub amount: u32,
}

/// Dimension 3: Tracked sample flow attached to an atomic task.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SampleFlowSpec {
    #[default]
    None,
    Single {
        sample_id: SampleId,
        #[serde(default)]
        source_station: Option<StationId>,
        #[serde(default)]
        followup: Option<FollowupStep>,
    },
}

/// Dimension 3: Non-renewable consumables consumed/produced plus tracked samples.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialSpec {
    #[serde(default)]
    pub consumes: Vec<ReagentAmount>,
    #[serde(default)]
    pub produces: Vec<ReagentAmount>,
    #[serde(default)]
    pub sample_flow: SampleFlowSpec,
}

/// How an active task behaves if preempted or cancelled.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptPolicy {
    #[default]
    NonPreemptive,
    PreemptResume,
    AbortWithCleanup,
}

/// Dimension 4: Hands-on, autonomous, release, and due timing contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSpec {
    pub work_ticks: u64,
    #[serde(default)]
    pub auto_ticks: u64,
    #[serde(default = "default_unload_ticks")]
    pub unload_ticks: u64,
    #[serde(default)]
    pub release_tick: SimTick,
    #[serde(default)]
    pub due_tick: Option<SimTick>,
    #[serde(default)]
    pub interrupt_policy: InterruptPolicy,
}

impl Default for TimeSpec {
    fn default() -> Self {
        Self {
            work_ticks: 1,
            auto_ticks: 0,
            unload_ticks: 1,
            release_tick: SimTick(0),
            due_tick: None,
            interrupt_policy: InterruptPolicy::NonPreemptive,
        }
    }
}

/// Dimension 5: Deterministic 64-bit integer cost rates (in milli-currency units).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostSpec {
    #[serde(default)]
    pub fixed_cost_milli: i64,
    #[serde(default)]
    pub facility_rate_milli_per_tick: i64,
    #[serde(default)]
    pub labor_rate_milli_per_tick: i64,
    #[serde(default)]
    pub tardiness_penalty_milli_per_tick: i64,
    #[serde(default)]
    pub priority: i32,
}

/// Deterministic accrued cost breakdown per node and rolled up to ancestors/world (`R2` in `task/graph.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskCostBreakdown {
    pub fixed_cost_milli: i64,
    pub facility_cost_milli: i64,
    pub labor_cost_milli: i64,
    pub material_cost_milli: i64,
    pub tardiness_cost_milli: i64,
    pub window_penalty_milli: i64,
}

impl TaskCostBreakdown {
    #[must_use]
    pub fn total_milli(&self) -> i64 {
        self.fixed_cost_milli
            .saturating_add(self.facility_cost_milli)
            .saturating_add(self.labor_cost_milli)
            .saturating_add(self.material_cost_milli)
            .saturating_add(self.tardiness_cost_milli)
            .saturating_add(self.window_penalty_milli)
    }

    pub fn add_assign(&mut self, other: &Self) {
        self.fixed_cost_milli = self.fixed_cost_milli.saturating_add(other.fixed_cost_milli);
        self.facility_cost_milli = self
            .facility_cost_milli
            .saturating_add(other.facility_cost_milli);
        self.labor_cost_milli = self.labor_cost_milli.saturating_add(other.labor_cost_milli);
        self.material_cost_milli = self
            .material_cost_milli
            .saturating_add(other.material_cost_milli);
        self.tardiness_cost_milli = self
            .tardiness_cost_milli
            .saturating_add(other.tardiness_cost_milli);
        self.window_penalty_milli = self
            .window_penalty_milli
            .saturating_add(other.window_penalty_milli);
    }
}

/// Full 5-dimensional resource & cost specification of an indivisible [`super::TaskNode::Atomic`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtomicTaskSpec {
    #[serde(default)]
    pub facility: FacilitySpec,
    #[serde(default)]
    pub personnel: PersonnelSpec,
    #[serde(default)]
    pub material: MaterialSpec,
    #[serde(default)]
    pub time: TimeSpec,
    #[serde(default)]
    pub cost: CostSpec,
}

impl AtomicTaskSpec {
    #[must_use]
    pub fn nominal_min_duration(&self) -> u64 {
        self.time
            .work_ticks
            .saturating_add(self.time.auto_ticks)
            .max(1)
    }

    #[must_use]
    pub fn primary_station_hint(&self) -> Option<StationId> {
        match &self.facility.target {
            FacilityTarget::Unbound { .. } => None,
            FacilityTarget::Station { station_id } => Some(*station_id),
            FacilityTarget::CandidateStations { station_ids } => station_ids.first().copied(),
        }
    }

    #[must_use]
    pub fn candidate_stations(&self) -> &[StationId] {
        match &self.facility.target {
            FacilityTarget::Unbound { .. } => &[],
            FacilityTarget::Station { station_id } => std::slice::from_ref(station_id),
            FacilityTarget::CandidateStations { station_ids } => station_ids.as_slice(),
        }
    }
}
