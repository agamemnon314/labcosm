//! Build one inbox per worker. Policy sees neither the case nor another person's scores.
use super::*;
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Intent<'a> {
    Work(&'a str, S, u64),
    Wait(&'a str, S, u64),
    Ask(&'a str, P),
    Help(&'a str),
    Decline(&'a str),
    Repair(S, u64),
}
struct Offer<'a> {
    e: &'a Experiment,
    s: &'a Step,
    invited: bool,
    forced: Option<S>,
    ask: Option<P>,
    committed: bool,
    remaining: u64,
}
struct Inbox<'a> {
    obs: WorkerObservation,
    offers: Vec<Offer<'a>>,
    estimates: Map<S, u64>,
    disable_wait: bool,
}
impl State {
    fn inbox<'a>(&self, c: &'a Case, obs: WorkerObservation) -> Inbox<'a> {
        let p = obs.worker.id;
        let t = obs.tick.0;
        let mut offers = vec![];
        let mut estimates = Map::new();
        for e in &c.experiments {
            if e.arrival > t || self.orders[&e.id].completed.is_some() {
                continue;
            }
            let lead = self.orders[&e.id].lead;
            for s in &e.steps {
                let x = &self.steps[&s.id];
                if let Some(r) = &x.running {
                    if obs.stations.iter().any(|a| {
                        a.station_id == r.station && a.occupied_by_worker == Some(r.person)
                    }) && r.estimate > t
                    {
                        estimates.insert(r.station, r.estimate - t);
                    }
                    continue;
                }
                if x.paused || !self.ready(e, s, t) {
                    continue;
                }
                let invited = x.request.as_ref().is_some_and(|r| r.to == p);
                let responsible = lead.map_or_else(|| e.leads.contains(&p), |l| l == p);
                if !invited && !x.forced.map_or(responsible, |f| f.0 == p) {
                    continue;
                }
                let can = s.choices.iter().any(|a| a.0 == p);
                let mut ask = None;
                if x.request.is_none() {
                    if !can {
                        if lead != Some(p) {
                            continue;
                        }
                        let eligible: Vec<_> = s
                            .choices
                            .iter()
                            .map(|a| a.0)
                            .collect::<Set<_>>()
                            .into_iter()
                            .filter(|q| !self.away.contains_key(q))
                            .collect();
                        if eligible.is_empty() {
                            continue;
                        }
                        ask = Some(eligible[x.generation as usize % eligible.len()]);
                    } else {
                        ask = s.witness;
                    }
                } else if !invited && s.witness.is_none() {
                    continue;
                }
                let mut path = Map::new();
                path.insert(&s.id, 0);
                for next in &e.steps {
                    if let Some(prev) = next.after.iter().filter_map(|k| path.get(k)).copied().max()
                    {
                        path.insert(
                            &next.id,
                            prev + next.min_lag
                                + next.auto_ticks.unwrap_or(0)
                                + next.choices.iter().map(|a| a.2).min().unwrap(),
                        );
                    }
                }
                offers.push(Offer {
                    e,
                    s,
                    invited,
                    forced: x.forced.map(|f| f.1),
                    ask,
                    committed: x.request.as_ref().is_some_and(|r| r.accepted),
                    remaining: path.values().max().unwrap() + e.confirm,
                });
            }
        }
        Inbox {
            obs,
            offers,
            estimates,
            disable_wait: c.disable_wait,
        }
    }
}
impl<'a> Inbox<'a> {
    fn work_options(
        &self,
        offer: &Offer<'a>,
        profile: &Profile,
        mem: &Memory,
        preference: (i32, i64),
        proposals: &mut Vec<(i32, i64, Intent<'a>)>,
        options: &mut Vec<Value>,
    ) {
        let (rank, bias) = preference;
        let obs = &self.obs;
        let p = obs.worker.id;
        let t = obs.tick.0;
        let id = offer.s.id.as_str();
        for &(actor, station, duration) in &offer.s.choices {
            if actor != p || offer.forced.is_some_and(|f| f != station) {
                continue;
            }
            let Some(a) = obs.stations.iter().find(|a| a.station_id == station) else {
                options.push(json!({"step":id,"station":station,"excluded":"unseen"}));
                continue;
            };
            if a.fault || a.under_repair || a.supply_interrupted || !a.output_samples.is_empty() {
                options.push(json!({"step":id,"station":station,"excluded":"unavailable"}));
                continue;
            }
            let key = format!("{id}/{}", station.0);
            if let Some(r) = mem.retry.get(&key)
                && r.generation == a.service_generation
                && r.until > t
                && a.occupied_by_worker.is_some()
            {
                options.push(json!({"step":id,"retry":r.until}));
                continue;
            }
            let walk = u64::from(obs.worker.pos.x.abs_diff(a.interaction_spots[0].x))
                + u64::from(obs.worker.pos.y.abs_diff(a.interaction_spots[0].y));
            let wait = if a.process_id.is_some() {
                Some(a.ticks_remaining.max(1))
            } else if a.occupied_by_worker.is_some() {
                self.estimates.get(&station).copied()
            } else {
                Some(0)
            };
            if self.disable_wait && wait != Some(0) {
                continue;
            }
            let cost = walk + duration + offer.s.auto_ticks.unwrap_or(0) + wait.unwrap_or(1);
            let slack = offer.e.due as i64 - (t + cost + offer.remaining) as i64;
            let switch = i64::from(mem.last.is_some_and(|x| x != station));
            let experience = i64::from(*profile.experience.get(&station).unwrap_or(&0))
                + i64::from(*mem.practice.get(&station).unwrap_or(&0)).min(4);
            let score = bias + 4 * i64::from(profile.prefer == station) + experience
                - 2 * switch
                - 5 * cost as i64
                - 3 * slack.clamp(-20, 10)
                - if wait.is_none() { 80 } else { 0 };
            let intent = if wait == Some(0) {
                Intent::Work(id, station, duration)
            } else {
                Intent::Wait(id, station, t + wait.unwrap_or(1))
            };
            proposals.push((rank, score, intent));
            options.push(json!({"step":id,"station":station,"walk":walk,"wait":wait,"duration":duration,"remaining":offer.remaining,"slack":slack,
 "bias":bias,"switch":switch,"experience":experience,"priority":rank,"score":score}));
        }
    }
    fn choose(self, profile: &Profile, mem: &Memory) -> (Option<Intent<'a>>, Vec<Value>) {
        let obs = &self.obs;
        let p = obs.worker.id;
        let mut options = vec![];
        if let Some(panel) = obs.stations.iter().find(|s| {
            s.fault
                && !s.under_repair
                && s.occupied_by_worker.is_none()
                && s.interaction_spots.contains(&obs.worker.pos)
                && s.service_generation.is_some()
        }) {
            return (
                Some(Intent::Repair(
                    panel.station_id,
                    panel.service_generation.unwrap(),
                )),
                vec![json!({"fault":panel.station_id})],
            );
        }
        let mut proposals = vec![];
        for offer in &self.offers {
            let id = offer.s.id.as_str();
            let rank = if offer.forced.is_some() {
                3
            } else if offer.committed {
                2
            } else {
                1
            };
            let bias = if offer.invited {
                i64::from(profile.help)
            } else if offer.e.source == Source::Public {
                0
            } else {
                i64::from(profile.responsibility)
            };
            if let Some(helper) = offer.ask {
                proposals.push((rank, 100 + bias, Intent::Ask(id, helper)));
                options.push(
                    json!({"step":id,"ask":helper,"reason":"missing qualification or witness"}),
                );
                continue;
            }
            if offer.invited && !offer.committed && profile.help < 0 {
                proposals.push((rank, 90, Intent::Decline(id)));
                options.push(json!({"step":id,"decline":true}));
                continue;
            }
            if offer.invited && offer.s.witness == Some(p) {
                proposals.push((rank, 100 + bias, Intent::Help(id)));
                options.push(json!({"step":id,"witness":true}));
                continue;
            }
            self.work_options(
                offer,
                profile,
                mem,
                (rank, bias),
                &mut proposals,
                &mut options,
            );
        }
        // Stable declaration order breaks exact ties, including eligible stations.
        let best = proposals
            .into_iter()
            .rev()
            .max_by_key(|a| (a.0, a.1))
            .map(|a| a.2);
        (best, options)
    }
}
impl State {
    fn commit_work(
        &mut self,
        w: &mut World,
        e: &Experiment,
        s: &Step,
        p: P,
        station: S,
        duration: u64,
    ) {
        let t = w.now_tick().0;
        let id = s.id.as_str();
        let action = if let Some(h) = s.witness {
            PhysicalAction::JointCheck {
                operator: p,
                witness: h,
                station_id: station,
                witness_skill: SkillMask::NONE,
                duration_ticks: duration,
            }
        } else if let Some(auto_ticks) = s.auto_ticks {
            PhysicalAction::SetupSelfCheck {
                operator: p,
                station_id: station,
                setup_ticks: duration,
                auto_ticks,
            }
        } else {
            PhysicalAction::ManualCheck {
                operator: p,
                station_id: station,
                duration_ticks: duration,
            }
        };
        let outcome = w
            .check_action(&action)
            .map(|_| w.apply_command(Command::SubmitAction { action }));
        self.decisions
            .push(json!({"tick":t,"worker":p,"step":id,"station":station,"outcome":outcome}));
        let key = format!("{id}/{}", station.0);
        if let Ok(CommandOutcome::Accepted {
            job_id,
            expected_end_tick,
            ..
        }) = outcome
        {
            self.memory.get_mut(&p).unwrap().retry.remove(&key);
            let mut members = Map::from([(p, job_id)]);
            if let Some(g) = w.cooperative_sessions().iter().find(|g| g.id.0 == job_id.0) {
                for m in &g.members {
                    members.insert(m.worker, m.job);
                }
            }
            let x = self.steps.get_mut(id).unwrap();
            x.running = Some(Run {
                person: p,
                station,
                job: job_id,
                members: members.clone(),
                estimate: expected_end_tick.0,
                stopping: false,
                process: None,
            });
            x.forced = None;
            self.orders.get_mut(&e.id).unwrap().lead.get_or_insert(p);
            self.record(
                    t,
                    "start",
                    e,
                    Some(s),
                    Some(job_id),
                    json!({"worker":p,"station":station,"members":members,"duration":duration,"announced_end":expected_end_tick}),
                );
        } else {
            let generation = w
                .worker_port(p)
                .unwrap()
                .observe()
                .stations
                .iter()
                .find(|a| a.station_id == station)
                .and_then(|a| a.service_generation);
            let memory = self.memory.get_mut(&p).unwrap();
            let count = memory.retry.get(&key).map_or(1, |r| r.count + 1);
            memory.retry.insert(
                key,
                Retry {
                    generation,
                    count,
                    until: t + (1_u64 << count.min(3)),
                },
            );
        }
    }
    fn proposals<'a>(&mut self, c: &'a Case, w: &mut World) -> Map<P, Intent<'a>> {
        let t = w.now_tick().0;
        let mut proposed = Map::new();
        for (&p, profile) in &c.people {
            if self.away.contains_key(&p) || self.wait.contains_key(&p) {
                continue;
            }
            let obs = w.worker_port(p).unwrap().observe();
            if obs.worker.busy || !obs.worker.on_duty {
                continue;
            }
            let inbox = self.inbox(c, obs);
            let (intent, options) = inbox.choose(profile, &self.memory[&p]);
            if !options.is_empty() {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"options":options,"intent":intent}));
            }
            if let Some(i) = intent {
                proposed.insert(p, i);
            }
        }
        proposed
    }
    pub fn decide(&mut self, c: &Case, w: &mut World) {
        let t = w.now_tick().0;
        let proposed = self.proposals(c, w);
        for (&p, &intent) in &proposed {
            let id = match intent {
                Intent::Repair(station_id, generation) => {
                    let action = PhysicalAction::Maintain {
                        operator: p,
                        station_id,
                        generation,
                    };
                    let result = w
                        .check_action(&action)
                        .map(|_| w.apply_command(Command::SubmitAction { action }));
                    self.decisions
                        .push(json!({"tick":t,"worker":p,"repair":station_id,"result":result}));
                    self.wake = true;
                    continue;
                }
                Intent::Wait(..) | Intent::Help(..) => continue,
                Intent::Ask(id, _) | Intent::Decline(id) | Intent::Work(id, ..) => id,
            };
            let (e, s) = c
                .experiments
                .iter()
                .find_map(|e| e.steps.iter().find(|s| s.id == id).map(|s| (e, s)))
                .unwrap();
            let x = &self.steps[id];
            let delegated =
                x.request.as_ref().is_some_and(|r| r.to == p) || x.forced.is_some_and(|f| f.0 == p);
            if !self.ready(e, s, t) || !delegated && self.orders[&e.id].lead.is_some_and(|l| l != p)
            {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"lost_claim":id}));
                continue;
            }
            if let Intent::Ask(_, to) = intent {
                if x.request.is_some() {
                    continue;
                }
                self.orders.get_mut(&e.id).unwrap().lead.get_or_insert(p);
                let x = self.steps.get_mut(id).unwrap();
                x.generation += 1;
                x.request = Some(Request {
                    from: p,
                    to,
                    until: t + 4,
                    accepted: false,
                });
                let data = json!({"generation":x.generation,"from":p,"to":to,"until":t+4});
                self.record(t, "ask", e, Some(s), None, data);
                continue;
            }
            if matches!(intent, Intent::Decline(_)) {
                self.revoke(t, e, s, "decline");
                continue;
            }
            let Intent::Work(_, station, duration) = intent else {
                continue;
            };
            if let Some(h) = s.witness
                && !matches!(proposed.get(&h),Some(Intent::Help(k)) if *k==id)
            {
                continue;
            }
            if let Some(r) = &x.request
                && !r.accepted
            {
                let data = json!({"generation":x.generation,"from":r.from,"to":r.to});
                self.steps
                    .get_mut(id)
                    .unwrap()
                    .request
                    .as_mut()
                    .unwrap()
                    .accepted = true;
                self.record(t, "accept", e, Some(s), None, data);
            }
            self.commit_work(w, e, s, p, station, duration);
        }
    }
}
