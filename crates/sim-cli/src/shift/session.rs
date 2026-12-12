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
        worker: WorkerId,
    },
    Start {
        id: String,
        worker: WorkerId,
        station: StationId,
    },
    Wait {
        worker: WorkerId,
        until: u64,
    },
    Stop {
        id: String,
        job: JobId,
    },
}

impl State {
    fn apply_wait(
        &mut self,
        case: &Case,
        t: u64,
        worker: WorkerId,
        until: u64,
    ) -> Result<Value, &'static str> {
        if self.reserved(case, t, "", worker, None) {
            return Err("locked");
        }
        if until <= t || until > case.horizon || !case.people.contains_key(&worker) {
            return Err("invalid_wait");
        }
        if case.work.iter().any(|w| {
            w.locked
                && w.known <= t
                && w.release < until
                && self.tickets[&w.id].finished.is_none()
                && (w.owner == Some(worker) || w.helper == Some(worker))
        }) {
            return Err("locked");
        }
        if self
            .tickets
            .values()
            .any(|x| x.go && x.owner == Some(worker))
        {
            return Err("pending_start");
        }
        self.wait.insert(worker, until);
        Ok(json!("waiting"))
    }
    fn apply(
        &mut self,
        case: &Case,
        world: &mut World,
        mode: &str,
        action: Directive,
    ) -> Result<Value, &'static str> {
        let t = world.now_tick().0;
        if mode != "full" && !matches!(action, Directive::Assign { .. }) {
            return Err("scope");
        }
        let (id, p, s) = match action {
            Directive::Assign { id, worker } => (id, worker, None),
            Directive::Start {
                id,
                worker,
                station,
            } => (id, worker, Some(station)),
            Directive::Wait { worker, until } => {
                return self.apply_wait(case, t, worker, until);
            }
            Directive::Stop { id, job } => {
                let w = case
                    .work
                    .iter()
                    .find(|w| w.known <= t && w.id == id)
                    .ok_or("unknown")?;
                let x = self.tickets.get_mut(&id).unwrap();
                if x.running != Some(job) || x.stopping {
                    return Err("stale_job");
                }
                if !w.interruptible || w.locked {
                    return Err("locked");
                }
                let result = world
                    .worker_port(x.owner.unwrap())
                    .unwrap()
                    .submit(WorkerAction::Control(WorkerControl::Stop { job_id: job }));
                x.stopping = matches!(
                    result,
                    CommandOutcome::Cancelled { .. } | CommandOutcome::StopAtSafePoint { .. }
                );
                self.decisions
                    .push(json!({"tick":t,"stop":id,"job":job,"outcome":result}));
                return Ok(json!(result));
            }
        };
        let w = case
            .work
            .iter()
            .find(|w| w.known <= t && w.id == id)
            .ok_or("unknown")?;
        if w.locked
            || !w
                .choices
                .iter()
                .any(|c| c.0 == p && s.is_none_or(|st| st == c.1))
        {
            return Err("ineligible_or_locked");
        }
        let obs = world.worker_port(p).unwrap().observe();
        if s.is_some() && self.reserved(case, t, &id, p, s) {
            return Err("locked");
        }
        if !obs.worker.skills.satisfies(w.skill) {
            return Err("skill");
        }
        if let Some(station) = s
            && obs
                .stations
                .iter()
                .find(|a| a.station_id == station)
                .is_none_or(|a| {
                    a.fault
                        || a.occupied_by_worker.is_some()
                        || a.under_repair
                        || a.supply_interrupted
                })
        {
            return Err("station_unavailable");
        }
        if s.is_some()
            && (w.release > t
                || obs.worker.busy
                || !obs.worker.on_duty
                || self.away.contains_key(&p)
                || self.wait.contains_key(&p)
                || self.tickets.values().any(|x| x.go && x.owner == Some(p)))
        {
            return Err("unavailable");
        }
        let x = self.tickets.get_mut(&id).unwrap();
        if x.running.is_some() || x.finished.is_some() || (x.suspended && s.is_none()) {
            return Err("not_pending");
        }
        x.owner = Some(p);
        x.managed = true;
        x.suspended = false;
        x.station = s;
        x.go = s.is_some();
        x.invited = false;
        Ok(json!(if s.is_some() { "requested" } else { "assigned" }))
    }

    pub(super) fn manage(
        &mut self,
        case: &Case,
        world: &mut World,
        mode: &str,
        profiles: bool,
        replay: Option<&Value>,
    ) -> Result<(), String> {
        let t = world.now_tick().0;
        let view = world.view();
        let work:Vec<_>=case.work.iter().filter(|w|w.known<=t).map(|w|{
        let x=&self.tickets[&w.id];
        json!({"definition":w,"owner":x.owner.or(w.owner),"job":x.running,"physical":x.finished,
            "delivered":x.delivered,"withdrawn":x.withdrawn,"requested":x.go,"station":x.station,"suspended":x.suspended})
    }).collect();
        let staff: Vec<_> = view
            .workers
            .iter()
            .map(|p| {
                json!({"id":p.id,"role":p.role,"skills":p.skills,"busy":p.busy,
        "experience":case.people[&p.id].experience,
        "on_duty":p.on_duty,"absent_until":self.away.get(&p.id),"wait_until":self.wait.get(&p.id)})
            })
            .collect();
        let stations: Vec<_> = view
            .stations
            .iter()
            .map(|s| {
                json!({"id":s.id,"fault":s.service.fault,
        "busy":view.reservations.iter().any(|r|r.station_id==s.id)})
            })
            .collect();
        let mut msg = json!({"version":"shift-v1","tick":t,"scope":mode,"work":work,"staff":staff,"stations":stations,
        "replies":std::mem::take(&mut self.replies)});
        if profiles {
            msg["profiles"] = json!(case.people)
        }
        let mut line = String::new();
        if let Some(value) = replay {
            line = value.to_string()
        } else {
            println!("{msg}");
            io::stdout().flush().map_err(|e| e.to_string())?;
            io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
        }
        let reply: Reply = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if reply.tick != t || reply.version != "shift-v1" {
            return Err("stale tick or version".into());
        }
        self.next_observation = reply.next_tick.unwrap_or(t + 1);
        if self.next_observation <= t || self.next_observation > case.horizon {
            return Err("invalid next_tick".into());
        }
        for a in reply.actions {
            let result = self.apply(case, world, mode, a);
            self.replies.push(json!(result));
        }
        self.frames.push(json!({"observation":msg,"reply":serde_json::from_str::<Value>(&line).unwrap(),"results":self.replies}));
        self.settle(case, world)?;
        Ok(())
    }
}
