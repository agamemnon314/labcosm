//! A single physical clock and operational authority for interactive and headless clients.
//! Creation, replay journals and trace are trusted operations. Only observe() is public to a player.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sim_core::{
    Command, CommandOutcome, PhysicalAction, ScenarioDef, StationId as S, WorkerId as P, World,
    WorldIntervention,
};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
mod camera;
pub mod campaign;
mod dispatch;
mod legacy;
mod staff;
mod tour;
pub use tour::LabTour;
pub mod strategy;
#[cfg(test)]
mod tests;
use sim_core::{ProcessStage, SampleId, SampleLocation, StorageSlotId, WorldView};
use staff::{Office, Rules};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: String,
    scene: ScenarioDef,
    rules: Option<Rules>,
    horizon: u64,
    period: u64,
    jobs: Vec<Job>,
    draws: Map<String, Draw>,
    goals: Vec<Value>,
    channels: Vec<String>,
    #[serde(default)]
    private_sensors: bool,
    prior: Value,
    away: Vec<(P, u64, u64)>,
    outages: Vec<(S, u64, u64)>,
    handoff: Vec<(u64, u64)>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Job {
    id: String,
    arrival: u64,
    due: u64,
    p: u32,
    weight: u32,
    owner: P,
    eligible: Vec<P>,
    stations: Vec<S>,
    requires: Map<String, bool>,
}
/// Public empirical support, optionally repeated to represent weights.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Timing {
    setup: Vec<u64>,
    delay: Vec<u64>,
}
fn conditioned(
    support: &[u64],
    lower: u64,
    draw: &mut impl FnMut(u64) -> u64,
) -> Result<u64, String> {
    if support.iter().any(|t| !(1..=10000).contains(t)) {
        return Err("invalid timing prior".into());
    }
    let valid = support.iter().copied().filter(|&t| t >= lower);
    let n = valid.clone().count();
    if n == 0 {
        return Err("history outside timing prior".into());
    }
    Ok(valid.clone().nth(draw(n as u64) as usize).unwrap())
}

#[derive(Clone, Deserialize)]
struct Draw {
    ok: bool,
    setup: u64,
    delay: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    tick: u64,
    version: u64,
    commands: Vec<Directive>,
    observe: Option<Query>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Directive {
    kind: String,
    id: String,
    worker: Option<P>,
    station: Option<S>,
    value: Option<i32>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Query {
    kind: String,
    target: u32,
}
#[derive(Default, Clone)]
struct Card {
    collected: bool,
    output: Option<(u64, S, sim_core::ProcessId)>,
    expires: Option<u64>,
    walking: Option<P>,
    priority: i32,
    lead: Option<P>,
    promise: Option<(P, S)>,
    proposed: Option<(P, S, u64, u64)>,
    generation: u64,
    route: Option<S>,
    loaded: Option<u64>,
    staged: Option<u64>,
    returned: Option<u64>,
    offered: Option<u64>,
}
impl Input {
    fn validate(&self) -> Result<(), String> {
        let mut seen = Set::new();
        let n = self.jobs.len();
        if !matches!(
            (self.version.as_str(), self.rules.is_some()),
            ("operations-team-v1", false) | ("operations-world-v2", true)
        ) || !(8..=2880).contains(&self.period)
            || !self.period.is_multiple_of(8)
            || self.horizon == 0
            || self.horizon > 100000
            || n == 0
            || n > if self.rules.is_some() { 4096 } else { 512 }
            || self.draws.len() != n
            || self.scene.samples.len() != n
            || self.goals.first().is_none_or(|g| g["at"] != 0)
            || self.goals.iter().enumerate().any(|(i, g)| {
                g["version"] != i + 1
                    || g["rule"].is_null()
                    || g["at"].as_u64().is_none_or(|t| {
                        t >= self.horizon || i > 0 && t <= self.goals[i - 1]["at"].as_u64().unwrap()
                    })
            })
            || self
                .channels
                .iter()
                .any(|x| !matches!(x.as_str(), "panel" | "ask" | "camera"))
            || self.handoff.iter().any(|(_, lag)| *lag > self.period)
        {
            return Err("invalid session".into());
        }
        for (i, j) in self.jobs.iter().enumerate() {
            if j.id.is_empty()
                || j.due < j.arrival
                || j.p > 100
                || j.eligible.is_empty()
                || j.stations.is_empty()
                || self.scene.samples[i].id != SampleId(i as u32 + 1)
                || self.scene.samples[i].home_slot != StorageSlotId(i as u32 + 1)
                || j.requires.keys().any(|id| {
                    !seen.contains(id)
                        || self.rules.is_some()
                            && self
                                .jobs
                                .iter()
                                .any(|prior| prior.id == *id && prior.arrival > j.arrival)
                })
                || !seen.insert(j.id.clone())
                || self
                    .draws
                    .get(&j.id)
                    .is_none_or(|d| d.delay > 10000 || d.setup > 10000)
            {
                return Err("invalid job graph, material or draw".into());
            }
        }
        Ok(())
    }
    fn present(&self, p: P, t: u64) -> bool {
        !self
            .away
            .iter()
            .any(|&(id, a, b)| p == id && a <= t && t < b)
    }
    fn lag(&self, t: u64) -> u64 {
        self.handoff
            .iter()
            .rev()
            .find(|x| x.0 <= t)
            .map_or(1, |x| x.1)
    }
}
#[derive(Default, Clone)]
struct Board {
    cards: Vec<Card>,
    results: Map<String, bool>,
    reports: Vec<Value>,
    receipts: Vec<Value>,
    messages: Vec<Value>,
    log: Vec<Value>,
}
impl Board {
    fn receipt(&mut self, id: &str, kind: &str, status: &str) {
        self.receipts
            .push(json!({"id":id,"kind":kind,"status":status}));
    }
    fn update(&mut self, c: &Input, t: u64, version: u64, view: &WorldView, office: &Office) {
        for (i, j) in c.jobs.iter().enumerate() {
            let card = &mut self.cards[i];
            if card.walking.is_some_and(|p| {
                !c.present(p, t) || view.workers.iter().any(|w| w.id == p && !w.busy)
            }) {
                card.walking = None;
            }
            if card.route.is_none() && card.expires.is_some_and(|at| t >= at) {
                card.promise = None;
                card.expires = None;
                card.generation += 1;
                card.walking = None;
                self.receipts
                    .push(json!({"id":j.id,"kind":"assign","status":"expired","tick":t}));
            }
            if let Some((p, s, v, generation)) = card.proposed.take() {
                let old = card.promise.map(|x| x.0);
                let consent = |who: P| {
                    c.present(who, t)
                        && c.rules.as_ref().is_none_or(|r| {
                            r.on_duty(who, t, c.period) && office.persons[&who].until <= t
                        })
                        && view
                            .workers
                            .iter()
                            .any(|w| w.id == who && !w.busy && w.carried_sample.is_none())
                };
                let release = old.is_some_and(consent);
                let take = consent(p);
                let valid = v == version && generation == card.generation && card.route.is_none();
                let accept = valid
                    && release
                    && take
                    && card.route.is_none()
                    && !self.cards.iter().enumerate().any(|(k, a)| {
                        k != i && a.route.is_none() && a.promise.is_some_and(|a| a.0 == p)
                    });
                if accept {
                    self.cards[i].promise = Some((p, s));
                    self.cards[i].walking = None;
                    self.cards[i].generation += 1;
                    self.cards[i].expires = c.rules.as_ref().map(|r| t + r.lease);
                }
                self.log.push(json!({"tick":t,"negotiation":j.id,"generation":generation,"old":old,"release":release,"new":p,"take":take,"valid":valid,"accepted":accept}));
                self.receipt(
                    &j.id,
                    "negotiate",
                    if accept {
                        "accepted"
                    } else if valid {
                        "rejected"
                    } else {
                        "expired"
                    },
                );
            }
            let card = &mut self.cards[i];
            if card.returned.is_none()
                && card.loaded.is_some()
                && let SampleLocation::StorageSlot { slot_id } = view.samples[i].location
            {
                if slot_id == view.samples[i].home_slot {
                    card.returned = Some(t);
                    self.log.push(json!({"tick":t,"return":j.id}));
                } else if card.staged.is_none()
                    && let Some(station) = card.route
                    && c.rules.as_ref().and_then(|r| r.relay(station)) == Some(slot_id)
                {
                    card.staged = Some(t);
                    self.log
                        .push(json!({"tick":t,"staged":j.id,"slot":slot_id}));
                }
            }
            let draw = &c.draws[&j.id];
            if card.returned.is_some_and(|r| r + draw.delay == t) {
                self.results.insert(j.id.clone(), draw.ok);
                self.reports.push(json!({"id":j.id,"tick":t,"ok":draw.ok}));
            }
            if card.offered.is_none()
                && t >= j.arrival
                && j.requires
                    .iter()
                    .all(|(id, b)| self.results.get(id) == Some(b))
            {
                card.offered = Some(t);
            }
        }
    }
    fn command(&mut self, c: &Input, d: &Directive, v: u64, t: u64) -> &'static str {
        let Some(i) = c.jobs.iter().position(|j| j.id == d.id && j.arrival <= t) else {
            return "rejected";
        };
        let j = &c.jobs[i];
        let x = &mut self.cards[i];
        if x.route.is_some() || (c.rules.is_some() && x.offered.is_none()) {
            return "rejected";
        }
        match d.kind.as_str() {
            "priority" if d.value.is_some_and(|p| p.abs_diff(0) <= 100) => {
                x.priority = d.value.unwrap()
            }
            "lead" if x.promise.is_none() && d.worker.is_some_and(|p| j.eligible.contains(&p)) => {
                x.lead = d.worker
            }
            "assign" | "negotiate" => {
                let (Some(p), Some(s)) = (d.worker, d.station) else {
                    return "rejected";
                };
                if x.offered.is_none() || !j.eligible.contains(&p) || !j.stations.contains(&s) {
                    return "rejected";
                }
                if d.kind == "negotiate" && x.promise.is_some() && x.proposed.is_none() {
                    x.proposed = Some((p, s, v, x.generation));
                    return "pending";
                }
                if d.kind != "assign"
                    || x.promise.is_some()
                    || self
                        .cards
                        .iter()
                        .any(|a| a.route.is_none() && a.promise.is_some_and(|a| a.0 == p))
                {
                    return "rejected";
                }
                self.cards[i].promise = Some((p, s));
                self.cards[i].walking = None;
                self.cards[i].generation += 1;
                self.cards[i].expires = c.rules.as_ref().map(|r| t + r.lease);
            }
            _ => return "rejected",
        }
        "accepted"
    }
    fn query(&mut self, c: &Input, q: Query, view: &WorldView, t: u64) {
        if !c.channels.contains(&q.kind) {
            return;
        }
        let data = if q.kind == "ask" {
            let Some(w) = view
                .workers
                .iter()
                .find(|w| w.id == P(q.target) && c.present(w.id, t))
            else {
                return;
            };
            json!({"busy":w.busy,"carrying":w.carried_sample.is_some()})
        } else {
            let Some(s) = view.stations.iter().find(|s| s.id == S(q.target)) else {
                return;
            };
            if q.kind == "panel" {
                json!({"busy":s.is_busy,"outputs":s.output_samples.len(),"offline":s.supply_interrupted})
            } else {
                let pos = s.footprint_pos;
                let people: Vec<_> = view
                    .workers
                    .iter()
                    .filter(|w| {
                        c.present(w.id, t)
                            && w.pos.x.abs_diff(pos.x) <= 3
                            && w.pos.y.abs_diff(pos.y) <= 3
                    })
                    .map(|w| json!([w.pos.x, w.pos.y, w.carried_sample.is_some()]))
                    .collect();
                json!({"pos":pos,"busy":s.is_busy,"outputs":s.output_samples.len(),"people":people})
            }
        };
        self.messages
            .push(json!({"kind":q.kind,"target":q.target,"tick":t,"data":data}));
    }
}

pub struct Session {
    c: Input,
    w: World,
    b: Board,
    office: Office,
    people: Vec<P>,
    raw: String,
    journal: Vec<Value>,
}

impl Session {
    pub fn new(raw: &str) -> Result<Self, String> {
        let mut c: Input = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        c.validate()?;
        if c.rules.is_some() {
            c.outages.sort();
            let mut intervals: Vec<(S, u64, u64)> = vec![];
            for (s, a, b) in c.outages {
                if a >= b {
                    return Err("invalid outage".into());
                }
                if let Some((last, _, end)) = intervals.last_mut()
                    && *last == s
                    && a <= *end
                {
                    *end = (*end).max(b);
                } else {
                    intervals.push((s, a, b))
                }
            }
            c.outages = intervals;
        }
        let w =
            World::new_physical_only(c.scene.clone().split().0).map_err(|e| format!("{e:?}"))?;
        let initial = w.view();
        let people: Vec<_> = initial.workers.iter().map(|p| p.id).collect();
        if c.jobs.iter().any(|j| {
            !people.contains(&j.owner)
                || j.eligible.iter().any(|p| !people.contains(p))
                || j.stations
                    .iter()
                    .any(|s| !initial.stations.iter().any(|st| st.id == *s))
        }) {
            return Err("bad roster".into());
        }
        let b = Board {
            cards: c.jobs.iter().map(|_| Card::default()).collect(),
            ..Board::default()
        };

        let office = Office::new(&c, &people, &initial)?;
        let mut s = Self {
            c,
            w,
            b,
            office,
            people,
            raw: raw.into(),
            journal: vec![],
        };
        s.arrive();
        Ok(s)
    }
    pub fn tick(&self) -> u64 {
        self.w.now_tick().0
    }
    pub fn finished(&self) -> bool {
        self.tick() == self.c.horizon
    }
    fn goal(&self) -> &Value {
        self.c
            .goals
            .iter()
            .rev()
            .find(|g| g["at"].as_u64().unwrap() <= self.tick())
            .unwrap()
    }
    fn arrive(&mut self) {
        let t = self.tick();
        for &(station_id, start, end) in &self.c.outages {
            if t == start || t == end {
                self.w
                    .apply_intervention(WorldIntervention::SetStationSupply {
                        station_id,
                        available: t == end,
                    });
            }
        }
        let view = self.w.view();
        let version = self.goal()["version"].as_u64().unwrap();
        self.b.update(&self.c, t, version, &view, &self.office);
        if let Some(r) = &self.c.rules {
            self.office
                .deliver(&self.c, &mut self.b, &view, &self.w, r, t);
        }
    }
    pub fn observe(&self) -> Value {
        let t = self.tick();
        let c = &self.c;
        let b = &self.b;
        let mut out = if self.finished() {
            json!({"end":true,"tick":t,"reports":b.reports,"receipts":b.receipts})
        } else {
            let jobs: Vec<_> = c.jobs.iter().filter(|j| j.arrival <= t).collect();
            json!({"tick":t,"period":c.period,"horizon":c.horizon,"people":self.people,"jobs":jobs,
                "channels":c.channels,"goal":self.goal(),"prior":c.prior,"messages":b.messages,"reports":b.reports,"receipts":b.receipts})
        };
        if let Some(r) = &c.rules {
            self.office.project(c, b, r, &mut out);
        }
        out
    }
    pub fn trace(&self) -> Value {
        let mut out =
            json!({"log":self.b.log,"events":self.w.physical_events(),"reports":self.b.reports});
        if self.c.rules.is_some() {
            out["journal"] = json!(self.journal);
            out["activity"] = json!(self.office.activity);
        }
        out
    }
    pub fn save(&self) -> String {
        json!({"input":self.raw,"journal":self.journal}).to_string()
    }
    /// Reconstruct every physical job and pending message by deterministic replay.
    pub fn restore(raw: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let mut s = Self::new(v["input"].as_str().ok_or("missing input")?)?;
        for x in v["journal"].as_array().ok_or("missing journal")? {
            if let Some(seed) = x["resample"].as_u64() {
                s.resample(seed)?
            } else {
                s.advance(x.clone())?
            };
        }
        Ok(s)
    }
    /// Trusted training host only. Vary outcomes of announced work and remaining delays.
    /// No new business, external shocks, scheduled absences or goal changes in a sandbox.
    pub fn practice(&self, seed: u64) -> Result<Self, String> {
        let mut fork = Self::restore(&self.save())?;
        fork.resample(seed)?;
        Ok(fork)
    }
    fn resample(&mut self, seed: u64) -> Result<(), String> {
        if self.finished() || !self.c.rules.as_ref().is_some_and(|r| r.practice) {
            return Err("practice disabled".into());
        }
        let now = self.tick();
        self.journal.push(json!({"resample":seed}));
        let c = &mut self.c;
        let timing: Option<Timing> = c
            .prior
            .get("timing")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| "invalid timing prior")?;
        let mut state = seed;
        let mut draw = |n: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 32) % n
        };
        c.away.retain(|&(_, a, _)| a <= now);
        c.outages.retain(|&(_, a, _)| a <= now);
        for (_, _, end) in c.away.iter_mut().filter(|x| x.2 > now) {
            *end = now + 1 + draw(c.period)
        }
        for (_, _, end) in c.outages.iter_mut().filter(|x| x.2 > now) {
            *end = now + 1 + draw(c.period)
        }
        c.goals.retain(|g| g["at"].as_u64().unwrap() <= now);
        c.handoff.retain(|x| x.0 <= now);
        for (i, j) in c.jobs.iter_mut().enumerate() {
            if j.arrival > now {
                j.arrival = c.horizon + 1;
                continue;
            }
            if self.b.results.contains_key(&j.id) {
                continue;
            }
            let d = c.draws.get_mut(&j.id).unwrap();
            d.ok = draw(100) < u64::from(j.p);
            let card = &self.b.cards[i];
            let Some(ref timing) = timing else {
                // Legacy manifests requested a stress fork without a duration model.
                d.setup = card.loaded.map_or(0, |at| now - at) + 1 + draw(5);
                d.delay = card.returned.map_or(0, |at| now - at) + 1 + draw(13);
                continue;
            };
            // Reports have arrived, but this tick's startup attempts have not run.
            // A supply interruption can postpone startup past readiness. Condition
            // on the last uninterrupted opportunity, not on the hidden actual draw.
            let pending = card
                .route
                .and_then(|s| self.w.process(s))
                .is_some_and(|run| run.stage == ProcessStage::Loaded)
                && !card.collected
                && card.output.is_none();
            let opportunity = card.loaded.filter(|_| pending).map_or(0, |at| {
                let mut last = now;
                for &(_, start, stop) in c
                    .outages
                    .iter()
                    .rev()
                    .filter(|&&(s, _, _)| Some(s) == card.route)
                {
                    if start < last && last <= stop {
                        last = start;
                    }
                }
                last.saturating_sub(at)
            });
            d.setup = conditioned(&timing.setup, opportunity, &mut draw)?;
            let earliest = card.returned.map_or(1, |at| now - at + 1);
            d.delay = conditioned(&timing.delay, earliest, &mut draw)?;
        }
        Ok(())
    }
    /// Validate an envelope without reserving its ID or acknowledging work.
    pub fn check(&self, input: &Value) -> Result<(), String> {
        let r = self.c.rules.as_ref().ok_or("unsupported legacy session")?;
        if self.finished() {
            return Err("session ended".into());
        }
        self.office
            .validate(
                &self.c,
                r,
                self.tick(),
                self.goal()["version"].as_u64().unwrap(),
                input,
            )
            .map(|_| ())
    }
    pub fn advance(&mut self, input: Value) -> Result<(), String> {
        self.submit_batch(input)?;
        loop {
            self.advance_one();
            if self.finished() || self.at_boundary() {
                return Ok(());
            }
        }
    }
    fn at_boundary(&self) -> bool {
        self.tick().is_multiple_of(self.c.period / 8)
    }
    fn submit_batch(&mut self, input: Value) -> Result<(), String> {
        if self.finished() {
            return Err("session ended".into());
        }
        let tick = self.tick();
        let v = self.goal()["version"].as_u64().unwrap();
        let view = self.w.view();
        if let Some(r) = &self.c.rules {
            self.office
                .submit(&self.c, &mut self.b, &view, r, tick, &input)?;
            if self.c.private_sensors && input.get("handover").is_some_and(|x| !x.is_null()) {
                // A new manager never inherits the previous manager's camera,
                // point queries or replies already travelling through the office.
                self.office.camera = None;
                self.office.pending.clear();
                self.b.messages.clear();
            }
            self.journal.push(input);
        } else {
            let reply: Reply = serde_json::from_value(input).map_err(|e| e.to_string())?;
            if reply.tick != tick || reply.version != v || reply.commands.len() > 8 {
                return Err("invalid decision".into());
            }
            self.journal.push(
                json!({"tick":tick,"version":v,"commands":reply.commands,"observe":reply.observe}),
            );
            self.b.messages.clear();
            self.b.receipts.clear();
            for d in reply.commands {
                let status = self.b.command(&self.c, &d, v, tick);
                self.b.receipt(&d.id, &d.kind, status);
                self.b
                    .log
                    .push(json!({"tick":tick,"command":d,"status":status}));
            }
            if let Some(q) = reply.observe {
                self.b.query(&self.c, q, &view, tick)
            }
        }
        Ok(())
    }
    fn advance_one(&mut self) {
        let t = self.tick();
        let view = self.w.view();
        if let Some(r) = &self.c.rules {
            self.office
                .work(&self.c, &mut self.b, &mut self.w, &view, r, t);
        } else {
            self.b.work(&self.c, &mut self.w, &view, t);
        }
        advance_physics(&mut self.w);
        self.arrive();
    }
}
/// Common physical boundary for both office policies and the campaign queues.
/// No transport or decision code owns an independent simulator tick.
fn advance_physics(world: &mut World) {
    world.step_tick();
}
/// Obtain an actual launch receipt on a discarded copy without ticking the live world.
pub fn launch_ticks(world: &World, action: &PhysicalAction) -> Result<u64, &'static str> {
    let CommandOutcome::Accepted {
        start_tick,
        expected_end_tick,
        ..
    } = world
        .clone()
        .apply_command(Command::SubmitAction { action: *action })
    else {
        return Err("physical_block");
    };
    expected_end_tick
        .0
        .checked_sub(start_tick.0)
        .ok_or("invalid_forecast")
}
