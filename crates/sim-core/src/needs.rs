//! Worker physiology and personal-activity timing, independent of job selection.
//!
//! RimWorld's `NeedInterval` and activity-dependent recovery motivate the
//! separation, not the numbers below. These rates, the bladder need, attendance,
//! and activity durations are explicit PD simulation assumptions. They have not
//! been calibrated against either RimWorld or measured laboratory staff.
//!
//! Values use `permille * milliseconds_per_game_hour`. A caller must settle the
//! old context **before** changing a worker's activity, attendance, or schedule.
//! Projection uses the same integrator without changing canonical world state.

use crate::scenario::{DayCycleConfig, StationKind, TimeAssignment};
use crate::time::{MAX_SAFE_SIM_TIME_MS, SimTime};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttendanceState {
    OnDuty,
    OffSite,
    PunchingIn,
    PunchingOut,
}

impl AttendanceState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OnDuty => "on_duty",
            Self::OffSite => "off_site",
            Self::PunchingIn => "punching_in",
            Self::PunchingOut => "punching_out",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonalActivityKind {
    PunchIn,
    PunchOut,
    EatMeal,
    UseRestroom,
    RestCoffee,
    SlackPhone,
    SlackCoffeeChat,
    SlackWander,
    IdleWander,
}

impl PersonalActivityKind {
    pub fn is_slack(self) -> bool {
        matches!(
            self,
            Self::SlackPhone | Self::SlackCoffeeChat | Self::SlackWander
        )
    }

    pub fn is_attendance(self) -> bool {
        matches!(self, Self::PunchIn | Self::PunchOut)
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::PunchIn => "考勤打卡上班",
            Self::PunchOut => "考勤打卡下班",
            Self::EatMeal => "员工餐厅用餐",
            Self::UseRestroom => "卫生间如厕洗手",
            Self::RestCoffee => "休息角茶歇回神",
            Self::SlackPhone => "休息·使用手机",
            Self::SlackCoffeeChat => "休息·咖啡闲聊",
            Self::SlackWander => "休息·走廊散步",
            Self::IdleWander => "工间实验室巡视",
        }
    }

    /// Default UI hint. Execution uses the scenario's `ActivityTuning::duration`.
    pub fn duration_ms(self) -> u64 {
        ActivityTuning::default().duration(self)
    }

    pub fn required_facility(self) -> Option<StationKind> {
        match self {
            Self::PunchIn | Self::PunchOut => Some(StationKind::Timeclock),
            Self::EatMeal => Some(StationKind::Cafeteria),
            Self::UseRestroom => Some(StationKind::Restroom),
            Self::RestCoffee | Self::SlackPhone | Self::SlackCoffeeChat => {
                Some(StationKind::Lounge)
            }
            Self::SlackWander | Self::IdleWander => None,
        }
    }
}

/// Absolute values in permille, validated in the inclusive range 0..=1000.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedLevels {
    pub food: u16,
    pub rest: u16,
    pub joy: u16,
    pub bladder: u16,
}

impl NeedLevels {
    fn validate(self, field: &str) -> Result<(), String> {
        for (name, value) in [
            ("food", self.food),
            ("rest", self.rest),
            ("joy", self.joy),
            ("bladder", self.bladder),
        ] {
            if value > 1000 {
                return Err(format!("{field}.{name} must be in 0..=1000"));
            }
        }
        Ok(())
    }
}

/// Nonnegative change per game hour. The enclosing field specifies its sign.
/// Arithmetic uses i128, so the full u32 range is safe for validated clocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedRates {
    pub food: u32,
    pub rest: u32,
    pub joy: u32,
    pub bladder: u32,
}

/// Signed total change over one completed personal activity, in permille.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedDelta {
    pub food: i16,
    pub rest: i16,
    pub joy: i16,
    pub bladder: i16,
}

impl NeedDelta {
    fn validate(self, field: &str) -> Result<(), String> {
        for (name, value) in [
            ("food", self.food),
            ("rest", self.rest),
            ("joy", self.joy),
            ("bladder", self.bladder),
        ] {
            if !(-1000..=1000).contains(&value) {
                return Err(format!("{field}.{name} must be in -1000..=1000"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NeedsTuning {
    pub initial: NeedLevels,
    pub idle_drain_per_hour: NeedRates,
    pub work_drain_per_hour: NeedRates,
    pub offsite_recovery_per_hour: NeedRates,
    pub offsite_caps: NeedLevels,
}

impl Default for NeedsTuning {
    fn default() -> Self {
        Self {
            initial: NeedLevels {
                food: 860,
                rest: 900,
                joy: 820,
                bladder: 840,
            },
            idle_drain_per_hour: NeedRates {
                food: 85,
                rest: 70,
                joy: 65,
                bladder: 95,
            },
            work_drain_per_hour: NeedRates {
                food: 100,
                rest: 115,
                joy: 165,
                bladder: 115,
            },
            offsite_recovery_per_hour: NeedRates {
                food: 260,
                rest: 300,
                joy: 280,
                bladder: 350,
            },
            offsite_caps: NeedLevels {
                food: 940,
                rest: 980,
                joy: 940,
                bladder: 980,
            },
        }
    }
}

impl NeedsTuning {
    pub fn validate(&self) -> Result<(), String> {
        self.initial.validate("needs_tuning.initial")?;
        self.offsite_caps.validate("needs_tuning.offsite_caps")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityParameters {
    pub duration_ms: u64,
    pub gain: NeedDelta,
}

impl ActivityParameters {
    fn validate(self, field: &str) -> Result<(), String> {
        if !(1..=MAX_SAFE_SIM_TIME_MS).contains(&self.duration_ms) {
            return Err(format!(
                "{field}.duration_ms must be in 1..={MAX_SAFE_SIM_TIME_MS}"
            ));
        }
        self.gain.validate(&format!("{field}.gain"))
    }
}

/// PD activity assumptions. A supplied activity record contains both duration
/// and gain; omitted records use their documented defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActivityTuning {
    pub punch_in: ActivityParameters,
    pub punch_out: ActivityParameters,
    pub eat_meal: ActivityParameters,
    pub use_restroom: ActivityParameters,
    pub rest_coffee: ActivityParameters,
    pub slack_phone: ActivityParameters,
    pub slack_coffee_chat: ActivityParameters,
    pub slack_wander: ActivityParameters,
    pub idle_wander: ActivityParameters,
}

impl Default for ActivityTuning {
    fn default() -> Self {
        let attendance = ActivityParameters {
            duration_ms: 3_000,
            gain: NeedDelta::default(),
        };
        let recreation = NeedDelta {
            rest: 100,
            joy: 340,
            ..NeedDelta::default()
        };
        Self {
            punch_in: attendance,
            punch_out: attendance,
            eat_meal: ActivityParameters {
                duration_ms: 16_000,
                gain: NeedDelta {
                    food: 800,
                    joy: 90,
                    bladder: -70,
                    ..NeedDelta::default()
                },
            },
            use_restroom: ActivityParameters {
                duration_ms: 8_000,
                gain: NeedDelta {
                    bladder: 1000,
                    ..NeedDelta::default()
                },
            },
            rest_coffee: ActivityParameters {
                duration_ms: 13_000,
                gain: NeedDelta {
                    rest: 360,
                    joy: 260,
                    bladder: -45,
                    ..NeedDelta::default()
                },
            },
            slack_phone: ActivityParameters {
                duration_ms: 15_000,
                gain: recreation,
            },
            slack_coffee_chat: ActivityParameters {
                duration_ms: 13_000,
                gain: recreation,
            },
            slack_wander: ActivityParameters {
                duration_ms: 9_000,
                gain: recreation,
            },
            idle_wander: ActivityParameters {
                duration_ms: 4_000,
                gain: NeedDelta::default(),
            },
        }
    }
}

impl ActivityTuning {
    pub fn activity(&self, kind: PersonalActivityKind) -> &ActivityParameters {
        match kind {
            PersonalActivityKind::PunchIn => &self.punch_in,
            PersonalActivityKind::PunchOut => &self.punch_out,
            PersonalActivityKind::EatMeal => &self.eat_meal,
            PersonalActivityKind::UseRestroom => &self.use_restroom,
            PersonalActivityKind::RestCoffee => &self.rest_coffee,
            PersonalActivityKind::SlackPhone => &self.slack_phone,
            PersonalActivityKind::SlackCoffeeChat => &self.slack_coffee_chat,
            PersonalActivityKind::SlackWander => &self.slack_wander,
            PersonalActivityKind::IdleWander => &self.idle_wander,
        }
    }

    pub fn duration(&self, kind: PersonalActivityKind) -> u64 {
        self.activity(kind).duration_ms
    }

    pub fn validate(&self) -> Result<(), String> {
        for (name, activity) in [
            ("punch_in", &self.punch_in),
            ("punch_out", &self.punch_out),
            ("eat_meal", &self.eat_meal),
            ("use_restroom", &self.use_restroom),
            ("rest_coffee", &self.rest_coffee),
            ("slack_phone", &self.slack_phone),
            ("slack_coffee_chat", &self.slack_coffee_chat),
            ("slack_wander", &self.slack_wander),
            ("idle_wander", &self.idle_wander),
        ] {
            activity.validate(&format!("activity_tuning.{name}"))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivityProgress {
    pub kind: PersonalActivityKind,
    pub started_at_ms: SimTime,
    /// Executing segment duration, read from the authoritative Operation.
    pub duration_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NeedsContext {
    pub heavy_work: bool,
    pub offsite: bool,
    /// Present only while the personal operation is executing, not walking.
    pub activity: Option<ActivityProgress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerColonyState {
    pub attendance: AttendanceState,
    pub schedule: Vec<TimeAssignment>,
    pub shift_label_zh: String,
    pub food_pm_ms: u64,
    pub rest_pm_ms: u64,
    pub joy_pm_ms: u64,
    pub bladder_pm_ms: u64,
    pub needs_last_updated_ms: SimTime,
    pub punch_in_count: u32,
    pub punch_out_count: u32,
    pub slack_count: u32,
    pub personal_break_ms: u64,
    pub overtime_ms: u64,
}

impl WorkerColonyState {
    /// Convenience constructor using PD defaults. Worker order is intentionally
    /// irrelevant: identity and timetable do not secretly modify initial needs.
    pub fn new(
        ms_per_game_hour: u64,
        _worker_index: usize,
        schedule: Vec<TimeAssignment>,
        shift_label_zh: String,
        start_hour: u8,
    ) -> Self {
        Self::new_with_tuning(
            ms_per_game_hour,
            schedule,
            shift_label_zh,
            start_hour,
            &NeedsTuning::default(),
        )
    }

    pub fn new_with_tuning(
        ms_per_game_hour: u64,
        schedule: Vec<TimeAssignment>,
        shift_label_zh: String,
        start_hour: u8,
        tuning: &NeedsTuning,
    ) -> Self {
        let scale = clock_scale(ms_per_game_hour);
        let start_assignment = schedule
            .get(start_hour as usize)
            .copied()
            .unwrap_or(TimeAssignment::Work);
        let attendance = if start_assignment == TimeAssignment::Sleep {
            AttendanceState::OffSite
        } else {
            AttendanceState::OnDuty
        };
        Self {
            attendance,
            schedule,
            shift_label_zh,
            food_pm_ms: u64::from(tuning.initial.food.min(1000)) * scale,
            rest_pm_ms: u64::from(tuning.initial.rest.min(1000)) * scale,
            joy_pm_ms: u64::from(tuning.initial.joy.min(1000)) * scale,
            bladder_pm_ms: u64::from(tuning.initial.bladder.min(1000)) * scale,
            needs_last_updated_ms: SimTime::ZERO,
            punch_in_count: u32::from(attendance == AttendanceState::OnDuty),
            punch_out_count: 0,
            slack_count: 0,
            personal_break_ms: 0,
            overtime_ms: 0,
        }
    }

    pub fn permille(value_pm_ms: u64, ms_per_game_hour: u64) -> u16 {
        (value_pm_ms / clock_scale(ms_per_game_hour)).min(1000) as u16
    }

    pub fn food(&self, ms_per_game_hour: u64) -> u16 {
        Self::permille(self.food_pm_ms, ms_per_game_hour)
    }

    pub fn rest(&self, ms_per_game_hour: u64) -> u16 {
        Self::permille(self.rest_pm_ms, ms_per_game_hour)
    }

    pub fn joy(&self, ms_per_game_hour: u64) -> u16 {
        Self::permille(self.joy_pm_ms, ms_per_game_hour)
    }

    pub fn bladder(&self, ms_per_game_hour: u64) -> u16 {
        Self::permille(self.bladder_pm_ms, ms_per_game_hour)
    }

    /// Validate canonical state independently of its serialized hash. Hash
    /// integrity alone cannot establish that a caller-supplied snapshot is a
    /// physically valid point from which to continue the simulation.
    pub fn validate_state(&self, now: SimTime, ms_per_game_hour: u64) -> Result<(), String> {
        if !(1..=MAX_SAFE_SIM_TIME_MS).contains(&ms_per_game_hour) {
            return Err("needs clock must use a positive safe simulation duration".into());
        }
        if self.schedule.len() != 24 {
            return Err("worker schedule must contain exactly 24 hour slots".into());
        }
        if self.needs_last_updated_ms > now {
            return Err("worker needs are settled beyond the current world time".into());
        }
        let ceiling = 1000 * ms_per_game_hour;
        for (name, value) in [
            ("food", self.food_pm_ms),
            ("rest", self.rest_pm_ms),
            ("joy", self.joy_pm_ms),
            ("bladder", self.bladder_pm_ms),
        ] {
            if value > ceiling {
                return Err(format!(
                    "worker {name} exceeds the fixed-point need ceiling"
                ));
            }
        }
        if self.personal_break_ms > now.0 || self.overtime_ms > now.0 {
            return Err("worker time counters exceed elapsed world time".into());
        }
        Ok(())
    }

    /// Settle a constant world context over [last_updated, now]. Activity gains
    /// are proportional to actual execution time and stop at its end timestamp.
    /// There is no completion bonus, and canceling never erases time already spent.
    pub fn advance_needs(
        &mut self,
        now: SimTime,
        day_cycle: &DayCycleConfig,
        context: NeedsContext,
        needs: &NeedsTuning,
        activities: &ActivityTuning,
    ) {
        let start = self.needs_last_updated_ms;
        if now <= start {
            return;
        }
        let scale = clock_scale(day_cycle.ms_per_game_hour);
        let elapsed = now.saturating_sub(start);
        if context.offsite {
            self.recover_offsite(elapsed, scale, needs);
        } else {
            self.overtime_ms = self.overtime_ms.saturating_add(scheduled_sleep_elapsed(
                start,
                now,
                day_cycle,
                &self.schedule,
            ));
            let rates = if context.heavy_work {
                needs.work_drain_per_hour
            } else {
                needs.idle_drain_per_hour
            };
            let activity = context.activity.filter(|a| a.duration_ms > 0);
            let mut boundaries = vec![start.0, now.0];
            if let Some(activity) = activity {
                for boundary in [
                    activity.started_at_ms.0,
                    activity
                        .started_at_ms
                        .0
                        .saturating_add(activity.duration_ms),
                ] {
                    if boundary > start.0 && boundary < now.0 {
                        boundaries.push(boundary);
                    }
                }
            }
            boundaries.sort_unstable();
            boundaries.dedup();
            for segment in boundaries.windows(2) {
                let from = segment[0];
                let to = segment[1];
                let active = activity.filter(|a| {
                    from >= a.started_at_ms.0
                        && to <= a.started_at_ms.0.saturating_add(a.duration_ms)
                });
                if let Some(active) = active {
                    let gain = activities.activity(active.kind).gain;
                    self.integrate_activity(from, to, active, rates, gain, scale);
                    if !active.kind.is_attendance() {
                        self.personal_break_ms = self.personal_break_ms.saturating_add(to - from);
                    }
                } else {
                    self.drain(to - from, rates, scale);
                }
            }
        }
        self.needs_last_updated_ms = now;
    }

    pub fn projected(
        &self,
        now: SimTime,
        day_cycle: &DayCycleConfig,
        context: NeedsContext,
        needs: &NeedsTuning,
        activities: &ActivityTuning,
    ) -> Self {
        let mut projected = self.clone();
        projected.advance_needs(now, day_cycle, context, needs, activities);
        projected
    }

    /// Instantaneous directions in [food, rest, joy, bladder] order. These use
    /// configured net rates rather than activity names, and report no change
    /// at a bound that prevents further movement in that direction.
    pub fn trends(
        &self,
        now: SimTime,
        day_cycle: &DayCycleConfig,
        context: NeedsContext,
        needs: &NeedsTuning,
        activities: &ActivityTuning,
    ) -> [i8; 4] {
        let current = self.projected(now, day_cycle, context, needs, activities);
        let values = [
            current.food_pm_ms,
            current.rest_pm_ms,
            current.joy_pm_ms,
            current.bladder_pm_ms,
        ];
        let scale = clock_scale(day_cycle.ms_per_game_hour);
        if context.offsite {
            let rates = needs.offsite_recovery_per_hour;
            let caps = needs.offsite_caps;
            let rates = [rates.food, rates.rest, rates.joy, rates.bladder];
            let caps = [caps.food, caps.rest, caps.joy, caps.bladder];
            return std::array::from_fn(|index| {
                i8::from(
                    rates[index] > 0 && values[index] < u64::from(caps[index].min(1000)) * scale,
                )
            });
        }
        let rates = if context.heavy_work {
            needs.work_drain_per_hour
        } else {
            needs.idle_drain_per_hour
        };
        let rates = [rates.food, rates.rest, rates.joy, rates.bladder];
        let active = context.activity.filter(|activity| {
            activity.duration_ms > 0
                && now >= activity.started_at_ms
                && now.0
                    < activity
                        .started_at_ms
                        .0
                        .saturating_add(activity.duration_ms)
        });
        let (duration, gains) = active.map_or((1, NeedDelta::default()), |activity| {
            (
                activity.duration_ms,
                activities.activity(activity.kind).gain,
            )
        });
        let gains = [gains.food, gains.rest, gains.joy, gains.bladder];
        std::array::from_fn(|index| {
            let rate_numerator = -i128::from(rates[index]) * i128::from(duration)
                + i128::from(gains[index]) * i128::from(scale);
            if rate_numerator > 0 && values[index] < 1000 * scale {
                1
            } else if rate_numerator < 0 && values[index] > 0 {
                -1
            } else {
                0
            }
        })
    }

    fn drain(&mut self, elapsed: u64, rates: NeedRates, scale: u64) {
        let max = scale * 1000;
        for (value, rate) in [
            (&mut self.food_pm_ms, rates.food),
            (&mut self.rest_pm_ms, rates.rest),
            (&mut self.joy_pm_ms, rates.joy),
            (&mut self.bladder_pm_ms, rates.bladder),
        ] {
            apply_delta(value, -i128::from(rate) * i128::from(elapsed), max);
        }
    }

    fn recover_offsite(&mut self, elapsed: u64, scale: u64, tuning: &NeedsTuning) {
        let rates = tuning.offsite_recovery_per_hour;
        let caps = tuning.offsite_caps;
        let max = scale * 1000;
        for (value, rate, cap) in [
            (&mut self.food_pm_ms, rates.food, caps.food),
            (&mut self.rest_pm_ms, rates.rest, caps.rest),
            (&mut self.joy_pm_ms, rates.joy, caps.joy),
            (&mut self.bladder_pm_ms, rates.bladder, caps.bladder),
        ] {
            // A recovery cap must not lower a need that was already above it.
            let ceiling = (*value).max(u64::from(cap.min(1000)) * scale).min(max);
            apply_delta(value, i128::from(rate) * i128::from(elapsed), ceiling);
        }
    }

    fn integrate_activity(
        &mut self,
        from: u64,
        to: u64,
        activity: ActivityProgress,
        rates: NeedRates,
        gain: NeedDelta,
        scale: u64,
    ) {
        let start_elapsed = i128::from(from - activity.started_at_ms.0);
        let end_elapsed = i128::from(to - activity.started_at_ms.0);
        let duration = i128::from(activity.duration_ms);
        let max = scale * 1000;
        for (value, rate, gain) in [
            (&mut self.food_pm_ms, rates.food, gain.food),
            (&mut self.rest_pm_ms, rates.rest, gain.rest),
            (&mut self.joy_pm_ms, rates.joy, gain.joy),
            (&mut self.bladder_pm_ms, rates.bladder, gain.bladder),
        ] {
            // Absolute phase accumulation retains the fractional contribution
            // between arbitrary calls. Combining gain and drain before clamping
            // also makes saturation independent of how callers split time.
            let cumulative = |elapsed: i128| {
                -i128::from(rate) * elapsed
                    + (i128::from(gain) * i128::from(scale) * elapsed).div_euclid(duration)
            };
            apply_delta(
                value,
                cumulative(end_elapsed) - cumulative(start_elapsed),
                max,
            );
        }
    }
}

fn clock_scale(ms_per_game_hour: u64) -> u64 {
    // Scenarios validate this range. Keep public projection helpers total even
    // when a caller constructs an invalid config without scenario validation.
    ms_per_game_hour.clamp(1, MAX_SAFE_SIM_TIME_MS)
}

fn apply_delta(value: &mut u64, delta: i128, ceiling: u64) {
    *value = (i128::from(*value) + delta).clamp(0, i128::from(ceiling)) as u64;
}

/// Integrate scheduled off-duty time in O(24), including a midnight crossing or
/// arbitrarily many days. Using only the final hour would misclassify the past.
fn scheduled_sleep_elapsed(
    start: SimTime,
    end: SimTime,
    day_cycle: &DayCycleConfig,
    schedule: &[TimeAssignment],
) -> u64 {
    let hour = clock_scale(day_cycle.ms_per_game_hour);
    let day = hour * 24;
    let offset = u64::from(day_cycle.start_hour.min(23)) * hour;
    let sleep_hours = (0..24)
        .filter(|index| schedule.get(*index) == Some(&TimeAssignment::Sleep))
        .count() as u64;
    let cumulative = |at: u64| {
        let at = u128::from(at) + u128::from(offset);
        let whole_days = at / u128::from(day);
        let remaining = (at % u128::from(day)) as u64;
        let whole_hours = remaining / hour;
        let partial_hour = remaining % hour;
        let full_sleep_hours = (0..whole_hours as usize)
            .filter(|index| schedule.get(*index) == Some(&TimeAssignment::Sleep))
            .count() as u64;
        whole_days * u128::from(sleep_hours * hour)
            + u128::from(full_sleep_hours * hour)
            + if schedule.get(whole_hours as usize) == Some(&TimeAssignment::Sleep) {
                u128::from(partial_hour)
            } else {
                0
            }
    };
    (cumulative(end.0) - cumulative(start.0)) as u64
}

pub fn calendar_at(now_ms: SimTime, cfg: &DayCycleConfig) -> (u32, u8, u8, &'static str, u16) {
    let scale = clock_scale(cfg.ms_per_game_hour);
    let total_hours = u64::from(cfg.start_hour) + now_ms.0 / scale;
    let day_index = (total_hours / 24 + 1).min(u64::from(u32::MAX)) as u32;
    let hour = (total_hours % 24) as u8;
    let rem_ms = now_ms.0 % scale;
    let minute = ((rem_ms * 60) / scale).min(59) as u8;
    let (phase, ambient_light) = match hour {
        6..=7 => ("dawn", 820),
        8..=17 => ("day", 1000),
        18..=19 => ("dusk", 740),
        _ => ("night", 460),
    };
    (day_index, hour, minute, phase, ambient_light)
}
