//! One synchronous query between observation and commit. No live world handle
//! or history of pending external inputs crosses the protocol boundary.
use super::session::Directive;
use super::*;

const ROUNDS: u32 = 24;
const WIDTH: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Forecast {
    oracle: bool,
    rules: Value,
    rounds: u32,
    facts: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    version: String,
    tick: u64,
    plans: Vec<Vec<Directive>>,
}

impl Forecast {
    pub(super) fn new(kind: &str, s: &ScenarioDef, study: Option<&Study>) -> Result<Self, String> {
        if study.is_some_and(|x| {
            x.policy.is_some() || !x.organization.is_empty() || !x.default_treatments()
        }) {
            return Err("forecast-v1 requires the default team".into());
        }
        let rules = json!({
            "room":s.room,"doors":s.doors,"obstacles":s.obstacles,"zones":s.room_zones,
            "staff":std::iter::once(&s.worker).chain(&s.extra_workers).collect::<Vec<_>>(),
            "stations":std::iter::once(&s.station).chain(&s.extra_stations).collect::<Vec<_>>(),
            "schedule":s.schedule_policy,"institution":s.institution,
            "calendar":study.and_then(|v|v.calendar.as_ref())
        });
        Ok(Self {
            oracle: kind == "oracle",
            rules,
            rounds: 0,
            facts: 0,
        })
    }

    // Incremental disclosures are repeated on checkpoint replay. Only public
    // facts, never the trusted decisions table (including rejected events).
    pub(super) fn observe(&mut self, c: &Case, t: u64, facts: &[Value]) -> Value {
        let mut out = json!({"version":"forecast-v1","horizon":c.horizon,"remaining":ROUNDS-self.rounds,"disable_wait":c.disable_wait,
            "announced":c.experiments.iter().filter(|e|e.known==t).collect::<Vec<_>>(),
            "facts":&facts[self.facts..]});
        self.facts = facts.len();
        if t == 0 {
            out["rules"] = self.rules.clone();
        }
        out
    }
}

impl State {
    // Fresh output ledgers. Default team has no applications, attention
    // or communication policy. Branches never own a forecast capability.
    pub(super) fn branch(&self, c: &Case, oracle: bool) -> Self {
        Self {
            orders: c
                .experiments
                .iter()
                .map(|e| (e.id.clone(), self.orders[&e.id].clone()))
                .collect(),
            steps: c
                .experiments
                .iter()
                .flat_map(|e| &e.steps)
                .map(|s| (s.id.clone(), self.steps[&s.id].clone()))
                .collect(),
            cursor: if oracle { self.cursor } else { 0 },
            memory: self.memory.clone(),
            away: self.away.clone(),
            wait: self.wait.clone(),
            calendar: self.calendar.clone(),
            study: self.study.clone(),
            physical_cursor: self.physical_cursor,
            ..Self::default()
        }
    }

    pub(super) fn preview(
        &mut self,
        c: &Case,
        w: &World,
        mode: &str,
        raw: &Value,
    ) -> Result<Value, String> {
        let query: Query = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
        let f = self.forecast.as_ref().ok_or("forecast disabled")?;
        let t = w.now_tick().0;
        if query.version != "forecast-v1"
            || query.tick != t
            || f.rounds >= ROUNDS
            || !(1..=WIDTH).contains(&query.plans.len())
            || raw["plans"]
                .as_array()
                .unwrap()
                .iter()
                .map(Value::to_string)
                .collect::<Set<_>>()
                .len()
                != query.plans.len()
        {
            return Err("stale, duplicate or over-budget forecast".into());
        }
        let mut projected = c.clone();
        if !f.oracle {
            projected.experiments.retain(|e| e.known <= t);
            projected.events.clear();
            projected.boundaries.clear();
        }
        let mut evaluations = vec![];
        for actions in query.plans {
            let mut world = w.clone();
            let mut future = self.branch(&projected, f.oracle);
            future.execute(&projected, &mut world, mode, actions)?;
            // events() already ran for this tick. Silent continuation thereafter.
            future.progress(&projected, &mut world)?;
            while world.now_tick().0 < c.horizon {
                future.advance(&projected, &mut world, "none", false, None)?;
            }
            let deliveries: Map<_, _> = projected
                .experiments
                .iter()
                .filter(|e| e.known <= t)
                .map(|e| {
                    let o = &future.orders[&e.id];
                    (
                        &e.id,
                        o.completed.filter(|_| o.delivered).map(|at| at + e.confirm),
                    )
                })
                .collect();
            let timeline: Vec<_> = future
                .facts
                .iter()
                .filter(|x| {
                    matches!(
                        x["kind"].as_str(),
                        Some(
                            "start"
                                | "stopped"
                                | "physical"
                                | "setup_complete"
                                | "delivery"
                                | "window_failed"
                                | "withdrawn"
                        )
                    )
                })
                .map(|x| {
                    json!([
                        x["tick"],
                        x["kind"],
                        x["id"],
                        x["step"],
                        x["job"],
                        x["data"]["worker"],
                        x["data"]["station"]
                    ])
                })
                .collect();
            evaluations.push(json!({"results":future.replies,"delivery":deliveries,"extra":future.calendar.extra_ticks(),
                "timeline":timeline,"ticks":c.horizon-t}));
        }
        self.forecast.as_mut().unwrap().rounds += 1;
        Ok(json!({"version":"forecast-v1","tick":t,"branches":evaluations}))
    }
}
