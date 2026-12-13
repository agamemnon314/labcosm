pub(super) mod local;
use super::*;
use sim_core::WorkerObservation;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
enum Intent<'a> {
    Work(&'a str, StationId, u64),
    Help(&'a str),
    Repair(StationId, u64),
    Wait,
}

struct Offer<'a> {
    id: &'a str,
    source: Source,
    due: u64,
    release: u64,
    help: bool,
    joint: bool,
    invited_helper: Option<WorkerId>,
    forced: bool,
    reserved: bool,
    skilled: bool,
    choices: Vec<(local::Choice, bool)>,
}

struct Inbox<'a> {
    offers: Vec<Offer<'a>>,
    repair: Option<(StationId, u64)>,
}

impl State {
    // The host builds each inbox independently. Never send another worker's private candidate list.
    fn inbox<'a>(&self, case: &'a Case, obs: &WorkerObservation, world: &World) -> Inbox<'a> {
        let p = obs.worker.id;
        let offers = case
            .work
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
                let help = x.invited && w.helper == Some(p);
                let owner = x.owner.or(w.owner);
                let offered = !w.locked
                    && !x.managed
                    && x.station.is_none()
                    && owner.is_some_and(|id| self.away.contains_key(&id));
                if !help && owner.is_some_and(|o| o != p) && !offered {
                    return None;
                }
                let skilled = obs.worker.skills.satisfies(w.skill);
                let choices = if !help && skilled && w.release <= obs.tick.0 {
                    local::choices(world, obs, &w.choices, x.station, w.helper.is_some(), None)
                        .into_iter()
                        .map(|choice| {
                            let locked = choice.access != local::Access::Unseen
                                && self.reserved(case, obs.tick.0, &w.id, p, Some(choice.station));
                            (choice, locked)
                        })
                        .collect()
                } else {
                    vec![]
                };
                Some(Offer {
                    id: &w.id,
                    source: w.source,
                    due: w.due,
                    release: w.release,
                    help,
                    joint: w.helper.is_some(),
                    invited_helper: w.helper.filter(|_| x.invited),
                    skilled,
                    forced: !help && x.go,
                    reserved: help && self.reserved(case, obs.tick.0, &w.id, p, None),
                    choices,
                })
            })
            .collect();
        Inbox {
            offers,
            repair: local::repair(world, obs),
        }
    }
}
impl<'a> Inbox<'a> {
    fn choose(
        self,
        profile: &Profile,
        obs: &WorkerObservation,
        joint: &mut local::JointOptions<'a>,
    ) -> (local::Selection<'a, Intent<'a>>, Vec<Value>) {
        let t = obs.tick.0;
        let mut considered = vec![];
        let forced = self.offers.iter().any(|offer| offer.forced);
        if !forced && let Some((station, generation)) = self.repair {
            return (
                local::Selection::single(Intent::Repair(station, generation)),
                vec![json!({"fault":station})],
            );
        }
        let mut candidates = vec![];
        let mut invitations = BTreeMap::new();
        for w in self.offers {
            if w.release > t || (forced && !w.forced) {
                considered.push(json!({"id":w.id,"blocked":"release_or_instruction"}));
                continue;
            }
            if let Some(helper) = w.invited_helper {
                invitations.insert(w.id, (w.due, helper));
            }
            if w.help {
                let score = i64::from(profile.help);
                considered.push(json!({"id":w.id,"help":score}));
                if score >= 0 && !w.reserved {
                    candidates.push((1, score, Intent::Help(w.id)));
                }
                continue;
            }
            if !w.skilled {
                considered.push(json!({"id":w.id,"blocked":"skill"}));
                continue;
            }
            for (choice, locked) in w.choices {
                let local::Choice {
                    station,
                    duration,
                    access,
                } = choice;
                if locked {
                    considered.push(json!({"id":w.id,"blocked":"locked"}));
                    continue;
                }
                if let local::Access::Blocked(reason) = access {
                    considered.push(json!({"id":w.id,"station":station,"blocked":reason}));
                    continue;
                }
                if access != local::Access::Open {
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
                if w.joint {
                    joint.add(w.id, station, duration, score);
                }
                candidates.push((1, score, Intent::Work(w.id, station, duration)));
            }
        }
        let selection = local::Selection::rank(candidates, |intent| {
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
        (
            selection.unwrap_or_else(|| local::Selection::single(Intent::Wait)),
            considered,
        )
    }
}

impl State {
    pub(super) fn decide(&mut self, case: &Case, world: &mut World) {
        let t = world.now_tick().0;
        let mut proposals = BTreeMap::new();
        let mut joint = BTreeMap::new();
        for &p in case.people.keys() {
            let obs = world.worker_port(p).unwrap().observe();
            let (choice, options) = if obs.worker.busy
                || !obs.worker.on_duty
                || self.away.contains_key(&p)
                || self.wait.contains_key(&p)
            {
                (
                    local::Selection::single(Intent::Wait),
                    vec![json!({"unavailable":true})],
                )
            } else {
                self.inbox(case, &obs, world).choose(
                    &case.people[&p],
                    &obs,
                    joint.entry(p).or_default(),
                )
            };
            self.decisions
                .push(json!({"tick":t,"worker":p,"options":options,"intent":choice.first}));
            proposals.insert(p, choice);
        }
        let choices = local::coordinate(&proposals, |p, id, h| {
            if let Err(reason) = joint.get_mut(&p).unwrap().resolve(world, id, p, h) {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"id":id,"blocked":reason}));
                return false;
            }
            true
        });
        for (p, selection) in proposals {
            if choices.get(&p) != Some(&selection.first) {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"coordinated":choices.get(&p)}));
            }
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
            if claimed.contains(id) {
                self.decisions
                    .push(json!({"tick":t,"worker":p,"lost_claim":id}));
                continue;
            }
            let x = self.tickets.get_mut(id).unwrap();
            let (s, duration) = if let Some(h) = w.helper {
                if !matches!(choices.get(&h),Some(Intent::Help(k)) if *k==id) {
                    self.decisions.push(json!({"tick":t,"worker":p,"ask":h,"id":id,"response":if x.invited{"declined_or_busy"}else{"pending"}}));
                    x.invited = true;
                    claimed.insert(id);
                    continue;
                }
                match joint.get_mut(&p).unwrap().resolve(world, id, p, h) {
                    Ok(pair) => pair,
                    Err(reason) => {
                        self.decisions
                            .push(json!({"tick":t,"worker":p,"id":id,"blocked":reason}));
                        continue;
                    }
                }
            } else {
                (s, duration)
            };
            let action = match w.helper {
                Some(h) => PhysicalAction::JointCheck {
                    operator: p,
                    witness: h,
                    station_id: s,
                    witness_skill: sim_core::SkillMask::NONE,
                    duration_ticks: duration,
                },
                None => PhysicalAction::ManualCheck {
                    operator: p,
                    station_id: s,
                    duration_ticks: duration,
                },
            };
            let mut outcome = world.apply_command(Command::SubmitAction { action });
            // Preserve the v1 occupancy receipt, without a second submission.
            if matches!(
                outcome,
                CommandOutcome::Rejected {
                    reason: sim_core::RejectReason::ActionBlocked {
                        reason: sim_core::ActionBlock::StationBusy
                    }
                }
            ) && let Some(r) = world.view().reservations.iter().find(|r| r.station_id == s)
            {
                outcome = CommandOutcome::Rejected {
                    reason: sim_core::RejectReason::StationOccupied {
                        station_id: s,
                        occupied_by: sim_core::StationOccupancy {
                            worker_id: r.claimant,
                            job_id: r.job_id,
                        },
                    },
                };
            }
            self.decisions
                .push(json!({"tick":t,"worker":p,"id":id,"station":s,"outcome":outcome}));
            if let CommandOutcome::Accepted { job_id, .. } = outcome {
                claimed.insert(id);
                let old = x.owner.or(w.owner);
                if old.is_some_and(|o| o != p) {
                    self.decisions
                        .push(json!({"tick":t,"handoff_accepted":id,"from":old,"to":p}));
                }
                x.owner = Some(p);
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
