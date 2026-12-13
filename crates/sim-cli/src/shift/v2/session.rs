use super::*;
use std::io::{self, Write};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    version: String,
    tick: u64,
    actions: Vec<Directive>,
    next_tick: Option<u64>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Directive {
    Assign {
        id: String,
        worker: P,
    },
    Start {
        id: String,
        step: String,
        worker: P,
        station: S,
    },
    Wait {
        worker: P,
        until: u64,
    },
    Stop {
        id: String,
        step: String,
        job: JobId,
    },
}
impl State {
    fn request_start(
        &mut self,
        e: &Experiment,
        t: u64,
        step: String,
        worker: P,
        station: S,
    ) -> Result<Value, &'static str> {
        let o = &self.orders[&e.id];
        let s = e.steps.iter().find(|s| s.id == step).ok_or("unknown")?;
        if !self.ready(e, s, t)
            || !s.choices.iter().any(|x| x.0 == worker && x.1 == station)
            || self.away.contains_key(&worker)
            || o.lead.is_none() && !e.leads.contains(&worker)
        {
            return Err("ineligible");
        }
        if self.steps.values().any(|x| x.committed_to(worker))
            || self.steps[&step].forced.is_some()
            || self.steps[&step]
                .request
                .as_ref()
                .is_some_and(|r| r.accepted)
        {
            return Err("committed");
        }
        if self.steps[&step]
            .request
            .as_ref()
            .is_some_and(|r| !r.accepted)
        {
            self.revoke(t, e, s, "stale");
        }
        let x = self.steps.get_mut(&step).unwrap();
        x.paused = false;
        x.forced = Some((worker, station));
        self.wait.remove(&worker);
        self.record(
            t,
            "direct",
            e,
            Some(s),
            None,
            json!({"worker":worker,"station":station}),
        );
        Ok(json!("requested"))
    }
    fn apply(
        &mut self,
        c: &Case,
        w: &mut World,
        mode: &str,
        d: Directive,
    ) -> Result<Value, &'static str> {
        let t = w.now_tick().0;
        if mode != "full" && !matches!(d, Directive::Assign { .. }) {
            return Err("scope");
        }
        let id = match &d {
            Directive::Wait { worker, until } => {
                if !c.people.contains_key(worker) || *until <= t || *until > c.horizon {
                    return Err("invalid_wait");
                }
                if self.steps.values().any(|x| x.committed_to(*worker)) {
                    return Err("committed");
                }
                self.wait.insert(*worker, *until);
                return Ok(json!("waiting"));
            }
            Directive::Assign { id, .. }
            | Directive::Start { id, .. }
            | Directive::Stop { id, .. } => id,
        };
        let e = c
            .experiments
            .iter()
            .find(|e| e.known <= t && e.id == *id)
            .ok_or("unknown")?;
        let o = &self.orders[id];
        if o.completed.is_some() || o.failed {
            return Err("closed");
        }
        match d {
            Directive::Assign { worker, .. } => {
                if !e.leads.contains(&worker) {
                    return Err("ineligible");
                }
                if e.steps.iter().any(|s| {
                    self.role(e, s).0.is_some_and(|a| a != worker)
                        || self.gate(e, s, worker, Right::Transfer, t) != Gate::Allow
                        || o.lead
                            .is_some_and(|p| self.gate(e, s, p, Right::Transfer, t) != Gate::Allow)
                }) {
                    return Err("transfer_denied");
                }
                let from = o.lead;
                if from == Some(worker) {
                    return Err("unchanged");
                }
                for s in &e.steps {
                    if self.steps[&s.id]
                        .request
                        .as_ref()
                        .is_some_and(|r| !r.accepted)
                    {
                        self.revoke(t, e, s, "stale");
                    }
                }
                self.orders.get_mut(&e.id).unwrap().lead = Some(worker);
                self.record(t, "assign", e, None, None, json!({"from":from,"to":worker}));
                Ok(json!("assigned"))
            }
            Directive::Start {
                step,
                worker,
                station,
                ..
            } => {
                if let Some(s) = e.steps.iter().find(|s| s.id == step) {
                    let (lead, executor) = self.role(e, s);
                    if executor.is_some_and(|a| a != worker)
                        || o.lead.is_none() && lead.is_some_and(|a| a != worker)
                        || self.gate(e, s, worker, Right::Execute, t) != Gate::Allow
                        || o.lead.is_some_and(|a| {
                            a != worker
                                && (self.gate(e, s, a, Right::Delegate, t) != Gate::Allow
                                    || self.gate(e, s, worker, Right::Accept, t) != Gate::Allow)
                        })
                    {
                        return Err("permission_denied");
                    }
                }
                if !self.calendar.is_disabled() {
                    let person = w.observe_person(worker).ok_or("ineligible")?;
                    if !person.on_duty || person.recovering_fatigue {
                        return Err("calendar_unavailable");
                    }
                    // A request cannot grant a witness's consent. Joint
                    // admission runs when both workers volunteer.
                    if let Some(s) = e.steps.iter().find(|s| s.id == step && s.witness.is_none())
                        && let Some(&(_, _, duration)) =
                            s.choices.iter().find(|c| c.0 == worker && c.1 == station)
                    {
                        let action = s.action(worker, station, duration);
                        if w.check_action(&action).is_ok() {
                            self.calendar.admit(w, &action)?;
                        }
                    }
                }
                self.request_start(e, t, step, worker, station)
            }
            Directive::Stop { step, job, .. } => {
                let s = e.steps.iter().find(|s| s.id == step).ok_or("unknown")?;
                if !s.interruptible {
                    return Err("locked");
                }
                let r = self
                    .steps
                    .get_mut(&step)
                    .unwrap()
                    .running
                    .as_mut()
                    .filter(|r| r.job == job && !r.stopping && r.process.is_none())
                    .ok_or("stale_job")?;
                let outcome = w
                    .worker_port(r.person)
                    .unwrap()
                    .submit(WorkerAction::Control(WorkerControl::Stop { job_id: job }));
                if !matches!(
                    outcome,
                    CommandOutcome::Cancelled { .. } | CommandOutcome::StopAtSafePoint { .. }
                ) {
                    return Err("denied");
                }
                r.stopping = true;
                Ok(json!(outcome))
            }
            Directive::Wait { .. } => unreachable!(),
        }
    }
    pub fn manage(
        &mut self,
        c: &Case,
        w: &mut World,
        mode: &str,
        profiles: bool,
        replay: Option<&Value>,
    ) -> Result<(), String> {
        let t = w.now_tick().0;
        let v = w.view();
        let staff: Vec<_> = v
            .workers
            .iter()
            .map(|p| {
                let mut person = json!({"id":p.id,"busy":p.busy,"on_duty":p.on_duty,"skills":p.skills,"pos":p.pos,
 "away":self.away.get(&p.id),"wait":self.wait.get(&p.id),"practice":self.memory[&p.id].practice});
                if !self.calendar.is_disabled() {
                    person["recovering_fatigue"] = json!(p.recovering_fatigue);
                }
                person
            })
            .collect();
        let stations: Vec<_> = v.stations.iter().map(|s| {
            json!({"id":s.id,"busy":s.is_busy,"fault":s.service.fault||s.supply_interrupted,"pos":s.interaction_pos})
        }).collect();
        let mut work = vec![];
        for e in &c.experiments {
            let order = &self.orders[&e.id];
            if e.known > t || order.failed || order.completed.is_some() {
                continue;
            }
            let mut steps = vec![];
            for s in &e.steps {
                let x = &self.steps[&s.id];
                if x.done.is_some() {
                    continue;
                }
                let active = x.running.as_ref();
                let committed = x
                    .forced
                    .map(|f| f.0)
                    .or_else(|| x.request.as_ref().filter(|r| r.accepted).map(|r| r.to));
                let mut step = json!({
                    "id":s.id, "ready":self.ready(e,s,t), "paused":x.paused,
                    "choices":s.choices, "window":self.window(e,s), "job":active.map(|r|r.job),
                    "executor":active.map(|r|r.person), "witness":s.witness, "skill":s.skill,
                    "interruptible":s.interruptible && active.is_none_or(|r|r.process.is_none()&&!r.stopping),
                    "committed":committed
                });
                if let Some(duration) = s.auto_ticks {
                    step["auto_ticks"] = json!(duration);
                    step["process"] = json!(active.and_then(|r| r.process));
                }
                if mode == "full" {
                    step["forced"] = json!(x.forced);
                }
                steps.push(step);
            }
            work.push(json!({
                "id":e.id, "source":e.source, "owner":order.lead, "leads":e.leads,
                "known":e.known, "arrival":e.arrival, "due":e.due, "confirm":e.confirm, "steps":steps
            }));
        }
        let mut msg = json!({
            "version":"shift-v2", "tick":t, "scope":mode, "staff":staff,
            "stations":stations, "work":work, "replies":self.replies
        });
        if profiles {
            msg["profiles"] = json!(c.people);
        }
        let raw = if let Some(r) = replay {
            r.clone()
        } else {
            println!("{msg}");
            io::stdout().flush().map_err(|e| e.to_string())?;
            let mut line = String::new();
            io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&line).map_err(|e| format!("bad reply: {e}"))?
        };
        let reply: Reply = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
        if reply.version != "shift-v2"
            || reply.tick != t
            || reply.next_tick.is_some_and(|n| n <= t || n > c.horizon)
        {
            return Err("wrong version or stale clock".into());
        }
        if self.next.is_some_and(|n| n <= t) || reply.next_tick.is_some() {
            self.next = reply.next_tick
        }
        self.replies.clear();
        for d in reply.actions {
            let result = match self.apply(c, w, mode, d) {
                Ok(info) => json!({"ok":true,"info":info}),
                Err(reason) => json!({"ok":false,"reason":reason}),
            };
            self.replies.push(result);
        }
        self.frames
            .push(json!({"observation":msg,"reply":raw,"results":self.replies}));
        self.settle(c, w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_help_prevents_conflicting_manager_starts() {
        let mut case: Case =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/handoff.json"))
                .unwrap();
        let scene: ScenarioDef =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/pair.json"))
                .unwrap();
        let world = World::new_physical_only(scene.split().0).unwrap();
        // Both independent steps are eligible for the same helper. A prior
        // acceptance must survive a competing directive on the other step.
        let work = &mut case.experiments[0];
        work.owner = Some(work.leads[1]);
        work.steps[1].after.clear();
        work.steps[1].choices = work.steps[0].choices.clone();
        let mut state = case.init(&world).unwrap();
        let e = &case.experiments[0];
        let first = &e.steps[0];
        let later = &e.steps[1];
        let (worker, station, _) = first.choices[0];
        state.steps.get_mut(&later.id).unwrap().request = Some(Request {
            responded: false,
            from: e.leads[1],
            to: worker,
            until: 4,
            accepted: true,
        });
        assert_eq!(
            state.request_start(e, 0, first.id.clone(), worker, station),
            Err("committed")
        );
        assert!(state.facts.is_empty());
    }
}
