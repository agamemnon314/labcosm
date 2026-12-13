use super::*;
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    pub version: String,
    pub id: String,
    pub world: String,
    pub horizon: u64,
    pub people: Map<P, Profile>,
    pub experiments: Vec<Experiment>,
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub boundaries: Vec<u64>,
    #[serde(default)]
    pub disable_wait: bool,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Experiment {
    pub id: String,
    pub source: Source,
    pub owner: Option<P>,
    pub leads: Vec<P>,
    pub known: u64,
    pub arrival: u64,
    pub due: u64,
    #[serde(default)]
    pub confirm: u64,
    pub steps: Vec<Step>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub id: String,
    pub choices: Vec<(P, S, u64)>,
    #[serde(default)]
    pub after: Vec<String>,
    #[serde(default)]
    pub release: u64,
    #[serde(default)]
    pub min_lag: u64,
    pub max_lag: Option<u64>,
    #[serde(default = "SkillMask::none")]
    pub skill: SkillMask,
    pub witness: Option<P>,
    pub auto_ticks: Option<u64>,
    #[serde(default)]
    pub interruptible: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct Order {
    pub lead: Option<P>,
    pub failed: bool,
    pub completed: Option<u64>,
    pub delivered: bool,
    pub withdrawn: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Request {
    pub from: P,
    pub to: P,
    pub until: u64,
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub responded: bool,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct Exec {
    pub generation: u64,
    pub request: Option<Request>,
    pub running: Option<Run>,
    pub done: Option<u64>,
    pub paused: bool,
    pub forced: Option<(P, S)>,
}
impl Exec {
    pub fn committed_to(&self, worker: P) -> bool {
        self.forced.is_some_and(|(p, _)| p == worker)
            || self
                .request
                .as_ref()
                .is_some_and(|r| r.accepted && r.to == worker)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Run {
    pub person: P,
    pub station: S,
    pub job: JobId,
    pub members: Map<P, JobId>,
    pub estimate: u64,
    pub stopping: bool,
    pub process: Option<sim_core::ProcessId>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct Memory {
    pub last: Option<S>,
    pub practice: Map<S, u32>,
    pub retry: Map<String, Retry>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub retry_peer: Map<String, Map<P, u64>>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Retry {
    pub until: u64,
    pub count: u64,
    pub generation: Option<u64>,
}
#[derive(Serialize, Deserialize, Default)]
pub(super) struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast: Option<Forecast>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study: Option<Study>,
    #[serde(default, skip_serializing_if = "Calendar::is_disabled")]
    pub calendar: Calendar,
    #[serde(default, skip_serializing_if = "Office::empty")]
    pub office: Office,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub communication: Vec<Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub attention: Map<P, Attention>,
    pub orders: Map<String, Order>,
    pub steps: Map<String, Exec>,
    pub memory: Map<P, Memory>,
    pub away: Map<P, u64>,
    pub wait: Map<P, u64>,
    pub cursor: usize,
    pub physical_cursor: usize,
    pub facts: Vec<Value>,
    pub decisions: Vec<Value>,
    pub frames: Vec<Value>,
    pub replies: Vec<Value>,
    pub wake: bool,
    pub next: Option<u64>,
}
impl Case {
    pub fn init(&self, world: &World) -> Result<State, String> {
        let v = world.view();
        let staff: Map<_, _> = v.workers.iter().map(|p| (p.id, p.skills)).collect();
        let stations: Set<_> = v.stations.iter().map(|s| s.id).collect();
        let mut st = State {
            wake: true,
            ..State::default()
        };
        if self.id.is_empty()
            || self.horizon == 0
            || self.horizon > 1000000
            || self.experiments.is_empty()
            || staff.keys().ne(self.people.keys())
            || self.people.values().any(|p| !stations.contains(&p.prefer))
            || self.boundaries.windows(2).any(|w| w[0] >= w[1])
            || self.boundaries.iter().any(|&b| b == 0 || b >= self.horizon)
        {
            return Err("invalid case, boundaries or roster".into());
        }
        for &p in staff.keys() {
            st.memory.insert(p, Memory::default());
        }
        for e in &self.experiments {
            if e.id.is_empty()
                || e.steps.is_empty()
                || st.orders.contains_key(&e.id)
                || e.leads.is_empty()
                || e.leads.iter().any(|p| !staff.contains_key(p))
                || e.leads.iter().collect::<Set<_>>().len() != e.leads.len()
                || e.owner.is_some_and(|p| !e.leads.contains(&p))
                || (e.source == Source::Public) != e.owner.is_none()
                || e.known > e.arrival
                || e.arrival > e.due
                || e.due > self.horizon
                || e.confirm > self.horizon
            {
                return Err(format!("invalid experiment {}", e.id));
            }
            st.orders.insert(
                e.id.clone(),
                Order {
                    lead: e.owner,
                    ..Order::default()
                },
            );
            let mut seen = Set::new();
            for s in &e.steps {
                let mut pairs = Set::new();
                if s.id.is_empty()
                    || st.steps.contains_key(&s.id)
                    || s.after.iter().any(|a| !seen.contains(a))
                    || s.choices.is_empty()
                    || s.release > self.horizon
                    || s.min_lag > self.horizon
                    || s.max_lag.is_some_and(|m| m < s.min_lag || m > self.horizon)
                    || s.after.iter().collect::<Set<_>>().len() != s.after.len()
                    || s.auto_ticks
                        .is_some_and(|d| d == 0 || d > self.horizon || s.witness.is_some())
                    || s.witness.is_some_and(|p| {
                        !staff.contains_key(&p)
                            || e.leads.iter().any(|l| !s.choices.iter().any(|c| c.0 == *l))
                    })
                    || s.choices.iter().any(|&(p, x, d)| {
                        !pairs.insert((p, x))
                            || !stations.contains(&x)
                            || staff.get(&p).is_none_or(|sk| !sk.satisfies(s.skill))
                            || Some(p) == s.witness
                            || d == 0
                            || d > self.horizon
                    })
                {
                    return Err(format!(
                        "invalid step {} (topological order, eligibility, window or choices)",
                        s.id
                    ));
                }
                seen.insert(s.id.clone());
                st.steps.insert(s.id.clone(), Exec::default());
            }
        }
        let mut last = 0;
        for event in &self.events {
            if event.tick < last
                || event.tick >= self.horizon
                || match &event.change {
                    Change::Away { worker, until } => {
                        !staff.contains_key(worker) || *until <= event.tick || *until > self.horizon
                    }
                    Change::Fault { station } => !stations.contains(station),
                    Change::Withdraw { id } => !st.orders.contains_key(id),
                }
            {
                return Err("invalid event".into());
            }
            last = event.tick
        }
        Ok(st)
    }
}
impl State {
    pub fn record(
        &mut self,
        t: u64,
        kind: &str,
        e: &Experiment,
        s: Option<&Step>,
        job: Option<JobId>,
        data: Value,
    ) {
        self.wake = true;
        self.facts.push(json!({"seq":self.facts.len(),"tick":t,"kind":kind,"id":e.id,"lead":self.orders[&e.id].lead,
   "step":s.map(|s|&s.id),"job":job,"data":data}));
    }
    pub fn window(&self, e: &Experiment, s: &Step) -> Option<(u64, Option<u64>)> {
        let mut at = e.arrival;
        for prior in &s.after {
            at = at.max(self.steps[prior].done?);
        }
        Some((s.release.max(at + s.min_lag), s.max_lag.map(|m| at + m)))
    }
    pub fn ready(&self, e: &Experiment, s: &Step, t: u64) -> bool {
        let x = &self.steps[&s.id];
        !self.orders[&e.id].failed
            && x.running.is_none()
            && x.done.is_none()
            && self
                .window(e, s)
                .is_some_and(|(a, b)| a <= t && b.is_none_or(|b| t <= b))
    }
}
