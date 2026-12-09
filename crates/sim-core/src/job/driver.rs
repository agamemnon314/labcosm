use super::{Job, JobCondition, Toil, ToilAction, ToilCompleteMode};
use crate::ids::JobId;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Stateful per-job execution cursor (mirrors `Verse.AI.JobDriver`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobDriver {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admitted_operation: Option<crate::OperationDef>,
    pub job_id: JobId,
    pub toils: Vec<Toil>,
    pub cur_toil_index: Option<usize>,
    pub ticks_left_this_toil: u64,
    #[serde(default)]
    pub work_credit_permille: u16,
    pub ticks_spent_this_toil: u64,
    pub start_tick: SimTick,
    /// Tick at which the current toil became active; prevents same-tick arrival + delay overlap.
    pub toil_started_tick: SimTick,
    #[serde(default)]
    pub holding_end_gate: bool,
    #[serde(default)]
    pub holding_for_recovery: bool,
    pub ended: bool,
}

impl JobDriver {
    /// Initializes a driver with its toil list and primes the first toil (mirrors `SetupToils` + `ReadyForNextToil`).
    #[must_use]
    pub fn start(job: &Job, toils: Vec<Toil>) -> Self {
        let first_duration = toils.first().map_or(0, |t| t.default_duration);
        let cur_toil_index = if toils.is_empty() { None } else { Some(0) };
        Self {
            admitted_operation: None,
            job_id: job.id,
            toils,
            cur_toil_index,
            ticks_left_this_toil: first_duration,
            work_credit_permille: 0,
            ticks_spent_this_toil: 0,
            start_tick: job.start_tick,
            toil_started_tick: job.start_tick,
            holding_end_gate: false,
            holding_for_recovery: false,
            ended: false,
        }
    }

    pub(crate) fn with_operation(mut self, operation: Option<crate::OperationDef>) -> Self {
        self.admitted_operation = operation;
        self
    }
    #[must_use]
    pub fn cur_toil(&self) -> Option<&Toil> {
        self.cur_toil_index.and_then(|idx| self.toils.get(idx))
    }

    /// Completed work units and the partial unit held at an interruption boundary.
    pub(crate) fn settled_delay(&self) -> Option<(u64, u16)> {
        let toil = self.cur_toil()?;
        (toil.complete_mode == ToilCompleteMode::Delay && self.ticks_spent_this_toil > 0).then(
            || {
                (
                    toil.default_duration
                        .saturating_sub(self.ticks_left_this_toil),
                    self.work_credit_permille,
                )
            },
        )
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
            self.work_credit_permille = 0;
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
        self.tick_with_rate(now, 1000)
    }
    pub(crate) fn tick_with_rate(
        &mut self,
        now: SimTick,
        rate: u16,
    ) -> Option<(Option<ToilAction>, Option<JobCondition>)> {
        if self.ended || self.holding_end_gate {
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
                let credit = u32::from(self.work_credit_permille) + u32::from(rate);
                self.work_credit_permille = (credit % 1000) as u16;
                self.ticks_left_this_toil = self
                    .ticks_left_this_toil
                    .saturating_sub(u64::from(credit / 1000));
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
