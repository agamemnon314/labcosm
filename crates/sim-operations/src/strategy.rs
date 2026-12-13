//! Orthogonal, opt-in decision rules. No access to the case, roster, or world.
use super::*;

macro_rules! dimension {
    ($name:ident, $base:ident, $($alt:ident),+) => {
        #[derive(Debug,Default,Copy,Clone,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum $name { #[default] $base, $($alt),+ }
    };
}
dimension!(Priority, Flat, Layered, Conditional);
dimension!(Persistence, Reconsider, Keep, Event);
dimension!(Prediction, Local, None, Reply);
dimension!(Cooperation, Immediate, Promise, Recover);
dimension!(Learning, Practice, None, Feedback);
dimension!(Arbitration, Stable, Rotate);
#[derive(Debug, Default, Copy, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub priority: Priority,
    pub persistence: Persistence,
    pub prediction: Prediction,
    pub cooperation: Cooperation,
    pub learning: Learning,
    pub arbitration: Arbitration,
    pub fallback: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Attention {
    available: Vec<Value>,
    choice: Option<Value>,
}

#[derive(PartialEq, Eq)]
pub enum Channel {
    Direct,
    Invitation,
    Message,
    Wait,
}

impl Policy {
    // Hard directives, then existing obligations, then voluntary work. Within an
    // obligation class layered order prefers execution over organization, then waiting.
    pub fn rank(&self, obligation: i32, kind: Channel, slack: Option<i64>) -> i32 {
        if self.priority == Priority::Flat {
            return obligation;
        }
        let tier = match self.priority {
            Priority::Layered => match kind {
                Channel::Direct | Channel::Invitation => 2,
                Channel::Message => 1,
                Channel::Wait => 0,
            },
            Priority::Conditional => match kind {
                Channel::Direct | Channel::Invitation if slack.is_some_and(|s| s <= 0) => 2,
                Channel::Wait => 0,
                _ => 1,
            },
            Priority::Flat => unreachable!(),
        };
        3 * obligation + tier
    }
    pub fn score(&self, base: i64, cost: u64, slack: i64, unknown: bool) -> i64 {
        if self.prediction == Prediction::None {
            return base;
        }
        base - 5 * cost as i64 - 3 * slack.clamp(-20, 10) - if unknown { 80 } else { 0 }
    }
}
impl Attention {
    /// Compare only the person's currently legal candidates. Time crossing
    /// a priority boundary, a new offer or a changed admission wakes Event.
    pub fn select<T: Copy>(
        &mut self,
        mode: Persistence,
        actions: &mut [(i32, i64, T)],
        key: impl Fn(T) -> Value,
    ) -> bool {
        let available = actions
            .iter()
            .map(|(tier, _, i)| json!([tier, key(*i)]))
            .collect::<Vec<_>>();
        let retain =
            mode == Persistence::Keep || mode == Persistence::Event && self.available == available;
        self.available = available;
        let top = actions.iter().map(|a| a.0).max();
        let mut kept = false;
        if retain
            && let Some(i) = self
                .available
                .iter()
                .position(|a| Some(a) == self.choice.as_ref())
            && Some(actions[i].0) == top
        {
            actions[i].1 = i64::MAX;
            kept = true;
        }
        let best = actions
            .iter()
            .enumerate()
            .max_by_key(|(i, (rank, score, _))| (*rank, *score, std::cmp::Reverse(*i)));
        self.choice = best.map(|(i, _)| self.available[i].clone());
        kept
    }
}
impl Policy {
    pub fn arbitrate<T>(&self, order: &mut [T], t: u64) {
        if self.arbitration == Arbitration::Rotate && !order.is_empty() {
            order.rotate_left(t as usize % order.len());
        }
    }
}
