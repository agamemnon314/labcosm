//! One co-located operator and instrument. Only a physical receipt can start a report timer.
use super::*;
use std::io::{self, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: String,
    horizon: u64,
    jobs: Vec<Order>,
    draws: Map<String, usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    id: String,
    project: String,
    due: u64,
    delay: u64,
    requires: Map<String, bool>,
    outcomes: Vec<(u64, bool)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    tick: u64,
    action: String,
}

impl Input {
    fn validate(&self) -> Result<(), String> {
        if self.version != "operations-pilot-v1"
            || !(1..=64).contains(&self.horizon)
            || !(1..=16).contains(&self.jobs.len())
            || self.draws.len() != self.jobs.len()
        {
            return Err("invalid pilot input".into());
        }
        let mut seen = Set::new();
        for j in &self.jobs {
            if j.id.is_empty()
                || matches!(j.id.as_str(), "auto" | "wait")
                || j.project.is_empty()
                || j.due > self.horizon
                || j.delay > 64
                || j.requires.keys().any(|id| !seen.contains(id))
                || !seen.insert(j.id.clone())
                || j.outcomes.iter().any(|(d, _)| !(1..=64).contains(d))
                || self.draws.get(&j.id).is_none_or(|&i| i >= j.outcomes.len())
            {
                return Err("invalid order or draw".into());
            }
        }
        Ok(())
    }
}

fn emit(value: &Value) -> Result<(), String> {
    let mut out = io::stdout().lock();
    writeln!(out, "{value}")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

pub(in crate::shift) fn run(args: &[String], raw: &str) -> Result<(), String> {
    if args.len() != 2 {
        return Err("expected case and trace".into());
    }
    let input: Input = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    input.validate()?;
    let scene = ScenarioDef::s1_default();
    let operator = scene.worker.id;
    let station_id = scene.station.id;
    let mut world = World::new_physical_only(scene.split().0).map_err(|e| format!("{e:?}"))?;
    let mut active: Option<(&Order, JobId)> = None;
    let mut pending: Vec<(u64, &Order)> = vec![];
    let mut reports = Map::new();
    let mut started = Set::new();
    let mut history = Vec::new();
    loop {
        let v = world.view();
        let tick = v.now_tick.0;
        if let Some((j, job)) = active {
            if v.completions.iter().any(|c| c.job_id == job) {
                if v.reservations.iter().any(|r| r.job_id == job)
                    || v.workers.iter().any(|w| w.active_job_id == Some(job))
                {
                    return Err("release before resource free".into());
                }
                history.push(json!({"tick":tick,"release":j.id}));
                pending.push((tick + j.delay, j));
                active = None;
            } else if !v.workers.iter().any(|w| w.active_job_id == Some(job)) {
                return Err("lost physical job".into());
            }
        }
        pending.retain(|&(at, j)| {
            if at != tick {
                return true;
            }
            let ok = j.outcomes[input.draws[&j.id]].1;
            reports.insert(j.id.clone(), ok);
            history.push(json!({"tick":tick,"report":j.id,"ok":ok}));
            false
        });
        if tick == input.horizon {
            let end = json!({"end":true,"tick":tick,"history":history});
            fs::write(&args[1], end.to_string()).map_err(|e| e.to_string())?;
            return emit(&end);
        }
        if active.is_none() {
            let ready: Vec<_> = input
                .jobs
                .iter()
                .filter(|j| {
                    !started.contains(&j.id)
                        && j.requires.iter().all(|(k, b)| reports.get(k) == Some(b))
                })
                .collect();
            if !ready.is_empty() {
                let action = if ready.len() == 1 && pending.is_empty() {
                    "auto".to_string()
                } else {
                    emit(
                        &json!({"tick":tick,"ready":ready.iter().map(|j| &j.id).collect::<Vec<_>>(),"history":history}),
                    )?;
                    let mut line = String::new();
                    io::stdin()
                        .read_line(&mut line)
                        .map_err(|e| e.to_string())?;
                    let reply: Reply = serde_json::from_str(&line).map_err(|e| e.to_string())?;
                    if reply.tick != tick {
                        return Err("stale decision".into());
                    }
                    reply.action
                };
                if action == "wait" {
                    history.push(json!({"tick":tick,"action":action}));
                } else {
                    let order = if action == "auto" {
                        ready.into_iter().min_by_key(|j| j.due)
                    } else {
                        ready.into_iter().find(|j| j.id == action)
                    }
                    .ok_or("order not open")?;
                    let physical = PhysicalAction::ManualCheck {
                        operator,
                        station_id,
                        duration_ticks: order.outcomes[input.draws[&order.id]].0,
                    };
                    world
                        .check_action(&physical)
                        .map_err(|e| format!("blocked: {e:?}"))?;
                    let CommandOutcome::Accepted { job_id, .. } =
                        world.apply_command(Command::SubmitAction { action: physical })
                    else {
                        return Err("physical commit rejected".into());
                    };
                    active = Some((order, job_id));
                    started.insert(order.id.clone());
                    history.push(json!({"tick":tick,"action":action,"start":order.id}));
                }
            }
        }
        world.step_tick();
    }
}
