use crate::{SimTick, SopId, StationId};
use serde::{Deserialize, Serialize};
pub type Capability = crate::SkillMask;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CredentialScope {
    Station(StationId),
    Sop(SopId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CredentialPolicy {
    StartOnly,
    Continuous,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialRule {
    pub scope: CredentialScope,
    pub policy: CredentialPolicy,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credential {
    pub scope: CredentialScope,
    pub expires_at: Option<SimTick>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proficiency {
    /// Manual sample and batch loading only. Checks, joint setup and automatic cycles are fixed-time.
    pub rate_permille: u16,
}
impl Default for Proficiency {
    fn default() -> Self {
        Self {
            rate_permille: 1000,
        }
    }
}
impl Proficiency {
    #[must_use]
    pub fn duration(&self, work: u64) -> u64 {
        let ticks = (u128::from(work) * 1000).div_ceil(u128::from(self.rate_permille.max(1)));
        ticks.min(u128::from(u64::MAX)) as u64
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainingProfile {
    #[serde(default)]
    pub proficiency: Proficiency,
    #[serde(default)]
    pub credentials: Vec<Credential>,
}
impl TrainingProfile {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    #[must_use]
    pub fn permits(&self, rule: CredentialRule, now: SimTick) -> bool {
        self.credentials
            .iter()
            .any(|c| c.scope == rule.scope && c.expires_at.is_none_or(|t| now < t))
    }
}
impl super::WorkerState {
    pub(crate) fn worked_load_interval(&mut self) -> u16 {
        self.load_experience_ticks = self.load_experience_ticks.saturating_add(1);
        self.training.proficiency.rate_permille
    }
}

impl super::WorkerState {
    pub(crate) fn tick_admitted_work(
        &mut self,
        now: SimTick,
    ) -> Option<(Option<crate::ToilAction>, Option<crate::JobCondition>)> {
        let driver = self.cur_driver.as_ref()?;
        let load = driver.cur_toil().is_some_and(|t| {
            t.complete_mode == crate::ToilCompleteMode::Delay
                && (matches!(t.action, crate::ToilAction::LoadSampleAndStart { .. })
                    || self
                        .cur_job
                        .as_ref()
                        .is_some_and(|j| j.kind.is_batch_load()))
        });
        let rate = if load
            && driver.toil_started_tick < now
            && !driver.ended
            && !driver.holding_end_gate
        {
            self.worked_load_interval()
        } else {
            1000
        };
        self.cur_driver.as_mut()?.tick_with_rate(now, rate)
    }
}
