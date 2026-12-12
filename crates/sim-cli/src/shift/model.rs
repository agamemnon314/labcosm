use serde::{Deserialize, Serialize};
use sim_core::{SkillMask, StationId, WorkerId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub version: String,
    pub id: String,
    pub world: String,
    pub horizon: u64,
    pub people: BTreeMap<WorkerId, Profile>,
    pub work: Vec<Work>,
    #[serde(default)]
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub prefer: StationId,
    pub responsibility: u32,
    pub help: i32,
    #[serde(default)]
    pub experience: BTreeMap<StationId, u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Duty,
    Personal,
    Public,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub id: String,
    pub source: Source,
    pub owner: Option<WorkerId>,
    pub known: u64,
    pub arrival: u64,
    pub release: u64,
    pub due: u64,
    pub choices: Vec<(WorkerId, StationId, u64)>,
    #[serde(default = "SkillMask::none")]
    pub skill: SkillMask,
    #[serde(default)]
    pub confirm: u64,
    #[serde(default)]
    pub helper: Option<WorkerId>,
    #[serde(default)]
    pub interruptible: bool,
    #[serde(default)]
    pub locked: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Event {
    pub tick: u64,
    #[serde(flatten)]
    pub change: Change,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Away { worker: WorkerId, until: u64 },
    Fault { station: StationId },
    Withdraw { id: String },
}

impl Case {
    pub fn validate(&self, view: &sim_core::WorldView) -> Result<(), String> {
        let stations: BTreeSet<_> = view.stations.iter().map(|s| s.id).collect();
        let people: BTreeSet<_> = view.workers.iter().map(|w| w.id).collect();
        if self.version != "shift-v1"
            || self.id.is_empty()
            || self.work.is_empty()
            || self.horizon == 0
            || self.horizon > 1_000_000
            || self.people.keys().copied().collect::<BTreeSet<_>>() != people
            || self.people.values().any(|p| !stations.contains(&p.prefer))
        {
            return Err("invalid version, case, horizon or roster".into());
        }
        let mut ids = BTreeSet::new();
        for w in &self.work {
            let mut pairs = BTreeSet::new();
            if w.id.is_empty()
                || !ids.insert(&w.id)
                || w.known > w.arrival
                || w.arrival > w.release
                || w.release > w.due
                || w.due > self.horizon
                || w.confirm > self.horizon
                || w.choices.is_empty()
                || (w.locked && (w.owner.is_none() || w.choices.len() != 1))
                || (w.owner.is_none() != (w.source == Source::Public))
                || w.owner.is_some_and(|o| !w.choices.iter().any(|c| c.0 == o))
                || w.helper.is_some_and(|h| !people.contains(&h))
                || w.choices.iter().any(|&(p, s, d)| {
                    !people.contains(&p)
                        || w.helper == Some(p)
                        || !stations.contains(&s)
                        || d == 0
                        || d > self.horizon
                        || !pairs.insert((p, s))
                })
            {
                return Err(format!("invalid work {}", w.id));
            }
        }
        // A lock reserves an explicit assignment. Conflicting locks would deadlock.
        let mut reserved_people = BTreeSet::new();
        let mut reserved_stations = BTreeSet::new();
        for w in self.work.iter().filter(|w| w.locked) {
            if !reserved_stations.insert(w.choices[0].1)
                || [w.owner, w.helper]
                    .into_iter()
                    .flatten()
                    .any(|p| !reserved_people.insert(p))
            {
                return Err("conflicting locks".into());
            }
        }
        let mut last = 0;
        for e in &self.events {
            if e.tick < last
                || e.tick >= self.horizon
                || match e.change {
                    Change::Away { worker, until } => {
                        !people.contains(&worker) || until <= e.tick || until > self.horizon
                    }
                    Change::Fault { station } => !stations.contains(&station),
                    Change::Withdraw { ref id } => !ids.contains(id),
                }
            {
                return Err("invalid event or event order".into());
            }
            last = e.tick;
        }
        Ok(())
    }
}
