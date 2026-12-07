use crate::ids::{JobDefId, JobId, SampleId, StationId, StorageSlotId, TaskId};
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Canonical JobDef ID for S1–S5 manual station inspection.
pub const JOB_DEF_MANUAL_CHECK: &str = "ManualStationCheck";
/// Canonical JobDef ID for S6 worker startup phase before autonomous station run.
pub const JOB_DEF_AUTONOMOUS_SETUP: &str = "AutonomousSelfCheckSetup";
/// Canonical JobDef ID for S8–S10 haul reagent/sample + load into station.
pub const JOB_DEF_SAMPLE_LOAD: &str = "SampleHaulAndLoad";
/// Canonical JobDef ID for S8–S10 unload from station output and return sample to home rack.
pub const JOB_DEF_SAMPLE_UNLOAD_RETURN: &str = "SampleUnloadAndReturn";
/// Canonical JobDef ID for S8–S9 mandatory safe-return of carried sample/reagent upon cancellation.
pub const JOB_DEF_SAFE_RETURN: &str = "SafeReturnCarriedMaterials";

/// Debug/inspector names for atomic Toils.
pub const TOIL_GOTO_INTERACTION: &str = "goto_interaction";
pub const TOIL_MANUAL_CHECK: &str = "manual_check";
pub const TOIL_AUTONOMOUS_SETUP: &str = "autonomous_setup";
pub const TOIL_GOTO_REAGENT: &str = "goto_reagent_stock";
pub const TOIL_PICKUP_REAGENT: &str = "pickup_reagent";
pub const TOIL_RETURN_REAGENT: &str = "return_reagent";
pub const TOIL_GOTO_SAMPLE: &str = "goto_sample";
pub const TOIL_PICKUP_SAMPLE: &str = "pickup_sample";
pub const TOIL_LOAD_SAMPLE: &str = "load_sample";
pub const TOIL_UNLOAD_SAMPLE: &str = "unload_sample";
pub const TOIL_GOTO_HOME_SLOT: &str = "goto_home_slot";
pub const TOIL_PLACE_SAMPLE: &str = "place_sample";

/// Completion / termination reason (mirrors `Verse.AI.JobCondition`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobCondition {
    Succeeded,
    Incompletable,
    ErroredPather,
    InterruptForced,
}

/// Completion trigger for a [`Toil`] (mirrors `Verse.AI.ToilCompleteMode`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToilCompleteMode {
    Delay,
    PatherArrival,
    Instant,
}

/// Authoritative world-mutation hook executed when an `Instant` or `Delay` toil finishes.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToilAction {
    #[default]
    None,
    PickupReagent {
        amount: u32,
    },
    ReturnReagent {
        amount: u32,
    },
    PickupSample {
        sample_id: SampleId,
        from_station_output: Option<StationId>,
    },
    LoadSampleAndStart {
        sample_id: SampleId,
        station_id: StationId,
        consume_reagent: u32,
    },
    UnloadSampleFromOutput {
        sample_id: SampleId,
        station_id: StationId,
    },
    PlaceSampleHome {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
}

/// One atomic action step inside a [`JobDriver`] (mirrors `Verse.AI.Toil`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toil {
    pub debug_name: String,
    pub complete_mode: ToilCompleteMode,
    pub default_duration: u64,
    pub target_station: StationId,
    #[serde(default)]
    pub target_pos: Option<GridPos>,
    #[serde(default)]
    pub action: ToilAction,
}

/// Concrete work instance assigned to a worker (mirrors `Verse.AI.Job`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub def_id: JobDefId,
    pub task_id: Option<TaskId>,
    pub target_station: StationId,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
    pub start_tick: SimTick,
    #[serde(default)]
    pub sample_id: Option<SampleId>,
    #[serde(default)]
    pub reagent_reserved: u32,
    #[serde(default)]
    pub reagent_cost: u32,
}

/// Single-cell-per-tick deterministic movement follower (mirrors `Verse.AI.Pawn_PathFollower`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PawnPather {
    pub moving: bool,
    pub destination: Option<GridPos>,
    pub remaining_steps: VecDeque<GridPos>,
}

impl PawnPather {
    #[must_use]
    pub fn idle() -> Self {
        Self {
            moving: false,
            destination: None,
            remaining_steps: VecDeque::new(),
        }
    }

    pub fn start_path(&mut self, dest: GridPos, steps: Vec<GridPos>) {
        if steps.is_empty() {
            self.stop_dead();
            return;
        }
        self.moving = true;
        self.destination = Some(dest);
        self.remaining_steps = VecDeque::from(steps);
    }

    pub fn stop_dead(&mut self) {
        self.moving = false;
        self.destination = None;
        self.remaining_steps.clear();
    }

    /// Advances movement by 1 cell (`1 tick / cell`).
    /// Returns `true` on the tick when the worker steps onto its final destination cell.
    pub fn pather_tick(&mut self, worker_pos: &mut GridPos) -> bool {
        if !self.moving {
            return false;
        }
        if let Some(next_cell) = self.remaining_steps.pop_front() {
            *worker_pos = next_cell;
        }
        if self.remaining_steps.is_empty() || self.destination == Some(*worker_pos) {
            self.stop_dead();
            return true;
        }
        false
    }
}

/// Stateful per-job execution cursor (mirrors `Verse.AI.JobDriver`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobDriver {
    pub job_id: JobId,
    pub toils: Vec<Toil>,
    pub cur_toil_index: Option<usize>,
    pub ticks_left_this_toil: u64,
    pub ticks_spent_this_toil: u64,
    pub start_tick: SimTick,
    /// Tick at which the current toil became active; prevents same-tick arrival + delay overlap.
    pub toil_started_tick: SimTick,
    pub ended: bool,
}

impl JobDriver {
    /// Initializes a driver with its toil list and primes the first toil (mirrors `SetupToils` + `ReadyForNextToil`).
    #[must_use]
    pub fn start(job: &Job, toils: Vec<Toil>) -> Self {
        let first_duration = toils.first().map_or(0, |t| t.default_duration);
        let cur_toil_index = if toils.is_empty() { None } else { Some(0) };
        Self {
            job_id: job.id,
            toils,
            cur_toil_index,
            ticks_left_this_toil: first_duration,
            ticks_spent_this_toil: 0,
            start_tick: job.start_tick,
            toil_started_tick: job.start_tick,
            ended: false,
        }
    }

    #[must_use]
    pub fn cur_toil(&self) -> Option<&Toil> {
        self.cur_toil_index.and_then(|idx| self.toils.get(idx))
    }

    /// Advances from the current toil to the next one (`ReadyForNextToil`).
    pub fn advance_to_next_toil(&mut self, now: SimTick) -> Option<JobCondition> {
        let Some(idx) = self.cur_toil_index else {
            return Some(JobCondition::Succeeded);
        };
        let next_idx = idx + 1;
        if next_idx < self.toils.len() {
            self.cur_toil_index = Some(next_idx);
            self.ticks_left_this_toil = self.toils[next_idx].default_duration;
            self.ticks_spent_this_toil = 0;
            self.toil_started_tick = now;
            None
        } else {
            self.cur_toil_index = None;
            Some(JobCondition::Succeeded)
        }
    }

    /// Mirrors `JobDriver.Notify_PatherArrived`: advances if current toil awaits `PatherArrival`.
    pub fn notify_pather_arrived(&mut self, now: SimTick) -> Option<JobCondition> {
        if self.ended {
            return None;
        }
        if self
            .cur_toil()
            .is_some_and(|t| t.complete_mode == ToilCompleteMode::PatherArrival)
        {
            self.advance_to_next_toil(now)
        } else {
            None
        }
    }

    /// Executes one fixed `DriverTick` at simulation tick `now`.
    /// For `Delay` toils, strictly preserves half-open `[toil_started_tick, toil_started_tick + D)`
    /// intervals by charging work ticks only when `now > toil_started_tick`.
    pub fn driver_tick(
        &mut self,
        now: SimTick,
    ) -> Option<(Option<ToilAction>, Option<JobCondition>)> {
        if self.ended {
            return None;
        }
        let Some(idx) = self.cur_toil_index else {
            return Some((None, Some(JobCondition::Succeeded)));
        };
        let Some(toil) = self.toils.get(idx) else {
            return Some((None, Some(JobCondition::Succeeded)));
        };

        match toil.complete_mode {
            ToilCompleteMode::PatherArrival => {
                self.ticks_spent_this_toil = self.ticks_spent_this_toil.saturating_add(1);
                None
            }
            ToilCompleteMode::Instant => {
                let act = toil.action;
                let cond = self.advance_to_next_toil(now);
                Some((Some(act), cond))
            }
            ToilCompleteMode::Delay => {
                if now <= self.toil_started_tick {
                    return None;
                }
                self.ticks_left_this_toil = self.ticks_left_this_toil.saturating_sub(1);
                self.ticks_spent_this_toil = self.ticks_spent_this_toil.saturating_add(1);
                if self.ticks_left_this_toil == 0 {
                    let act = toil.action;
                    let cond = self.advance_to_next_toil(now);
                    Some((Some(act), cond))
                } else {
                    None
                }
            }
        }
    }
}
