use crate::ids::StationId;
use crate::lab::WorkerState;
use crate::scenario::{DayCycleConfig, StationKind, TimeAssignment};
use crate::time::SimTime;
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

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::PunchIn => "考勤打卡上班",
            Self::PunchOut => "考勤打卡下班",
            Self::EatMeal => "员工餐厅用餐",
            Self::UseRestroom => "卫生间如厕洗手",
            Self::RestCoffee => "休息角茶歇回神",
            Self::SlackPhone => "摸鱼·躲休息室刷手机",
            Self::SlackCoffeeChat => "摸鱼·冲咖啡闲聊",
            Self::SlackWander => "摸鱼·走廊发呆踱步",
            Self::IdleWander => "工间实验室巡视",
        }
    }

    pub fn duration_ms(self) -> u64 {
        match self {
            Self::PunchIn | Self::PunchOut => 3_000,
            Self::EatMeal => 16_000,
            Self::UseRestroom => 8_000,
            Self::RestCoffee => 13_000,
            Self::SlackPhone => 15_000,
            Self::SlackCoffeeChat => 13_000,
            Self::SlackWander => 9_000,
            Self::IdleWander => 4_000,
        }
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

/// Exact integer accumulator for worker needs (`value_pm_ms = permille * ms_per_game_hour`).
/// Guarantees associative chunk invariance (`T13`) across arbitrary `advance_to` steps.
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
    pub fn new(
        ms_per_game_hour: u64,
        worker_index: usize,
        schedule: Vec<TimeAssignment>,
        shift_label_zh: String,
        start_hour: u8,
    ) -> Self {
        let stagger = ((worker_index as u64) * 35) % 140;
        let start_assign = schedule
            .get(start_hour as usize)
            .copied()
            .unwrap_or(TimeAssignment::Work);
        let attendance = if start_assign == TimeAssignment::Sleep {
            AttendanceState::OffSite
        } else {
            AttendanceState::OnDuty
        };
        // Give tight-schedule workers slightly lower starting joy so afternoon slacking emerges naturally.
        let joy_base = if schedule
            .iter()
            .filter(|t| **t == TimeAssignment::Joy)
            .count()
            == 0
            && schedule
                .iter()
                .filter(|t| **t == TimeAssignment::Work)
                .count()
                >= 10
        {
            520
        } else {
            820 - stagger / 2
        };

        Self {
            attendance,
            schedule,
            shift_label_zh,
            food_pm_ms: (860 - stagger) * ms_per_game_hour,
            rest_pm_ms: (900 - stagger / 2) * ms_per_game_hour,
            joy_pm_ms: joy_base * ms_per_game_hour,
            bladder_pm_ms: (840 - stagger) * ms_per_game_hour,
            needs_last_updated_ms: SimTime::ZERO,
            punch_in_count: u32::from(attendance == AttendanceState::OnDuty),
            punch_out_count: 0,
            slack_count: 0,
            personal_break_ms: 0,
            overtime_ms: 0,
        }
    }

    #[inline]
    pub fn permille(val_pm_ms: u64, ms_per_game_hour: u64) -> u16 {
        (val_pm_ms / ms_per_game_hour.max(1)).min(1000) as u16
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

    pub fn add_need_permille(&mut self, which: &str, delta_permille: i32, ms_per_hour: u64) {
        let max_val = 1000u64.saturating_mul(ms_per_hour);
        let apply = |cur: &mut u64| {
            if delta_permille >= 0 {
                *cur = (*cur)
                    .saturating_add((delta_permille as u64).saturating_mul(ms_per_hour))
                    .min(max_val);
            } else {
                *cur =
                    (*cur).saturating_sub(((-delta_permille) as u64).saturating_mul(ms_per_hour));
            }
        };
        match which {
            "food" => apply(&mut self.food_pm_ms),
            "rest" => apply(&mut self.rest_pm_ms),
            "joy" => apply(&mut self.joy_pm_ms),
            "bladder" => apply(&mut self.bladder_pm_ms),
            _ => {}
        }
    }

    pub fn flush_needs(
        &mut self,
        now: SimTime,
        ms_per_hour: u64,
        is_heavy_work: bool,
        is_offsite: bool,
        current_assignment: TimeAssignment,
    ) {
        let dt = now.saturating_sub(self.needs_last_updated_ms);
        if dt > 0 {
            if is_offsite {
                let cap_940 = 940u64 * ms_per_hour;
                let cap_980 = 980u64 * ms_per_hour;
                self.food_pm_ms = self.food_pm_ms.saturating_add(dt * 260).min(cap_940);
                self.rest_pm_ms = self.rest_pm_ms.saturating_add(dt * 300).min(cap_980);
                self.joy_pm_ms = self.joy_pm_ms.saturating_add(dt * 280).min(cap_940);
                self.bladder_pm_ms = self.bladder_pm_ms.saturating_add(dt * 350).min(cap_980);
            } else {
                let (df, dr, dj, db) = if is_heavy_work {
                    (100u64, 115u64, 165u64, 115u64)
                } else {
                    (85u64, 70u64, 65u64, 95u64)
                };
                self.food_pm_ms = self.food_pm_ms.saturating_sub(dt * df);
                self.rest_pm_ms = self.rest_pm_ms.saturating_sub(dt * dr);
                self.joy_pm_ms = self.joy_pm_ms.saturating_sub(dt * dj);
                self.bladder_pm_ms = self.bladder_pm_ms.saturating_sub(dt * db);

                if current_assignment == TimeAssignment::Sleep {
                    self.overtime_ms += dt;
                }
            }
        }
        self.needs_last_updated_ms = now;
    }
}

pub fn calendar_at(now_ms: SimTime, cfg: &DayCycleConfig) -> (u32, u8, u8, &'static str, u16) {
    let total_hours = (cfg.start_hour as u64) + now_ms.0 / cfg.ms_per_game_hour;
    let day_index = (total_hours / 24) as u32 + 1;
    let hour = (total_hours % 24) as u8;
    let rem_ms = now_ms.0 % cfg.ms_per_game_hour;
    let minute = ((rem_ms * 60) / cfg.ms_per_game_hour).min(59) as u8;

    let (phase, ambient_light) = match hour {
        6..=7 => ("dawn", 820),
        8..=17 => ("day", 1000),
        18..=19 => ("dusk", 740),
        _ => ("night", 460),
    };
    (day_index, hour, minute, phase, ambient_light)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThinkOption {
    PunchIn,
    PunchOut,
    Personal(PersonalActivityKind),
    LabWork,
}

/// Evaluate RimWorld `ThinkNode_PrioritySorter` weighted options in fixed-point (`1000 = 1.0f`).
/// Returns descending priority-sorted candidate decisions (`(priority_u16, ThinkOption)`).
pub fn evaluate_think_options(
    worker: &WorkerState,
    colony: &WorkerColonyState,
    now_ms: SimTime,
    day_cycle: &DayCycleConfig,
) -> Vec<(u16, ThinkOption)> {
    let (_, hour, _, _, _) = calendar_at(now_ms, day_cycle);
    let assign = colony
        .schedule
        .get(hour as usize)
        .copied()
        .unwrap_or(TimeAssignment::Work);
    let ms_h = day_cycle.ms_per_game_hour;

    if colony.attendance == AttendanceState::OffSite {
        if worker.active && assign != TimeAssignment::Sleep {
            return vec![(9_900, ThinkOption::PunchIn)];
        }
        return Vec::new();
    }

    if !matches!(colony.attendance, AttendanceState::OnDuty) {
        return Vec::new();
    }

    let food = colony.food(ms_h);
    let rest = colony.rest(ms_h);
    let joy = colony.joy(ms_h);
    let bladder = colony.bladder(ms_h);

    let mut out: Vec<(u16, ThinkOption)> = Vec::with_capacity(6);

    // 1. Shift ended -> Clock out at Timeclock
    if assign == TimeAssignment::Sleep {
        out.push((9_800, ThinkOption::PunchOut));
    }

    // 2. Urgent physiological needs override Work (9000)
    if bladder < 120 {
        out.push((
            9_600,
            ThinkOption::Personal(PersonalActivityKind::UseRestroom),
        ));
    } else if bladder < 340 && assign != TimeAssignment::Work {
        out.push((
            7_300,
            ThinkOption::Personal(PersonalActivityKind::UseRestroom),
        ));
    }

    if food < 150 {
        out.push((9_500, ThinkOption::Personal(PersonalActivityKind::EatMeal)));
    } else if food < 540 && matches!(assign, TimeAssignment::Joy | TimeAssignment::Anything) {
        out.push((7_500, ThinkOption::Personal(PersonalActivityKind::EatMeal)));
    }

    if rest < 150 {
        out.push((
            9_400,
            ThinkOption::Personal(PersonalActivityKind::RestCoffee),
        ));
    } else if rest < 480 && assign == TimeAssignment::Joy {
        out.push((
            6_800,
            ThinkOption::Personal(PersonalActivityKind::RestCoffee),
        ));
    }

    // 3. RimWorld `Need_Joy` < 12% triggers involuntary slacking (9200 > Work 9000!)
    if joy < 120 && assign == TimeAssignment::Work {
        let variant = match (now_ms.0 / 1_000 + (worker.id.as_str().len() as u64)) % 3 {
            0 => PersonalActivityKind::SlackPhone,
            1 => PersonalActivityKind::SlackCoffeeChat,
            _ => PersonalActivityKind::SlackWander,
        };
        out.push((9_200, ThinkOption::Personal(variant)));
    } else if assign == TimeAssignment::Joy && joy < 860 {
        out.push((
            7_000,
            ThinkOption::Personal(PersonalActivityKind::RestCoffee),
        ));
    } else if assign == TimeAssignment::Anything && joy < 300 {
        out.push((
            6_000,
            ThinkOption::Personal(PersonalActivityKind::SlackCoffeeChat),
        ));
    }

    // 4. `RimWorld.JobGiver_Work.GetPriority`: Work=9.0, Anything=5.5, Joy=2.0
    if worker.active {
        let work_prio = match assign {
            TimeAssignment::Work => 9_000,
            TimeAssignment::Anything => 5_500,
            TimeAssignment::Joy => 2_000,
            TimeAssignment::Sleep => 0,
        };
        if work_prio > 0 {
            out.push((work_prio, ThinkOption::LabWork));
        }
    }

    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out
}

pub fn pick_facility_for(
    stations: &std::collections::BTreeMap<StationId, crate::lab::StationState>,
    kind: StationKind,
) -> Option<&crate::lab::StationState> {
    stations.values().find(|st| {
        st.kind == kind
            && st.fault.is_none()
            && st.facility_occupants.len() < (st.facility_capacity.unwrap_or(4) as usize)
    })
}
