use crate::catalog::{CleanroomGown, FatigueStage, RoomZoneKind, WorkerRole};
use crate::ids::{ProcessId, ReagentId, SkillMask, WorkerId};
use crate::job::{Job, JobDriver, PawnPather};
use crate::scenario::GridPos;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_tray_capacity() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Deterministic cleanroom gowning and piecewise integer fatigue parameters (`S16+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerErgonomics {
    #[serde(default)]
    pub initial_fatigue_permille: u16,
    pub work_fatigue_per_tick_permille: u16,
    pub move_fatigue_per_tick_permille: u16,
    #[serde(default)]
    pub sterile_suit_fatigue_bonus_permille: u16,
    pub idle_recovery_per_tick_permille: u16,
    pub rest_room_recovery_per_tick_permille: u16,
    pub rest_threshold_permille: u16,
    pub resume_threshold_permille: u16,
    #[serde(default = "default_true")]
    pub enforce_cleanroom_gown: bool,
}

impl WorkerErgonomics {
    pub fn validate_bounds(&self) -> Result<(), String> {
        if self.initial_fatigue_permille > 1000 {
            return Err(format!(
                "initial_fatigue_permille {} exceeds 1000",
                self.initial_fatigue_permille
            ));
        }
        if self.work_fatigue_per_tick_permille > 1000
            || self.move_fatigue_per_tick_permille > 1000
            || self.sterile_suit_fatigue_bonus_permille > 1000
        {
            return Err("per-tick fatigue rates must not exceed 1000‰".to_owned());
        }
        if self.idle_recovery_per_tick_permille == 0 || self.idle_recovery_per_tick_permille > 1000
        {
            return Err(format!(
                "idle_recovery_per_tick_permille {} must be in 1..=1000",
                self.idle_recovery_per_tick_permille
            ));
        }
        if self.rest_room_recovery_per_tick_permille < self.idle_recovery_per_tick_permille
            || self.rest_room_recovery_per_tick_permille > 1000
        {
            return Err(format!(
                "rest_room_recovery_per_tick_permille {} must be in {}..=1000",
                self.rest_room_recovery_per_tick_permille, self.idle_recovery_per_tick_permille
            ));
        }
        if self.rest_threshold_permille == 0 || self.rest_threshold_permille > 1000 {
            return Err(format!(
                "rest_threshold_permille {} must be in 1..=1000",
                self.rest_threshold_permille
            ));
        }
        if self.resume_threshold_permille >= self.rest_threshold_permille {
            return Err(format!(
                "resume_threshold_permille {} must be < rest_threshold_permille {}",
                self.resume_threshold_permille, self.rest_threshold_permille
            ));
        }
        Ok(())
    }
}

/// Edge transition emitted by [`WorkerState::tick_fatigue`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FatigueTickOutcome {
    Unchanged,
    StartedRest,
    Recovered,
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

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GownTransition {
    pub target: CleanroomGown,
    pub ticks_left: u16,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WorkerTickActivity {
    Waiting,
    Moving,
    Working,
    Supervising,
    Idle,
}

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    #[serde(default)]
    pub training: TrainingProfile,
    #[serde(default)]
    pub load_experience_ticks: u64,
    pub id: WorkerId,
    pub name: String,
    #[serde(default, skip_serializing_if = "WorkerRole::is_default")]
    pub role: WorkerRole,
    pub pos: GridPos,
    #[serde(default = "SkillMask::all")]
    pub skills: SkillMask,
    #[serde(default = "default_tray_capacity")]
    pub tray_capacity: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<ShiftSchedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ergonomics: Option<WorkerErgonomics>,
    #[serde(default, skip_serializing_if = "CleanroomGown::is_default")]
    pub gown: CleanroomGown,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gown_transition: Option<GownTransition>,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub fatigue_permille: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub recovering_fatigue: bool,
    #[serde(default)]
    pub supervising: Vec<(ProcessId, u16)>,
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
    pub fn is_available_for_work(&self, now: SimTick) -> bool {
        self.is_on_duty(now)
            && !self.recovering_fatigue
            && !(self.cur_job.is_none() && self.pather.moving)
    }

    #[must_use]
    pub fn resume_threshold_permille(&self) -> u16 {
        self.ergonomics.map_or(0, |e| e.resume_threshold_permille)
    }

    #[must_use]
    pub fn rest_threshold_permille(&self) -> u16 {
        self.ergonomics.map_or(1000, |e| e.rest_threshold_permille)
    }

    #[must_use]
    pub fn fatigue_stage(&self) -> FatigueStage {
        FatigueStage::from_permille(self.fatigue_permille, self.rest_threshold_permille())
    }

    #[must_use]
    pub fn next_on_duty_tick(&self, now: SimTick) -> Option<SimTick> {
        match &self.shift {
            None => Some(now),
            Some(s) => s.next_on_duty_tick(now),
        }
    }

    pub fn init_ergonomics(&mut self, initial_room_kind: Option<RoomZoneKind>) {
        let Some(ergo) = self.ergonomics else {
            return;
        };
        self.fatigue_permille = ergo.initial_fatigue_permille.min(1000);
        self.recovering_fatigue = self.fatigue_permille >= ergo.rest_threshold_permille;
        self.gown = if ergo.enforce_cleanroom_gown {
            initial_room_kind.map_or(CleanroomGown::LabCoat, RoomZoneKind::required_gown)
        } else {
            CleanroomGown::LabCoat
        };
        self.gown_transition = None;
    }

    pub fn on_enter_room_gowning(
        &mut self,
        room_kind: RoomZoneKind,
    ) -> Option<(CleanroomGown, CleanroomGown, u16)> {
        if !self.ergonomics.is_some_and(|e| e.enforce_cleanroom_gown) {
            return None;
        }
        let req = room_kind.required_gown();
        let (target, extra) = if req.rank() > self.gown.rank() {
            (req, CleanroomGown::upgrade_ticks(self.gown, req))
        } else if matches!(
            room_kind,
            RoomZoneKind::OfficeRest | RoomZoneKind::ChangingRoom
        ) && self.gown.rank() > 0
        {
            (
                CleanroomGown::LabCoat,
                CleanroomGown::degown_to_lab_coat_ticks(self.gown),
            )
        } else {
            return None;
        };
        let old = self.gown;
        if extra == 0 {
            self.gown = target;
        } else {
            self.gown_transition = Some(GownTransition {
                target,
                ticks_left: extra,
            });
        }
        Some((old, target, extra))
    }

    pub fn gowning_ticks_left(&self) -> u16 {
        self.gown_transition.map_or(0, |t| t.ticks_left)
    }

    pub fn tick_gowning_dwell(&mut self) {
        if let Some(t) = &mut self.gown_transition {
            t.ticks_left = t.ticks_left.saturating_sub(1);
            if t.ticks_left == 0 {
                self.gown = t.target;
                self.gown_transition = None;
            }
        }
    }

    pub fn sync_gowning_with_pather(&mut self) {
        if !self.pather.moving || self.pather.step_ticks_left == 0 {
            self.gown_transition = None;
        }
    }

    pub(crate) fn interval_activity(&self) -> WorkerTickActivity {
        if self.pather.moving {
            WorkerTickActivity::Moving
        } else if self.cur_job.is_some() {
            WorkerTickActivity::Working
        } else if !self.supervising.is_empty() {
            WorkerTickActivity::Supervising
        } else {
            WorkerTickActivity::Idle
        }
    }

    pub fn tick_fatigue(
        &mut self,
        now: SimTick,
        in_rest_room: bool,
        activity: WorkerTickActivity,
        gown: CleanroomGown,
    ) -> FatigueTickOutcome {
        let Some(ergo) = self.ergonomics else {
            return FatigueTickOutcome::Unchanged;
        };
        let suit_bonus = match gown {
            CleanroomGown::SterileSuitB => ergo.sterile_suit_fatigue_bonus_permille,
            CleanroomGown::CleanSuitC => ergo.sterile_suit_fatigue_bonus_permille / 2,
            CleanroomGown::LabCoat => 0,
        };
        if activity == WorkerTickActivity::Moving {
            self.fatigue_permille = self
                .fatigue_permille
                .saturating_add(ergo.move_fatigue_per_tick_permille)
                .saturating_add(suit_bonus)
                .min(1000);
        } else if matches!(
            activity,
            WorkerTickActivity::Working | WorkerTickActivity::Supervising
        ) {
            self.fatigue_permille = self
                .fatigue_permille
                .saturating_add(ergo.work_fatigue_per_tick_permille)
                .saturating_add(suit_bonus)
                .min(1000);
        } else {
            let rec = if activity == WorkerTickActivity::Waiting {
                0
            } else if in_rest_room || !self.is_on_duty(now) {
                ergo.rest_room_recovery_per_tick_permille
            } else {
                ergo.idle_recovery_per_tick_permille
            };
            self.fatigue_permille = self.fatigue_permille.saturating_sub(rec);
        }

        if !self.recovering_fatigue
            && self.cur_job.is_none()
            && self.supervising.is_empty()
            && self.fatigue_permille >= ergo.rest_threshold_permille
        {
            self.recovering_fatigue = true;
            return FatigueTickOutcome::StartedRest;
        }
        if self.recovering_fatigue && self.fatigue_permille <= ergo.resume_threshold_permille {
            self.recovering_fatigue = false;
            return FatigueTickOutcome::Recovered;
        }
        FatigueTickOutcome::Unchanged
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

    pub(crate) fn supervise(&mut self, id: ProcessId, load: u16) {
        self.supervising.push((id, load));
    }
    pub fn release_supervision(&mut self, id: ProcessId) {
        self.supervising.retain(|(pid, _)| *pid != id);
    }
}

mod training;
pub use training::*;
