use crate::ids::{ReagentId, SkillMask, TaskId, WorkerId};
use crate::job::{Job, JobDriver, PawnPather};
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_tray_capacity() -> u32 {
    1
}

/// Half-open on-duty window `[start_tick, end_tick)` inside a cyclic [`ShiftSchedule`] (`S12`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftWindow {
    pub start_tick: u64,
    pub end_tick: u64,
}

/// Deterministic cyclic shift/availability calendar (`RimWorld.Pawn_TimetableTracker` analog).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftSchedule {
    pub cycle_ticks: u64,
    pub on_duty: Vec<ShiftWindow>,
}

impl ShiftSchedule {
    #[must_use]
    pub fn is_on_duty(&self, now: SimTick) -> bool {
        if self.cycle_ticks == 0 || self.on_duty.is_empty() {
            return false;
        }
        let phase = now.0 % self.cycle_ticks;
        self.on_duty
            .iter()
            .any(|w| phase >= w.start_tick && phase < w.end_tick)
    }

    #[must_use]
    pub fn next_on_duty_tick(&self, now: SimTick) -> Option<SimTick> {
        if self.cycle_ticks == 0 || self.on_duty.is_empty() {
            return None;
        }
        if self.is_on_duty(now) {
            return Some(now);
        }
        let phase = now.0 % self.cycle_ticks;
        let min_delta = self
            .on_duty
            .iter()
            .filter(|w| w.start_tick < w.end_tick && w.end_tick <= self.cycle_ticks)
            .map(|w| {
                if w.start_tick > phase {
                    w.start_tick - phase
                } else {
                    self.cycle_ticks - phase + w.start_tick
                }
            })
            .min()?;
        Some(SimTick(now.0.saturating_add(min_delta)))
    }
}

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
    #[serde(default)]
    pub supervising: Vec<(TaskId, u16)>,
    pub pather: PawnPather,
    pub cur_job: Option<Job>,
    pub cur_driver: Option<JobDriver>,
    #[serde(default)]
    pub carried_reagents: BTreeMap<ReagentId, u32>,
}

impl WorkerState {
    #[must_use]
    pub fn is_on_duty(&self, now: SimTick) -> bool {
        self.shift.as_ref().is_none_or(|s| s.is_on_duty(now))
    }

    #[must_use]
    pub fn next_on_duty_tick(&self, now: SimTick) -> Option<SimTick> {
        match &self.shift {
            None => Some(now),
            Some(s) => s.next_on_duty_tick(now),
        }
    }

    #[must_use]
    pub fn carried_reagent_amount(&self, reagent_id: ReagentId) -> u32 {
        self.carried_reagents.get(&reagent_id).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn total_carried_reagents(&self) -> u32 {
        self.carried_reagents.values().copied().sum()
    }

    #[must_use]
    pub fn supervision_attention_permille(&self) -> u16 {
        self.supervising
            .iter()
            .fold(0u16, |acc, (_, permille)| acc.saturating_add(*permille))
    }

    #[must_use]
    pub fn active_attention_permille(&self) -> u16 {
        let job_att = self
            .cur_job
            .as_ref()
            .map_or(0, |job| job.lease.attention_permille);
        self.supervision_attention_permille()
            .saturating_add(job_att)
    }

    #[must_use]
    pub fn available_attention_permille(&self) -> u16 {
        1000u16.saturating_sub(self.active_attention_permille())
    }

    pub fn release_supervision(&mut self, task_id: TaskId) {
        self.supervising.retain(|(tid, _)| *tid != task_id);
    }
}
