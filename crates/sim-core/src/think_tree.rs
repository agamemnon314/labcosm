//! Composable, side-effect-free pawn decision nodes.
//!
//! Traversal contracts are grounded in the pinned source audit. Equal priorities
//! use declaration order rather than random shuffling, preserving replay.
pub use crate::needs::{AttendanceState, PersonalActivityKind, WorkerColonyState, calendar_at};
use crate::scenario::TimeAssignment;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecisionTuning {
    pub reconsider_ms: u64,
    pub urgent_food: u16,
    pub hungry_food: u16,
    pub urgent_rest: u16,
    pub tired_rest: u16,
    pub urgent_bladder: u16,
    pub low_bladder: u16,
    pub joy_anything_target: u16,
    pub joy_schedule_target: u16,
}

impl Default for DecisionTuning {
    fn default() -> Self {
        Self {
            reconsider_ms: 5_000,
            urgent_food: 150,
            hungry_food: 540,
            urgent_rest: 150,
            tired_rest: 480,
            urgent_bladder: 120,
            low_bladder: 340,
            joy_anything_target: 350,
            joy_schedule_target: 950,
        }
    }
}

impl DecisionTuning {
    pub fn validate(&self) -> Result<(), String> {
        if self.reconsider_ms == 0 || self.reconsider_ms > crate::time::MAX_SAFE_SIM_TIME_MS {
            return Err(
                "decision reconsider_ms must be a positive safe simulation duration".into(),
            );
        }
        if [
            self.urgent_food,
            self.hungry_food,
            self.urgent_rest,
            self.tired_rest,
            self.urgent_bladder,
            self.low_bladder,
            self.joy_anything_target,
            self.joy_schedule_target,
        ]
        .into_iter()
        .any(|n| n > 1000)
            || self.urgent_food > self.hungry_food
            || self.urgent_rest > self.tired_rest
            || self.urgent_bladder > self.low_bladder
        {
            return Err("decision thresholds must be ordered permille values in 0..=1000".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkOption {
    PunchIn,
    PunchOut,
    Personal(PersonalActivityKind),
    LabWork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobGiverKind {
    Attendance,
    Bladder,
    Food,
    Rest,
    Recreation,
    Work,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThinkCondition {
    OffSite,
    OnDuty,
    Leaving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThinkNode {
    Priority(Vec<ThinkNode>),
    PrioritySorter(Vec<ThinkNode>),
    Conditional {
        condition: ThinkCondition,
        child: Box<ThinkNode>,
    },
    JobGiver(JobGiverKind),
}

/// A value snapshot, never a mutable reference into the world being considered.
#[derive(Clone, Debug)]
pub struct ThinkContext {
    pub attendance: AttendanceState,
    pub time_assignment: TimeAssignment,
    pub active: bool,
    pub food: u16,
    pub rest: u16,
    pub joy: u16,
    pub bladder: u16,
    pub return_requested: bool,
    pub tuning: DecisionTuning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThinkCheck {
    pub giver: JobGiverKind,
    pub priority: u16,
    pub produced_job: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionTrace {
    pub checks: Vec<ThinkCheck>,
    pub selected: Option<ThinkOption>,
    pub work_giver: Option<String>,
}

impl ThinkContext {
    pub fn allows(&self, condition: ThinkCondition) -> bool {
        match condition {
            ThinkCondition::OffSite => self.attendance == AttendanceState::OffSite,
            ThinkCondition::OnDuty => self.attendance == AttendanceState::OnDuty,
            ThinkCondition::Leaving => self.time_assignment == TimeAssignment::Sleep,
        }
    }

    pub fn priority(&self, giver: JobGiverKind) -> u16 {
        use JobGiverKind::*;
        use TimeAssignment::{Anything, Joy, Sleep};
        let p = &self.tuning;
        match giver {
            Attendance if self.attendance == AttendanceState::OffSite => {
                if self.active && self.time_assignment != Sleep {
                    9_900
                } else {
                    0
                }
            }
            Attendance => {
                if self.time_assignment == Sleep {
                    9_800
                } else {
                    0
                }
            }
            Bladder if self.bladder < p.urgent_bladder => 9_600,
            Bladder
                if self.bladder < p.low_bladder && self.time_assignment != TimeAssignment::Work =>
            {
                7_300
            }
            Food if self.food < p.urgent_food => 9_500,
            Food if self.food < p.hungry_food && matches!(self.time_assignment, Joy | Anything) => {
                7_500
            }
            Rest if self.rest < p.urgent_rest => 9_400,
            Rest if self.rest < p.tired_rest && self.time_assignment == Joy => 6_800,
            Recreation if !self.return_requested => match self.time_assignment {
                Anything if self.joy < p.joy_anything_target => 6_000,
                Joy if self.joy < p.joy_schedule_target => 7_000,
                _ => 0,
            },
            Work if self.active => match self.time_assignment {
                TimeAssignment::Work => 9_000,
                Anything => 5_500,
                Joy => 2_000,
                // PD Sleep means an off-site shift, not RimWorld's sleep slot.
                Sleep => 0,
            },
            Idle => 1,
            _ => 0,
        }
    }

    pub fn option(&self, giver: JobGiverKind) -> ThinkOption {
        use PersonalActivityKind::*;
        match giver {
            JobGiverKind::Attendance if self.attendance == AttendanceState::OffSite => {
                ThinkOption::PunchIn
            }
            JobGiverKind::Attendance => ThinkOption::PunchOut,
            JobGiverKind::Bladder => ThinkOption::Personal(UseRestroom),
            JobGiverKind::Food => ThinkOption::Personal(EatMeal),
            JobGiverKind::Rest => ThinkOption::Personal(RestCoffee),
            JobGiverKind::Recreation => ThinkOption::Personal(SlackCoffeeChat),
            JobGiverKind::Work => ThinkOption::LabWork,
            JobGiverKind::Idle => ThinkOption::Personal(IdleWander),
        }
    }
}

impl ThinkNode {
    pub fn pawn_root() -> Self {
        use JobGiverKind::*;
        Self::Priority(vec![
            Self::Conditional {
                condition: ThinkCondition::OffSite,
                child: Box::new(Self::JobGiver(Attendance)),
            },
            Self::Conditional {
                condition: ThinkCondition::OnDuty,
                child: Box::new(Self::Priority(vec![
                    Self::Conditional {
                        condition: ThinkCondition::Leaving,
                        child: Box::new(Self::JobGiver(Attendance)),
                    },
                    Self::PrioritySorter(vec![
                        Self::JobGiver(Bladder),
                        Self::JobGiver(Food),
                        Self::JobGiver(Rest),
                        Self::JobGiver(Recreation),
                        Self::JobGiver(Work),
                    ]),
                    Self::JobGiver(Idle),
                ])),
            },
        ])
    }

    // PD's static tree scores a composite by its highest-scored child. The
    // reference allows a separately configured parent priority; this aggregation
    // is a deliberate PD policy, not a claim of identical source behavior.
    fn priority(&self, context: &ThinkContext) -> u16 {
        match self {
            Self::JobGiver(giver) => context.priority(*giver),
            Self::Conditional { condition, child } if context.allows(*condition) => {
                child.priority(context)
            }
            Self::Conditional { .. } => 0,
            Self::Priority(children) | Self::PrioritySorter(children) => children
                .iter()
                .map(|node| node.priority(context))
                .max()
                .unwrap_or(0),
        }
    }

    /// A failed giver is not a job. Continue until a valid proposal exists;
    /// the caller alone reserves and starts that proposal.
    ///
    /// Like the pinned source, `Priority` calls children in declaration order
    /// without interpreting their scores; only `PrioritySorter` filters zero
    /// scores. A giver callback owns domain eligibility, including whether a
    /// zero-scored need/work activity is allowed at this decision boundary.
    pub fn try_issue<T>(
        &self,
        context: &ThinkContext,
        give: &mut impl FnMut(JobGiverKind) -> Option<T>,
        checks: &mut Vec<ThinkCheck>,
    ) -> Option<T> {
        match self {
            Self::Conditional { condition, child } => context
                .allows(*condition)
                .then(|| child.try_issue(context, give, checks))
                .flatten(),
            Self::Priority(children) => children
                .iter()
                .find_map(|node| node.try_issue(context, give, checks)),
            Self::PrioritySorter(children) => {
                let mut nodes: Vec<_> = children
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| node.priority(context) > 0)
                    .collect();
                nodes.sort_by_key(|(index, node)| {
                    (std::cmp::Reverse(node.priority(context)), *index)
                });
                nodes
                    .into_iter()
                    .find_map(|(_, node)| node.try_issue(context, give, checks))
            }
            Self::JobGiver(giver) => {
                let priority = context.priority(*giver);
                let result = give(*giver);
                checks.push(ThinkCheck {
                    giver: *giver,
                    priority,
                    produced_job: result.is_some(),
                });
                result
            }
        }
    }
}
