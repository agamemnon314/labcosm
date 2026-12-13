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
    Petition(&'a str, Right),
    Repair(S, u64),
}
struct Offer<'a> {
    id: &'a str,
    due: u64,
    source: Source,
    auto_ticks: Option<u64>,
    witness: bool,
    requires_witness: bool,
    gate: Gate,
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
    policy: Policy,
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
    fn cooling(&self, p: P, id: &str, q: P, t: u64) -> bool {
        self.memory[&p]
            .retry_peer
            .get(id)
            .and_then(|peers| peers.get(&q))
            .is_some_and(|next| t < *next)
    }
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
                let (assigned, executor) = self.role(e, s);
                let responsible = lead.map_or_else(
                    || e.leads.contains(&p) && assigned.is_none_or(|a| a == p),
                    |l| l == p,
                );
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
                let execute = self.gate(e, s, p, Right::Execute, t);
                if executor.is_some_and(|a| a != p) || execute == Gate::Deny && !invited {
                    choices.clear();
                }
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
                            .filter(|q| {
                                *q != p
                                    && !self.away.contains_key(q)
                                    && !self.cooling(p, &s.id, *q, t)
                                    && executor.is_none_or(|a| a == *q)
                            })
                            .collect();
                        if !eligible.is_empty() {
                            ask = Some(eligible[x.generation as usize % eligible.len()]);
                        } else if choices.is_empty() {
                            continue;
                        }
                    } else if let Some(h) = s.witness {
                        if !choices.iter().any(|c| c.access == local::Access::Open)
                            || self.cooling(p, &s.id, h, t)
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
                let gate = if ask.is_some() {
                    self.gate(e, s, p, Right::Delegate, t)
                } else if invited && (s.witness == Some(p) || execute == Gate::Allow) {
                    self.gate(e, s, p, Right::Accept, t)
                } else {
                    execute
                };
                offers.push(Offer {
                    gate,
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
            policy: self.policy(),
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
            if self.policy.learning != Learning::None
                && let Some(r) = mem.retry.get(&key)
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
            let (experience, switch) = if self.policy.learning == Learning::None {
                (0, 0)
            } else {
                (experience, switch)
            };
            let score = self.policy.score(
                bias + 4 * i64::from(profile.prefer == station) + experience - 2 * switch,
                cost,
                slack,
                wait.is_none(),
            );
            let channel = if wait != Some(0) {
                Channel::Wait
            } else if offer.invited {
                Channel::Invitation
            } else {
                Channel::Direct
            };
            let rank = self.policy.rank(
                rank,
                channel,
                (self.policy.prediction != Prediction::None).then_some(slack),
            );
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
        attention: Option<&mut Attention>,
        alternatives: &mut Vec<Intent<'a>>,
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
            let message = self.policy.rank(rank, Channel::Message, None);
            if offer.invited && !offer.committed && profile.help < 0 {
                proposals.push((message, 90, Intent::Decline(id)));
                options.push(json!({"step":id,"decline":true}));
                continue;
            }
            if offer.gate != Gate::Allow {
                if let Gate::Apply(right) = offer.gate {
                    proposals.push((message, bias, Intent::Petition(id, right)));
                    options.push(json!({"step":id,"petition":right}));
                } else {
                    options.push(json!({"step":id,"excluded":"permission"}));
                }
                continue;
            }
            if let Some(helper) = offer.ask {
                // Organising another unclaimed experiment is a fallback. It must
                // not displace this person's own work or existing commitments.
                let priority = if offer.unclaimed { 0 } else { message };
                proposals.push((priority, 100 + bias, Intent::Ask(id, helper)));
                options.push(
                    json!({"step":id,"ask":helper,"reason":"no local option or witness needed"}),
                );
                continue;
            }
            if offer.invited && offer.witness {
                proposals.push((
                    self.policy.rank(rank, Channel::Invitation, None),
                    100 + bias,
                    Intent::Help(id),
                ));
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
        if let Some(memory) = attention
            && memory.select(self.policy.persistence, &mut proposals, |i| match i {
                Intent::Wait(id, s, _) => json!({"wait":[id,s]}),
                _ => json!(i),
            })
        {
            options.push(json!({"retained":true}));
        }
        if self.policy.fallback {
            proposals.sort_by_key(|(tier, score, _)| std::cmp::Reverse((*tier, *score)));
            if let Some(&(tier, _, Intent::Work(first, ..))) = proposals.first()
                && !invitations.contains_key(first)
            {
                alternatives.extend(
                    proposals
                        .iter()
                        .skip(1)
                        .filter_map(|&(rank, _, i)| match i {
                            Intent::Work(id, ..)
                                if rank == tier && !invitations.contains_key(id) =>
                            {
                                Some(i)
                            }
                            _ => None,
                        }),
                );
            }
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
        alternatives: &mut Map<P, Vec<Intent<'a>>>,
    ) -> Map<P, Intent<'a>> {
        let t = w.now_tick().0;
        let mut proposed = Map::new();
        let reviewed = self.review(c, w);
        let policy = self.policy();
        for (&p, profile) in &c.people {
            if reviewed.contains(&p) || self.away.contains_key(&p) || self.wait.contains_key(&p) {
                continue;
            }
            let obs = w.worker_port(p).unwrap().observe();
            if obs.worker.busy || !self.calendar.available(&obs) {
                continue;
            }
            let mut inbox = self.inbox(c, obs, w);
            if policy.cooperation != Cooperation::Immediate
                && self.steps.values().any(|x| x.committed_to(p))
            {
                inbox.repair = None;
                inbox.offers.retain(|o| self.steps[o.id].committed_to(p));
            }
            let (intent, options) = inbox.choose(
                profile,
                &self.memory[&p],
                joint.entry(p).or_default(),
                (policy.persistence != Persistence::Reconsider)
                    .then(|| self.attention.entry(p).or_default()),
                alternatives.entry(p).or_default(),
            );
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
        let mut alternatives = Map::new();
        self.reply(c, w);
        let mut viable = Set::new();
        let proposed = self.proposals(c, w, &mut joint, &mut alternatives);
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
        if self.policy().arbitration == Arbitration::Rotate && !arbitration.is_empty() {
            let n = arbitration.len();
            arbitration.rotate_left(t as usize % n);
        }
        arbitration.sort_by_key(|(_, i)| matches!(i, Intent::Ask(id,_) if unclaimed.contains(id)));
        let mut turns = std::collections::VecDeque::from(
            arbitration
                .iter()
                .map(|&(&p, &i)| (p, i, false))
                .collect::<Vec<_>>(),
        );
        while let Some((p, intent, retry)) = turns.pop_front() {
            if retry {
                if w.observe_person(p).is_none_or(|a| a.busy) {
                    continue;
                }
                self.decisions
                    .push(json!({"tick":t,"worker":p,"fallback":intent}));
            } else if let Some(more) = alternatives.get(&p)
                && let Intent::Work(id, ..) = intent
                && !c
                    .experiments
                    .iter()
                    .flat_map(|e| &e.steps)
                    .any(|s| s.id == id && s.witness.is_some())
            {
                for &backup in more.iter().rev() {
                    turns.push_front((p, backup, true));
                }
            }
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
                Intent::Help(..) => continue,
                Intent::Wait(..) if self.policy().cooperation == Cooperation::Immediate => continue,
                Intent::Wait(id, ..) => id,
                Intent::Petition(id, _)
                | Intent::Ask(id, _)
                | Intent::Decline(id)
                | Intent::Work(id, ..) => id,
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
            if let Intent::Wait(_, station, estimate) = intent {
                if !self.ready(e, s, estimate) || x.request.as_ref().is_none_or(|r| r.to != p) {
                    continue;
                }
                {
                    let obs = w.observe_worker(p).unwrap();
                    let Some(panel) = obs.stations.iter().find(|a| a.station_id == station) else {
                        continue;
                    };
                    let pos = obs.worker.pos;
                    let walk = panel
                        .interaction_spots
                        .first()
                        .map(|dest| {
                            u64::from(pos.x.abs_diff(dest.x)) + u64::from(pos.y.abs_diff(dest.y))
                        })
                        .unwrap_or_default();
                    let Some(&(_, _, duration)) =
                        s.choices.iter().find(|a| a.0 == p && a.1 == station)
                    else {
                        continue;
                    };
                    let duration = if s.auto_ticks.is_some() {
                        duration
                    } else {
                        obs.worker.training.check_duration(duration)
                    };
                    if !w.qualified_operator(
                        p,
                        station,
                        sim_core::SimTick(estimate),
                        sim_core::SimTick(estimate + walk + duration),
                    ) {
                        continue;
                    }
                    if !self.calendar.is_disabled()
                        && estimate.saturating_sub(t) + walk + duration
                            > calendar::window_left(&obs.worker, obs.tick).unwrap_or_default()
                    {
                        continue;
                    }
                }
                if x.request
                    .as_ref()
                    .is_some_and(|r| r.to == p && estimate < r.until)
                {
                    viable.insert(id);
                }
                self.promise(t, e, s, p, estimate);
                continue;
            }
            if let Intent::Petition(_, right) = intent {
                self.petition(t, e, s, p, right);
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
                    responded: false,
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
            if self.gate(e, s, p, Right::Execute, t) != Gate::Allow
                || self.role(e, s).1.is_some_and(|a| a != p)
                || x.request.as_ref().is_some_and(|r| {
                    self.gate(e, s, r.to, Right::Accept, t) != Gate::Allow
                        || r.to != s.witness.unwrap_or(p)
                })
            {
                continue;
            }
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
            if (self.policy().fallback || self.policy().cooperation != Cooperation::Immediate)
                && let Err(reason) = w.check_action(&s.action(p, station, duration))
            {
                self.decisions.push(
                    json!({"tick":t,"worker":p,"step":id,"station":station,"blocked":reason}),
                );
                continue;
            }
            self.accept_request(t, e, s);
            self.commit_work(w, e, s, p, station, duration);
        }
        self.close_promises(c, t, &viable);
    }
}
