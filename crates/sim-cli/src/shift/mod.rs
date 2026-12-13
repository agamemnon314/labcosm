//! Host for synthetic work on a physical-only world. No workflow orders are installed.
mod model;
mod policy;
mod session;
mod v2;
use model::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sim_core::{
    Command, CommandOutcome, JobId, PhysicalAction, ScenarioDef, StationId, WorkerAction,
    WorkerControl, WorkerId, World, WorldIntervention,
};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Ticket {
    owner: Option<WorkerId>,
    station: Option<StationId>,
    go: bool,
    invited: bool,
    running: Option<JobId>,
    finished: Option<u64>,
    delivered: bool,
    withdrawn: bool,
    stopping: bool,
    suspended: bool,
    managed: bool,
    members: BTreeMap<WorkerId, JobId>,
    completed_job: Option<JobId>,
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    tickets: BTreeMap<String, Ticket>,
    away: BTreeMap<WorkerId, u64>,
    wait: BTreeMap<WorkerId, u64>,
    cursor: usize,
    facts: Vec<Value>,
    decisions: Vec<Value>,
    frames: Vec<Value>,
    replies: Vec<Value>,
    next_observation: u64,
}
#[derive(Serialize, Deserialize)]
struct Checkpoint {
    config: Value,
    world: String,
    state: State,
}

impl State {
    // A released, locked commitment has priority on its named person and station.
    // Ambiguous locked assignments are rejected in Case::validate.
    fn reserved(&self, case: &Case, t: u64, id: &str, p: WorkerId, s: Option<StationId>) -> bool {
        case.work.iter().any(|w| {
            w.id != id
                && w.locked
                && w.release <= t
                && self.tickets[&w.id].finished.is_none()
                && (w.owner == Some(p) || w.helper == Some(p) || Some(w.choices[0].1) == s)
        })
    }

    fn fact(&mut self, tick: u64, kind: &str, id: &str, job: JobId, details: Value) {
        self.facts.push(json!({"seq":self.facts.len(),"tick":tick,"kind":kind,"id":id,"job":job,"data":details}));
    }

    // Consume actual completions, never the estimated end in an acknowledgement.
    fn settle(&mut self, case: &Case, world: &World) -> Result<(), String> {
        let v = world.view();
        let t = v.now_tick.0;
        for w in &case.work {
            if let Some(j) = self.tickets[&w.id].running {
                let done = v.completions.iter().find(|c| c.job_id == j);
                let cancelled = v.cancellations.iter().find(|c| c.job_id == Some(j));
                if done.is_none() && cancelled.is_none() {
                    if !v.workers.iter().any(|p| p.active_job_id == Some(j)) {
                        return Err(format!("missing receipt for {} job {:?}", w.id, j));
                    }
                    continue;
                }
                let x = self.tickets.get_mut(&w.id).unwrap();
                let members = std::mem::take(&mut x.members);
                if members.is_empty()
                    || v.reservations
                        .iter()
                        .any(|r| members.values().any(|id| *id == r.job_id))
                    || v.workers.iter().any(|p| {
                        p.active_job_id
                            .is_some_and(|id| members.values().any(|m| *m == id))
                    })
                {
                    return Err("premature release".into());
                }
                let release = json!({"members":members,"station":x.station});
                x.running = None;
                let requested_stop = std::mem::take(&mut x.stopping);
                x.go = false;
                if let Some(record) = done {
                    x.finished = Some(record.completed_tick.0);
                    x.completed_job = Some(j);
                    self.fact(t, "physical", &w.id, j, json!(record));
                } else {
                    x.station = None;
                    // An explicit management stop needs a fresh command. A physical
                    // failure simply returns the ticket to its existing owner.
                    x.suspended = requested_stop;
                    self.fact(t, "stopped", &w.id, j, json!(cancelled));
                }
                self.fact(t, "release", &w.id, j, release);
            }
            let x = self.tickets.get_mut(&w.id).unwrap();
            if !x.delivered && !x.withdrawn && x.finished.is_some_and(|f| f + w.confirm <= t) {
                x.delivered = true;
                let job = x.completed_job.ok_or("missing delivery provenance")?;
                self.fact(t, "delivery", &w.id, job, json!({}));
            }
        }
        Ok(())
    }

    fn events(&mut self, case: &Case, world: &mut World) {
        let t = world.now_tick().0;
        self.wait.retain(|_, until| *until > t);
        self.away.retain(|worker, until| {
            if *until == t {
                self.decisions.push(json!({"tick":t,"returned":worker}));
            }
            *until > t
        });
        for w in &case.work {
            if w.arrival == t {
                self.decisions.push(json!({"tick":t,"arrival":w.id}));
            }
            if w.locked && w.release == t {
                for worker in [w.owner, w.helper].into_iter().flatten() {
                    self.wait.remove(&worker);
                    for x in self
                        .tickets
                        .values_mut()
                        .filter(|x| x.go && x.owner == Some(worker))
                    {
                        x.go = false;
                        x.station = None;
                    }
                }
            }
        }
        while let Some(event) = case.events.get(self.cursor).filter(|e| e.tick == t) {
            let outcome = match event.change {
                Change::Withdraw { ref id } => {
                    let ticket = self.tickets.get_mut(id).unwrap();
                    if let Some(job) = ticket.completed_job
                        && !ticket.delivered
                        && !ticket.withdrawn
                    {
                        ticket.withdrawn = true;
                        self.fact(t, "withdrawn", id, job, json!({}));
                        json!({"status":"withdrawn"})
                    } else {
                        json!({"status":"not_awaiting_confirmation"})
                    }
                }
                Change::Fault { station } => {
                    json!(world.apply_intervention(WorldIntervention::FaultStation {
                        station_id: station
                    }))
                }
                Change::Away { worker, until } => {
                    self.away
                        .entry(worker)
                        .and_modify(|u| *u = (*u).max(until))
                        .or_insert(until);
                    let busy = world.worker_port(worker).unwrap().observe().worker.busy;
                    json!({"status":if busy{"finishing"}else{"away"}})
                }
            };
            self.decisions
                .push(json!({"tick":t,"index":self.cursor,"event":event,"outcome":outcome}));
            self.cursor += 1;
        }
        for (&worker, &until) in &self.away {
            if !world.worker_port(worker).unwrap().observe().worker.busy {
                self.decisions
                    .push(json!({"tick":t,"absent":worker,"until":until}));
            }
        }
        // A pending commitment is offered for handoff. It changes hands only at acceptance.
        for w in &case.work {
            let x = &self.tickets[&w.id];
            if w.arrival <= t
                && x.running.is_none()
                && x.finished.is_none()
                && !w.locked
                && !x.suspended
                && !x.managed
                && x.owner
                    .or(w.owner)
                    .is_some_and(|p| self.away.contains_key(&p))
                && x.station.is_none()
            {
                self.decisions
                    .push(json!({"tick":t,"handoff_offer":w.id,"from":x.owner.or(w.owner)}));
            }
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}
fn write(path: &str, value: &impl Serialize) -> Result<(), String> {
    fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
struct Options<'a> {
    mode: &'a str,
    profiles: bool,
    save: Option<(u64, &'a String)>,
    resume: Option<&'a String>,
    fork: bool,
    study: Option<&'a String>,
    forecast: Option<&'a str>,
}
fn parse_options(args: &[String], allow_fork: bool) -> Result<Options<'_>, String> {
    let mut mode = "none";
    let mut profiles = false;
    let mut save = None;
    let mut resume = None;
    let mut fork = false;
    let mut study = None;
    let mut forecast = None;
    let mut it = args[2..].iter();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(flag) = it.next() {
        if !seen.insert(flag) {
            return Err(format!("duplicate option {flag}"));
        }
        if matches!(flag.as_str(), "--fork" | "--resume") && resume.is_some() {
            return Err("choose exactly one checkpoint source".into());
        }
        match flag.as_str() {
            "--session" => mode = it.next().ok_or("missing mode")?,
            "--profiles" => profiles = true,
            "--save-at" => {
                save = Some((
                    it.next()
                        .ok_or("missing tick")?
                        .parse::<u64>()
                        .map_err(|e| e.to_string())?,
                    it.next().ok_or("missing path")?,
                ))
            }
            "--forecast" if allow_fork => {
                forecast = Some(it.next().ok_or("missing forecast mode")?.as_str())
            }
            "--study" if allow_fork => study = Some(it.next().ok_or("missing study policy")?),
            "--fork" if allow_fork => {
                fork = true;
                resume = Some(it.next().ok_or("missing checkpoint")?)
            }
            "--resume" => resume = Some(it.next().ok_or("missing checkpoint")?),
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    if !matches!(mode, "assign" | "full" | "none") || profiles && mode == "none" {
        return Err("invalid manager scope".into());
    }
    if fork && save.is_some() {
        return Err("a counterfactual must replay from its original checkpoint".into());
    }

    if forecast.is_some() && (!profiles || !matches!(forecast, Some("known" | "oracle"))) {
        return Err("forecast needs a profiled v2 manager and known or oracle".into());
    }
    Ok(Options {
        forecast,
        mode,
        profiles,
        save,
        resume,
        fork,
        study,
    })
}

#[test]
fn reject_ambiguous_replay_and_scope_options() {
    for flags in [
        "--resume a --fork b",
        "--fork a --resume b",
        "--session assign --session full",
        "--save-at 2 a --save-at 6 b",
    ] {
        let args = format!("scenario out {flags}")
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert!(parse_options(&args, true).is_err(), "{flags}");
    }
}
fn restore(
    case: &Case,
    config: &Value,
    mut initial: World,
    mut prefix: State,
    options: &Options<'_>,
) -> Result<(World, State), String> {
    let Options {
        mode,
        profiles,
        resume,
        ..
    } = *options;
    let pair = if let Some(file) = resume {
        let saved: Checkpoint =
            serde_json::from_str(&read(Path::new(file))?).map_err(|e| e.to_string())?;
        if saved.config != *config {
            return Err("checkpoint configuration mismatch".into());
        }
        let restored = World::load_snapshot_json(&saved.world).map_err(|e| e.to_string())?;
        if restored.now_tick().0 > case.horizon {
            return Err("snapshot after horizon".into());
        }
        // Verify the trusted prefix independently of serialized tickets, including consumed replies.
        while initial.now_tick().0 < restored.now_tick().0 {
            prefix.events(case, &mut initial);
            if mode != "none" && initial.now_tick().0 >= prefix.next_observation {
                let frame = saved
                    .state
                    .frames
                    .get(prefix.frames.len())
                    .ok_or("missing manager reply")?;
                prefix.manage(case, &mut initial, mode, profiles, Some(&frame["reply"]))?;
            }
            prefix.decide(case, &mut initial);
            initial.step_tick();
            prefix.settle(case, &initial)?;
        }
        if initial.save_snapshot() != restored.save_snapshot()
            || json!(prefix) != json!(saved.state)
        {
            return Err("checkpoint diverges from replay".into());
        }
        (restored, saved.state)
    } else {
        (initial, prefix)
    };
    Ok(pair)
}
pub fn run(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err("expected case.json trace.json".into());
    }
    let base = Path::new(&args[0]);
    let raw = read(base)?;
    match serde_json::from_str::<Value>(&raw).map_err(|e| e.to_string())?["version"].as_str() {
        Some("shift-v2") => return v2::run(args, &raw),
        Some("operations-pilot-v1") => return v2::operations::run(args, &raw),
        Some("operations-team-v1" | "operations-world-v2") => return v2::team::run(args, &raw),
        Some("research-v1") => return v2::research(args, &raw),
        _ => {}
    }
    let case: Case = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let scene = read(&base.parent().unwrap().join(&case.world))?;
    let scenario: ScenarioDef = serde_json::from_str(&scene).map_err(|e| e.to_string())?;
    let opts = parse_options(args, false)?;
    let Options {
        mode,
        profiles,
        save,
        ..
    } = opts;
    let config = json!({"case":case,"scene":scene,"mode":mode,"profiles":profiles});
    let initial = World::new_physical_only(scenario.split().0).map_err(|e| e.to_string())?;
    case.validate(&initial.view())?;
    let prefix = State {
        tickets: case
            .work
            .iter()
            .map(|w| (w.id.clone(), Ticket::default()))
            .collect(),
        ..Default::default()
    };
    let (mut world, mut state) = restore(&case, &config, initial, prefix, &opts)?;
    if save.is_some_and(|(t, _)| t < world.now_tick().0 || t > case.horizon) {
        return Err("checkpoint tick out of range".into());
    }
    if state.cursor
        != case
            .events
            .iter()
            .take_while(|e| e.tick < world.now_tick().0)
            .count()
        || state.tickets.len() != case.work.len()
        || case.work.iter().any(|w| !state.tickets.contains_key(&w.id))
    {
        return Err("invalid checkpoint state".into());
    }
    loop {
        let t = world.now_tick().0;
        if let Some((at, file)) = save
            && at == t
        {
            let snap = Checkpoint {
                config: config.clone(),
                world: world.save_snapshot_json().map_err(|e| e.to_string())?,
                state,
            };
            write(file, &snap)?;
            state = snap.state;
        }
        if t == case.horizon {
            break;
        }
        state.events(&case, &mut world);
        if mode != "none" && t >= state.next_observation {
            state.manage(&case, &mut world, mode, profiles, None)?;
        }
        state.decide(&case, &mut world);
        world.step_tick();
        state.settle(&case, &world)?;
    }
    let report = json!({"version":"shift-v1","case":case.id,"horizon":case.horizon,"mode":mode,"profiles":profiles,
    "manifest":manifest,"fact_count":state.facts.len(),
    "observed_until":world.now_tick(),"facts":state.facts,"decisions":state.decisions,"frames":state.frames,
    "world_digest":world.state_digest(),"event_cursor":state.cursor,"receipts":["physical","release","delivery","stopped","withdrawn"]});
    write(&args[1], &report)?;
    if mode != "none" {
        println!(
            "{}",
            json!({"version":"shift-v1","end":true,"tick":case.horizon,"replies":state.replies})
        );
    }
    Ok(())
}
