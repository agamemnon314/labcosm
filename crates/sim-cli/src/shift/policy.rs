use super::*;
use sim_core::WorkerObservation;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize)]
enum Intent<'a> {
    Work(&'a str, StationId, u64),
    Help(&'a str),
    Repair(StationId, u64),
    Wait,
}

impl State {
    // The host builds each inbox independently. Never send another worker's private candidate list.
    fn inbox<'a>(&self, case: &'a Case, obs: &WorkerObservation) -> Vec<(&'a Work, bool)> {
        let p = obs.worker.id;
        case.work
            .iter()
            .filter_map(|w| {
                let x = &self.tickets[&w.id];
                if w.arrival > obs.tick.0
                    || x.finished.is_some()
                    || x.running.is_some()
                    || x.suspended
                {
                    return None;
                }
                if x.invited && w.helper == Some(p) {
                    return Some((w, true));
                }
                let owner = x.owner.or(w.owner);
                let offered = !w.locked
                    && !x.managed
                    && x.station.is_none()
                    && owner.is_some_and(|id| self.away.contains_key(&id));
                (owner.is_none() || owner == Some(p) || offered).then_some((w, false))
            })
            .collect()
    }

    fn choose<'a>(&self, case: &'a Case, obs: &WorkerObservation) -> (Intent<'a>, Vec<Value>) {
        let p = obs.worker.id;
        let profile = &case.people[&p];
        let t = obs.tick.0;
        let mut considered = vec![];
        if obs.worker.busy
            || !obs.worker.on_duty
            || self.away.contains_key(&p)
            || self.wait.contains_key(&p)
        {
            return (Intent::Wait, vec![json!({"unavailable":true})]);
        }
        let inbox = self.inbox(case, obs);
        let forced = inbox
            .iter()
            .any(|(w, help)| !help && self.tickets[&w.id].go);
        if !forced
            && let Some(st) = obs.stations.iter().find(|s| {
                s.fault
                    && !s.under_repair
                    && s.occupied_by_worker.is_none()
                    && s.interaction_spots.contains(&obs.worker.pos)
                    && s.service_generation.is_some()
            })
        {
            return (
                Intent::Repair(st.station_id, st.service_generation.unwrap()),
                vec![json!({"fault":st.station_id})],
            );
        }
        let mut best = (i64::MIN, Intent::Wait);
        for (w, help) in inbox {
            let ticket = &self.tickets[&w.id];
            if w.release > t || (forced && (!ticket.go || help)) {
                considered.push(json!({"id":w.id,"blocked":"release_or_instruction"}));
                continue;
            }
            if help {
                let score = i64::from(profile.help);
                considered.push(json!({"id":w.id,"help":score}));
                if score >= 0 && score > best.0 && !self.reserved(case, t, &w.id, p, None) {
                    best = (score, Intent::Help(&w.id))
                }
                continue;
            }
            if !obs.worker.skills.satisfies(w.skill) {
                considered.push(json!({"id":w.id,"blocked":"skill"}));
                continue;
            }
            for &(worker, station, duration) in &w.choices {
                if worker != p || ticket.station.is_some_and(|s| s != station) {
                    continue;
                }
                if self.reserved(case, t, &w.id, p, Some(station)) {
                    considered.push(json!({"id":w.id,"blocked":"locked"}));
                    continue;
                }
                let panel = obs.stations.iter().find(|s| s.station_id == station);
                if panel.is_none_or(|s| {
                    s.fault
                        || s.under_repair
                        || s.occupied_by_worker.is_some()
                        || s.supply_interrupted
                }) {
                    considered
                        .push(json!({"id":w.id,"station":station,"blocked":"not_visible_or_busy"}));
                    continue;
                }
                let slack = w.due.saturating_sub(t + duration);
                let duty = if w.source == Source::Public {
                    0
                } else {
                    i64::from(profile.responsibility)
                };
                let experience = profile
                    .experience
                    .get(&station)
                    .copied()
                    .unwrap_or_default();
                let score = 100 - slack.min(100) as i64
                    + duty
                    + i64::from(experience)
                    + if profile.prefer == station { 10 } else { 0 };
                considered.push(json!({"id":w.id,"source":w.source,"station":station,"score":score,"slack":slack}));
                if score > best.0 {
                    best = (score, Intent::Work(&w.id, station, duration))
                }
            }
        }
        (best.1, considered)
    }

    pub(super) fn decide(&mut self, case: &Case, world: &mut World) {
        let t = world.now_tick().0;
        let mut choices = BTreeMap::new();
        for &p in case.people.keys() {
            let obs = world.worker_port(p).unwrap().observe();
            let (choice, options) = self.choose(case, &obs);
            self.decisions
                .push(json!({"tick":t,"worker":p,"options":options,"intent":choice}));
            choices.insert(p, choice);
        }
        let mut claimed = BTreeSet::new();
        for (&p, &choice) in &choices {
            let Intent::Work(id, s, duration) = choice else {
                if let Intent::Repair(station_id, generation) = choice {
                    let action = PhysicalAction::Maintain {
                        operator: p,
                        station_id,
                        generation,
                    };
                    let result = world.check_action(&action).map(|_| {
                        world
                            .worker_port(p)
                            .unwrap()
                            .submit(WorkerAction::Maintain {
                                station_id,
                                generation,
                            })
                    });
                    self.decisions
                        .push(json!({"tick":t,"worker":p,"repair":station_id,"result":result}));
                }
                continue;
            };
            let w = case.work.iter().find(|w| w.id == id).unwrap();
            if !claimed.insert(id) {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"lost_claim":id}));
                continue;
            }
            let x = self.tickets.get_mut(id).unwrap();
            let old = x.owner.or(w.owner);
            if old.is_some_and(|o| o != p) {
                self.decisions
                    .push(json!({"tick":t,"handoff_accepted":id,"from":old,"to":p}));
            }
            x.owner = Some(p);
            let outcome = if let Some(h) = w.helper {
                if !matches!(choices.get(&h),Some(Intent::Help(k)) if *k==id) {
                    self.decisions.push(json!({"tick":t,"worker":p,"ask":h,"id":id,"response":if x.invited{"declined_or_busy"}else{"pending"}}));
                    x.invited = true;
                    continue;
                }
                let action = PhysicalAction::JointCheck {
                    operator: p,
                    witness: h,
                    station_id: s,
                    witness_skill: sim_core::SkillMask::NONE,
                    duration_ticks: duration,
                };
                if let Err(reason) = world.check_action(&action) {
                    self.decisions
                        .push(json!({"tick":t,"worker":p,"id":id,"blocked":reason}));
                    continue;
                }
                world.apply_command(Command::SubmitAction { action })
            } else {
                // Legacy checked manual command has no PhysicalAction variant.
                world.apply_command(Command::StartManualCheck {
                    worker_id: p,
                    station_id: s,
                    duration_ticks: Some(duration),
                })
            };
            self.decisions
                .push(json!({"tick":t,"worker":p,"id":id,"station":s,"outcome":outcome}));
            if let CommandOutcome::Accepted { job_id, .. } = outcome {
                x.running = Some(job_id);
                x.station = Some(s);
                x.members.insert(p, job_id);
                if let Some(group) = world
                    .cooperative_sessions()
                    .iter()
                    .find(|g| g.id.0 == job_id.0)
                {
                    for member in &group.members {
                        x.members.insert(member.worker, member.job);
                    }
                }
                let members = x.members.clone();
                x.invited = false;
                x.go = false;
                self.fact(
                    t,
                    "start",
                    id,
                    job_id,
                    json!({"worker":p,"station":s,"helper":w.helper,"members":members}),
                );
            }
        }
    }
}
