use crate::{SimTick, SopId, StationId};
use serde::{Deserialize, Serialize};
/// A two-tier integer learning curve. A completed interval uses its opening tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Practice {
    pub xp: u64,
    pub threshold: std::num::NonZeroU64,
    pub trained_rate: std::num::NonZeroU16,
}
impl Practice {
    fn credit(&mut self, base: u16) -> u16 {
        let rate = if self.xp >= self.threshold.get() {
            self.trained_rate.get()
        } else {
            base
        };
        self.xp = self.xp.saturating_add(1);
        rate
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseDef {
    pub mentor: crate::WorkerId,
    pub assessor: crate::WorkerId,
    pub scope: CredentialScope,
    pub ticks: std::num::NonZeroU64,
    pub validity: std::num::NonZeroU64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseResult {
    pub session: crate::CoopGroupId,
    pub station: StationId,
    pub finished: SimTick,
    pub mentor: crate::WorkerId,
    pub assessed: Option<(crate::WorkerId, SimTick)>,
}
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued_by_session: Option<crate::CoopGroupId>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_practice: Option<Practice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_practice: Option<Practice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub courses: Vec<CourseResult>,
    #[serde(default)]
    pub proficiency: Proficiency,
    #[serde(default)]
    pub credentials: Vec<Credential>,
}
impl TrainingProfile {
    pub(crate) fn complete_course(&mut self, result: CourseResult) {
        self.courses.push(result);
    }
    pub(crate) fn issue_after_assessment(
        &mut self,
        session: crate::CoopGroupId,
        assessor: crate::WorkerId,
        now: SimTick,
        def: CourseDef,
    ) -> Option<()> {
        let record = self
            .courses
            .iter_mut()
            .find(|r| r.session == session && r.assessed.is_none())?;
        record.assessed = Some((assessor, now));
        self.credentials.push(Credential {
            issued_by_session: Some(session),
            scope: def.scope,
            expires_at: Some(SimTick(now.0.saturating_add(def.validity.get()))),
        });
        Some(())
    }
    /// Forecast admitted intervals, including a tier change during the job.
    pub fn load_duration(&self, work: u64) -> u64 {
        Self::forecast(self.proficiency.rate_permille, self.load_practice, work, 0)
    }
    pub fn check_duration(&self, work: u64) -> u64 {
        self.check_duration_credit(work, 0)
    }
    pub(crate) fn check_duration_credit(&self, work: u64, credit: u16) -> u64 {
        Self::forecast(1000, self.check_practice, work, credit)
    }
    fn forecast(base_rate: u16, practice: Option<Practice>, work: u64, credit: u16) -> u64 {
        let base = u128::from(base_rate.max(1));
        let mut remaining = (u128::from(work) * 1000).saturating_sub(u128::from(credit));
        let Some(p) = practice else {
            return remaining.div_ceil(base).min(u128::from(u64::MAX)) as u64;
        };
        let early = remaining
            .div_ceil(base)
            .min(u128::from(p.threshold.get().saturating_sub(p.xp)));
        remaining = remaining.saturating_sub(early * base);
        (early + remaining.div_ceil(u128::from(p.trained_rate.get()))).min(u128::from(u64::MAX))
            as u64
    }
    pub fn load_rate(&self) -> u16 {
        self.load_practice
            .filter(|p| p.xp >= p.threshold.get())
            .map_or(self.proficiency.rate_permille, |p| p.trained_rate.get())
    }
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
        let base = self.training.proficiency.rate_permille;
        self.training
            .load_practice
            .as_mut()
            .map_or(base, |skill| skill.credit(base))
    }
}

impl super::WorkerState {
    pub(crate) fn tick_admitted_work(
        &mut self,
        now: SimTick,
        joint: bool,
    ) -> Option<(Option<crate::ToilAction>, Option<crate::JobCondition>)> {
        let driver = self.cur_driver.as_ref()?;
        let load = driver.cur_toil().is_some_and(|t| {
            t.complete_mode == crate::ToilCompleteMode::Delay
                && (matches!(t.action, crate::ToilAction::LoadSampleAndStart { .. })
                    || self.cur_job.as_ref().is_some_and(|j| {
                        j.kind.is_batch_load() && t.debug_name == crate::job::TOIL_BATCH_RUN
                    }))
        });
        let rate = if load
            && driver.toil_started_tick < now
            && !driver.ended
            && !driver.holding_end_gate
        {
            self.worked_load_interval()
        } else if driver.toil_started_tick < now
            && !driver.ended
            && !driver.holding_end_gate
            && driver.cur_toil().is_some_and(|t| {
                t.complete_mode == crate::ToilCompleteMode::Delay
                    && t.debug_name == crate::job::TOIL_MANUAL_CHECK
            })
            && self
                .cur_job
                .as_ref()
                .is_some_and(|j| j.kind.practices_check() && !joint)
        {
            self.training
                .check_practice
                .as_mut()
                .map_or(1000, |skill| skill.credit(1000))
        } else {
            1000
        };
        self.cur_driver.as_mut()?.tick_with_rate(now, rate)
    }
}
