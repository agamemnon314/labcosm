//! Continuous material handling session. The client on this pipe is the trusted
//! recorder/renderer. The policy never receives the scene or raw camera projection.
use super::*;
use sim_core::{ProcessStage, SampleId, SampleLocation, StorageSlotId, WorldView};
use std::io::{self, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: String,
    scene: ScenarioDef,
    horizon: u64,
    period: u64,
    jobs: Vec<Job>,
    draws: Map<String, Draw>,
    goals: Vec<Value>,
    channels: Vec<String>,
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
#[derive(Deserialize)]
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    kind: String,
    target: u32,
}
#[derive(Default)]
struct Card {
    walking: Option<P>,
    priority: i32,
    lead: Option<P>,
    promise: Option<(P, S)>,
    proposed: Option<(P, S, u64, u64)>,
    generation: u64,
    route: Option<S>,
    loaded: Option<u64>,
    returned: Option<u64>,
    offered: Option<u64>,
}
impl Input {
    fn validate(&self) -> Result<(), String> {
        let mut seen = Set::new();
        let n = self.jobs.len();
        if self.version != "operations-team-v1"
            || !(8..=2880).contains(&self.period)
            || !self.period.is_multiple_of(8)
            || self.horizon == 0
            || self.horizon > 100000
            || n == 0
            || n > 512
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
                || j.requires.keys().any(|id| !seen.contains(id))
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
#[derive(Default)]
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
    fn update(&mut self, c: &Input, t: u64, version: u64, view: &WorldView) {
        for (i, j) in c.jobs.iter().enumerate() {
            let card = &mut self.cards[i];
            if card.walking.is_some_and(|p| {
                !c.present(p, t) || view.workers.iter().any(|w| w.id == p && !w.busy)
            }) {
                card.walking = None;
            }
            if let Some((p, s, v, generation)) = card.proposed.take() {
                let old = card.promise.map(|x| x.0);
                let consent = |who: P| {
                    c.present(who, t)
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
                && matches!(view.samples[i].location, SampleLocation::StorageSlot { .. })
            {
                card.returned = Some(t);
                self.log.push(json!({"tick":t,"return":j.id}));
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
        if x.route.is_some() {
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

    fn work(&mut self, c: &Input, w: &mut World, view: &WorldView, t: u64) {
        use SampleLocation::*;
        for (i, item) in view.samples.iter().enumerate() {
            let j = &c.jobs[i];
            if let InsideStation { station_id } = item.location {
                let first = *self.cards[i].loaded.get_or_insert(t);
                if let Some(run) = w.process(station_id)
                    && run.stage == ProcessStage::Loaded
                    && t >= first + c.draws[&j.id].setup
                {
                    let action = PhysicalAction::StartProcess {
                        station_id,
                        process_id: run.id,
                    };
                    if w.check_action(&action).is_ok() {
                        w.apply_command(Command::SubmitAction { action });
                    }
                }
            }
        }
        for worker in &view.workers {
            let p = worker.id;
            if worker.busy || !c.present(p, t) {
                continue;
            }
            let mut actions = vec![];
            for (i, item) in view.samples.iter().enumerate() {
                let job = &c.jobs[i];
                let card = &self.cards[i];
                let Some(at) = card.offered else { continue };
                if card.returned.is_some() || !job.eligible.contains(&p) {
                    continue;
                }
                let sample_id = item.id;
                let worker_id = p;
                let (rank, station, action) = match item.location {
                    CarriedBy { worker_id: who } if who == p => {
                        let Some(station_id) = card.route else {
                            continue;
                        };
                        if card.loaded.is_none() {
                            (
                                0,
                                station_id,
                                PhysicalAction::LoadChamber {
                                    worker_id,
                                    sample_id,
                                    station_id,
                                },
                            )
                        } else {
                            (
                                0,
                                station_id,
                                PhysicalAction::PlaceSample {
                                    worker_id,
                                    sample_id,
                                    slot_id: item.home_slot,
                                },
                            )
                        }
                    }
                    StationOutput { station_id } if worker.carried_sample.is_none() => {
                        let Some(process_id) = w.sample_process(item.id) else {
                            continue;
                        };
                        (
                            1,
                            station_id,
                            PhysicalAction::TakeFromRun {
                                worker_id,
                                sample_id,
                                station_id,
                                process_id,
                            },
                        )
                    }
                    StorageSlot { slot_id }
                        if card.route.is_none() && worker.carried_sample.is_none() =>
                    {
                        let lead = card.lead.unwrap_or(job.owner);
                        if card
                            .promise
                            .map_or(p != lead && t < at + c.lag(at), |(who, _)| who != p)
                        {
                            continue;
                        }
                        // A pickup reserves the delivery destination until the chamber takes the sample.
                        let Some(s) = job.stations.iter().copied().find(|s| {
                            card.promise.is_none_or(|(_, target)| *s == target)
                                && !self
                                    .cards
                                    .iter()
                                    .any(|o| o.route == Some(*s) && o.loaded.is_none())
                        }) else {
                            continue;
                        };
                        (
                            if card.promise.is_some() { 2 } else { 3 },
                            s,
                            PhysicalAction::PickupSample {
                                worker_id,
                                sample_id,
                                slot_id,
                            },
                        )
                    }
                    _ => continue,
                };
                actions.push(((rank, -card.priority, job.due, i), station, action));
            }
            actions.sort_by_key(|a| a.0);
            for ((_, _, _, i), station, mut action) in actions {
                if self.cards[i].walking.is_some_and(|other| other != p) {
                    continue;
                }
                let destination = match action {
                    PhysicalAction::PickupSample { slot_id, .. }
                    | PhysicalAction::PlaceSample { slot_id, .. } => {
                        c.scene
                            .storage_slots
                            .iter()
                            .find(|s| s.id == slot_id)
                            .unwrap()
                            .interaction_pos
                    }
                    _ => {
                        view.stations
                            .iter()
                            .find(|s| s.id == station)
                            .unwrap()
                            .interaction_pos
                    }
                };
                if destination != worker.pos {
                    action = PhysicalAction::MoveWorker {
                        worker_id: p,
                        destination,
                    };
                }
                if w.check_action(&action).is_err() {
                    continue;
                }
                if let CommandOutcome::Accepted { job_id, .. } =
                    w.apply_command(Command::SubmitAction { action })
                {
                    for a in &mut self.cards {
                        if a.walking == Some(p) {
                            a.walking = None
                        }
                    }
                    if matches!(action, PhysicalAction::MoveWorker { .. }) {
                        self.cards[i].walking = Some(p)
                    }
                    if matches!(action, PhysicalAction::PickupSample { .. }) {
                        self.cards[i].route = Some(station);
                    }
                    self.log.push(json!({"tick":t,"job":c.jobs[i].id,"lead":self.cards[i].lead.unwrap_or(c.jobs[i].owner),"physical":job_id,"action":action}));
                    break;
                }
            }
        }
    }
}
fn send(data: &Value) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{data}")
        .and_then(|_| stdout.flush())
        .map_err(|e| e.to_string())
}
pub(in crate::shift) fn run(args: &[String], raw: &str) -> Result<(), String> {
    if args.len() != 2 {
        return Err("team case and trusted trace required".into());
    }
    let c: Input = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    c.validate()?;
    let mut w =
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
    let mut b = Board {
        cards: c.jobs.iter().map(|_| Card::default()).collect(),
        ..Board::default()
    };
    loop {
        let t = w.now_tick().0;
        for &(station_id, start, end) in &c.outages {
            if t == start || t == end {
                w.apply_intervention(WorldIntervention::SetStationSupply {
                    station_id,
                    available: t == end,
                });
            }
        }
        let view = w.view();
        let goal = c
            .goals
            .iter()
            .rev()
            .find(|g| g["at"].as_u64().unwrap() <= t)
            .unwrap();
        let version = goal["version"].as_u64().unwrap();
        b.update(&c, t, version, &view);
        if t == c.horizon {
            fs::write(
                &args[1],
                json!({"log":b.log,"events":w.physical_events(),"reports":b.reports}).to_string(),
            )
            .map_err(|e| e.to_string())?;
            return send(&json!({"end":true,"tick":t,"reports":b.reports,"receipts":b.receipts}));
        }
        if t.is_multiple_of(c.period / 8) {
            let jobs: Vec<_> = c.jobs.iter().filter(|j| j.arrival <= t).collect();
            send(
                &json!({"tick":t,"period":c.period,"horizon":c.horizon,"people":people,"jobs":jobs,
 "channels":c.channels,"goal":goal,"prior":c.prior,"messages":b.messages,"reports":b.reports,"receipts":b.receipts}),
            )?;
            b.messages.clear();
            b.receipts.clear();
            let mut line = String::new();
            io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            let reply: Reply = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if reply.tick != t || reply.version != version || reply.commands.len() > 8 {
                return Err("invalid decision".into());
            }
            for d in reply.commands {
                let status = b.command(&c, &d, version, t);
                b.receipt(&d.id, &d.kind, status);
                b.log.push(json!({"tick":t,"command":d,"status":status}));
            }
            if let Some(q) = reply.observe {
                b.query(&c, q, &view, t)
            }
        }
        b.work(&c, &mut w, &view, t);
        w.step_tick();
    }
}
