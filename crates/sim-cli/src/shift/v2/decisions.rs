//! Build one inbox per worker. Policy sees neither the case nor another person's scores.
use super::super::policy::local;
use super::*;
#[derive(Clone, Copy, PartialEq, Serialize)]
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
    id: &'a str,
    due: u64,
    source: Source,
    auto_ticks: Option<u64>,
    witness: bool,
    requires_witness: bool,
    invited_witness: Option<P>,
    choices: Vec<local::Choice>,
    unclaimed: bool,
    invited: bool,
    forced: bool,
    ask: Option<P>,
    committed: bool,
    remaining: u64,
}
struct Inbox<'a> {
    obs: WorkerObservation,
    repair: Option<(S, u64)>,
    offers: Vec<Offer<'a>>,
    estimates: Map<S, u64>,
    disable_wait: bool,
    defer_requests: bool,
    neutral_help: bool,
}

impl Step {
    pub(super) fn action(&self, operator: P, station_id: S, duration_ticks: u64) -> PhysicalAction {
        if let Some(witness) = self.witness {
            PhysicalAction::JointCheck {
                operator,
                witness,
                station_id,
                witness_skill: SkillMask::NONE,
                duration_ticks,
            }
        } else if let Some(auto_ticks) = self.auto_ticks {
            PhysicalAction::SetupSelfCheck {
                operator,
                station_id,
                setup_ticks: duration_ticks,
                auto_ticks,
            }
        } else {
            PhysicalAction::ManualCheck {
                operator,
                station_id,
                duration_ticks,
            }
        }
    }
}

impl Calendar {
    fn resolve_joint(
        &self,
        options: &mut local::JointOptions<'_>,
        world: &World,
        id: &str,
        operator: P,
        witness: P,
    ) -> Result<(S, u64), Value> {
        options.resolve_checked(id, operator, witness, |action| {
            world.check_action(action).map_err(|e| json!(e))?;
            self.admit(world, action).map_err(|e| json!(e))
        })
    }
}
impl State {
    fn inbox<'a>(&self, c: &'a Case, obs: WorkerObservation, world: &World) -> Inbox<'a> {
        let p = obs.worker.id;
        let t = obs.tick.0;
        let mut offers = vec![];
        let targeted = self.ablates(Treatment::A08);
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
                let mut choices = local::choices(
                    world,
                    &obs,
                    &s.choices,
                    x.forced.map(|f| f.1),
                    s.witness.is_some(),
                    s.auto_ticks,
                );
                if !self.calendar.is_disabled() && s.witness.is_none() {
                    for choice in &mut choices {
                        if choice.access == local::Access::Open
                            && self
                                .calendar
                                .admit(world, &s.action(p, choice.station, choice.duration))
                                .is_err()
                        {
                            choice.access = local::Access::OutsideWindow;
                        }
                    }
                }
                // A local admission failure can invalidate every declared option,
                // even when the worker has the general skill for the step.
                let can = (self.ablates(Treatment::A02) && !choices.is_empty())
                    || choices.iter().any(|choice| {
                        matches!(choice.access, local::Access::Open | local::Access::Busy)
                    });
                let mut ask = None;
                if x.request.is_none() {
                    if !can && x.forced.is_none() && s.witness.is_none() {
                        if lead.is_none() && self.ablates(Treatment::A01) {
                            continue;
                        }
                        let eligible: Vec<_> = s
                            .choices
                            .iter()
                            // An observed outage blocks everyone on that station.
                            // An unseen panel or my own denial says nothing about a peer.
                            .filter(|a| {
                                local::panel_access(&obs, a.1) != local::Access::Unavailable
                            })
                            .map(|a| a.0)
                            .collect::<Set<_>>()
                            .into_iter()
                            .filter(|q| *q != p && !self.away.contains_key(q))
                            .collect();
                        if !eligible.is_empty() {
                            ask = Some(eligible[x.generation as usize % eligible.len()]);
                        } else if choices.is_empty() {
                            continue;
                        }
                    } else if let Some(h) = s.witness {
                        if !choices.iter().any(|c| c.access == local::Access::Open)
                            || (x.generation > 0 && self.away.contains_key(&h))
                        {
                            continue;
                        }
                        ask = Some(h);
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
                    id: &s.id,
                    due: e.due,
                    source: e.source,
                    auto_ticks: s.auto_ticks,
                    witness: s.witness == Some(p),
                    requires_witness: s.witness.is_some(),
                    invited_witness: s.witness.filter(|_| x.request.is_some()),
                    choices,
                    unclaimed: lead.is_none() && s.witness.is_none(),
                    invited,
                    forced: x.forced.is_some() && !invited,
                    ask,
                    committed: x.request.as_ref().is_some_and(|r| r.accepted),
                    remaining: path.values().max().unwrap() + e.confirm,
                });
            }
        }
        let repair = local::repair_if(world, &obs, |station, generation| {
            (!targeted
                || offers
                    .iter()
                    .any(|o| o.choices.iter().any(|ch| ch.station == station)))
                && self
                    .calendar
                    .admit(
                        world,
                        &PhysicalAction::Maintain {
                            operator: p,
                            station_id: station,
                            generation,
                        },
                    )
                    .is_ok()
        });
        Inbox {
            repair,
            obs,
            offers,
            estimates,
            disable_wait: c.disable_wait || self.ablates(Treatment::A07),
            defer_requests: self.ablates(Treatment::A03),
            neutral_help: self.ablates(Treatment::A04),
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
        let t = obs.tick.0;
        let id = offer.id;
        for &local::Choice {
            station,
            duration,
            access,
        } in &offer.choices
        {
            if let local::Access::Blocked(reason) = access {
                options.push(json!({"step":id,"station":station,"excluded":reason}));
                continue;
            }
            if access == local::Access::OutsideWindow {
                options.push(json!({"step":id,"station":station,"excluded":"calendar_window"}));
                continue;
            }
            let Some(a) = obs.stations.iter().find(|a| a.station_id == station) else {
                options.push(json!({"step":id,"station":station,"excluded":"unseen"}));
                continue;
            };
            if access == local::Access::Unavailable {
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
            } else if access == local::Access::Busy {
                self.estimates.get(&station).copied()
            } else {
                Some(0)
            };
            if self.disable_wait && wait != Some(0) {
                continue;
            }
            let cost = walk + duration + offer.auto_ticks.unwrap_or(0) + wait.unwrap_or(1);
            let slack = offer.due as i64 - (t + cost + offer.remaining) as i64;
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
    fn choose(
        self,
        profile: &Profile,
        mem: &Memory,
        joint: &mut local::JointOptions<'a>,
    ) -> (Option<local::Selection<'a, Intent<'a>>>, Vec<Value>) {
        let mut options = vec![];
        if let Some((station, generation)) = self.repair {
            return (
                Some(local::Selection::single(Intent::Repair(
                    station, generation,
                ))),
                vec![json!({"fault":station})],
            );
        }
        let mut proposals = vec![];
        let mut invitations = Map::new();
        for offer in &self.offers {
            let id = offer.id;
            if let Some(h) = offer.invited_witness {
                invitations.insert(id, (offer.due, h));
            }
            let rank = if offer.forced {
                3
            } else if offer.committed {
                2
            } else {
                1
            };
            let bias = if offer.invited {
                if self.neutral_help {
                    0
                } else {
                    i64::from(profile.help)
                }
            } else if offer.source == Source::Public {
                0
            } else {
                i64::from(profile.responsibility)
            };
            if let Some(helper) = offer.ask {
                // Organising another unclaimed experiment is a fallback. It must
                // not displace this person's own work or existing commitments.
                let priority = if offer.unclaimed { 0 } else { rank };
                proposals.push((priority, 100 + bias, Intent::Ask(id, helper)));
                options.push(
                    json!({"step":id,"ask":helper,"reason":"no local option or witness needed"}),
                );
                continue;
            }
            if offer.invited && !offer.committed && profile.help < 0 {
                proposals.push((rank, 90, Intent::Decline(id)));
                options.push(json!({"step":id,"decline":true}));
                continue;
            }
            if offer.invited && offer.witness {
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
        if self.defer_requests
            && proposals
                .iter()
                .any(|(_, _, i)| matches!(i, Intent::Work(..)))
        {
            proposals.retain(|(_,_,i)| !matches!(i, Intent::Ask(id,_) if self.offers.iter().any(|o| o.id == *id && !o.forced && !o.committed && !o.requires_witness)));
        }
        for &(_, score, intent) in &proposals {
            if let Intent::Work(step, station, duration) = intent {
                joint.add(step, station, duration, score);
            }
        }
        // Stable declaration order breaks exact ties, including eligible stations.
        let best = local::Selection::rank(proposals, |intent| {
            let id = match intent {
                Intent::Work(id, ..) | Intent::Help(id) => id,
                _ => return None,
            };
            let &(due, helper) = invitations.get(id)?;
            Some(local::Role {
                id,
                due,
                witness: matches!(intent, Intent::Work(..)).then_some(helper),
            })
        });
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
        let action = s.action(p, station, duration);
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
    fn proposals<'a>(
        &mut self,
        c: &'a Case,
        w: &mut World,
        joint: &mut Map<P, local::JointOptions<'a>>,
    ) -> Map<P, Intent<'a>> {
        let t = w.now_tick().0;
        let mut proposed = Map::new();
        for (&p, profile) in &c.people {
            if self.away.contains_key(&p) || self.wait.contains_key(&p) {
                continue;
            }
            let obs = w.worker_port(p).unwrap().observe();
            if obs.worker.busy || !self.calendar.available(&obs) {
                continue;
            }
            let inbox = self.inbox(c, obs, w);
            let (intent, options) =
                inbox.choose(profile, &self.memory[&p], joint.entry(p).or_default());
            if !options.is_empty() {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"options":options,"intent":intent.as_ref().map(|i|i.first)}));
            }
            if let Some(i) = intent {
                proposed.insert(p, i);
            }
        }
        let selected = local::coordinate(&proposed, |p, id, h| {
            if let Err(reason) =
                self.calendar
                    .resolve_joint(joint.get_mut(&p).unwrap(), w, id, p, h)
            {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"step":id,"blocked":reason}));
                return false;
            }
            true
        });
        for (p, selection) in proposed {
            if selected.get(&p) != Some(&selection.first) {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"coordinated":selected.get(&p)}));
            }
        }
        selected
    }
    pub fn decide(&mut self, c: &Case, w: &mut World) {
        let t = w.now_tick().0;
        let mut joint = Map::new();
        let proposed = self.proposals(c, w, &mut joint);
        // Everyone has chosen independently. A successful direct claim takes
        // precedence over asking for help on an as yet unclaimed experiment.
        // A rejected attempt leaves it open. Retain worker ID order within each pass.
        let unclaimed: Set<_> = c
            .experiments
            .iter()
            .filter(|e| self.orders[&e.id].lead.is_none())
            .flat_map(|e| e.steps.iter().map(|s| s.id.as_str()))
            .collect();
        let mut arbitration: Vec<_> = proposed.iter().collect();
        if self.ablates(Treatment::A06) {
            arbitration.reverse();
        }
        arbitration.sort_by_key(|(_, i)| matches!(i, Intent::Ask(id,_) if unclaimed.contains(id)));
        for (&p, &intent) in arbitration {
            let id = match intent {
                Intent::Repair(station_id, generation) => {
                    let action = PhysicalAction::Maintain {
                        operator: p,
                        station_id,
                        generation,
                    };
                    if let Err(reason) = self.calendar.admit(w, &action) {
                        self.decisions.push(
                            json!({"tick":t,"worker":p,"repair":station_id,"blocked":reason}),
                        );
                        continue;
                    }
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
                let until = t + if self.ablates(Treatment::A05) { 8 } else { 4 };
                let x = self.steps.get_mut(id).unwrap();
                x.generation += 1;
                x.request = Some(Request {
                    from: p,
                    to,
                    until,
                    accepted: false,
                });
                let data = json!({"generation":x.generation,"from":p,"to":to,"until":until});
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
            let (station, duration) = if let Some(h) = s.witness {
                if !matches!(proposed.get(&h),Some(Intent::Help(k)) if *k==id) {
                    continue;
                }
                match self
                    .calendar
                    .resolve_joint(joint.get_mut(&p).unwrap(), w, id, p, h)
                {
                    Ok(pair) => pair,
                    Err(reason) => {
                        self.decisions.push(json!({"tick":t,"worker":p,"step":id,"station":station,"outcome":{"Err":reason}}));
                        continue;
                    }
                }
            } else {
                if let Err(reason) = self.calendar.admit(w, &s.action(p, station, duration)) {
                    self.decisions.push(
                        json!({"tick":t,"worker":p,"step":id,"station":station,"blocked":reason}),
                    );
                    continue;
                }
                (station, duration)
            };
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
