//! Checked management and authorized sensing. The arbiter only sees proposals after
//! every available worker has independently built a ranked list.
use super::*;
use sim_core::GridPos;
use strategy::{Channel, Learning};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Batch {
    tick: u64,
    version: u64,
    epoch: u64,
    role: String,
    id: String,
    handover: Option<String>,
    commands: Vec<Directive>,
    observe: Option<Query>,
}
impl Office {
    pub(super) fn project(&self, c: &Input, b: &Board, r: &Rules, out: &mut Value) {
        out["role"] = json!(self.role);
        out["epoch"] = json!(self.epoch);
        out["rights"] = json!(r.rights);
        out["messages"] = json!(b.messages);
        out["commitments"]=json!(b.cards.iter().enumerate().filter(|(_,x)|x.offered.is_some())
            .map(|(i,x)|json!({"id":c.jobs[i].id,"lead":x.lead.unwrap_or(c.jobs[i].owner),"offer":x.offered,
                "priority":x.priority,"assigned":x.promise,"epoch":x.generation,"expires":x.expires}))
            .collect::<Vec<_>>());
    }
    pub(super) fn capture(
        &mut self,
        c: &Input,
        b: &mut Board,
        view: &WorldView,
        q: Query,
        t: u64,
        delay: u64,
    ) {
        let n = b.messages.len();
        b.query(c, q, view, t);
        if b.messages.len() > n {
            let mut msg = b.messages.pop().unwrap();
            msg["delivered"] = json!(t + delay);
            if delay == 0 {
                b.messages.push(msg)
            } else {
                self.pending.push((t + delay, msg))
            }
        }
    }
    pub(super) fn validate(
        &self,
        c: &Input,
        r: &Rules,
        t: u64,
        v: u64,
        input: &Value,
    ) -> Result<Batch, String> {
        let req: Batch = serde_json::from_value(input.clone()).map_err(|_| "malformed decision")?;
        if req.tick != t
            || req.version != v
            || req.epoch != self.epoch
            || req.role != self.role
            || req.id.is_empty()
            || self.ids.contains(&req.id)
            || req.commands.len() > 8
            || req.handover.as_ref().is_some_and(|h| {
                !matches!(h.as_str(), "human" | "ai")
                    || *h == self.role
                    || !req.commands.is_empty()
                    || req.observe.is_some()
            })
            || req
                .observe
                .as_ref()
                .is_some_and(|q| !c.channels.contains(&q.kind))
            || req.commands.iter().any(|d| !r.rights.contains(&d.kind))
        {
            return Err("stale, duplicate or unauthorized decision".into());
        }
        Ok(req)
    }
    fn direct(
        &mut self,
        c: &Input,
        b: &mut Board,
        r: &Rules,
        d: &Directive,
        t: u64,
        v: u64,
    ) -> &'static str {
        if matches!(d.kind.as_str(), "zone" | "duty" | "assign" | "negotiate") {
            let (Some(p), Some(s)) = (d.worker, d.station) else {
                return "rejected";
            };
            if !r
                .profiles
                .iter()
                .any(|q| q.worker == p && q.zones.contains(&s))
            {
                return "rejected";
            }
            let u = self.persons.get_mut(&p).unwrap();
            if d.kind == "zone" {
                if b.cards.iter().any(|x| {
                    x.route.is_some_and(|z| z != s)
                        && x.returned.is_none()
                        && x.promise.is_some_and(|(w, _)| w == p)
                }) {
                    return "rejected";
                }
                if b.cards.iter().any(|x| {
                    x.route.is_none() && x.promise.is_some_and(|(w, z)| w == p && s != z)
                        || x.proposed.is_some_and(|(w, z, _, _)| w == p && s != z)
                }) {
                    return "rejected";
                }
                u.zone = if d.value == Some(0) { None } else { Some(s) };
                return "accepted";
            }
            if d.kind == "duty" {
                u.preference = Some(s);
                return "accepted";
            }
            if u.zone.is_some_and(|z| z != s) {
                return "rejected";
            }
        }
        b.command(c, d, v, t)
    }
    pub(super) fn submit(
        &mut self,
        c: &Input,
        b: &mut Board,
        view: &WorldView,
        r: &Rules,
        t: u64,
        input: &Value,
    ) -> Result<(), String> {
        let v = c
            .goals
            .iter()
            .rev()
            .find(|g| g["at"].as_u64().unwrap() <= t)
            .unwrap()["version"]
            .as_u64()
            .unwrap();
        let req = self.validate(c, r, t, v, input)?;
        b.messages.clear();
        b.receipts.clear();
        self.ids.insert(req.id.clone());
        if let Some(role) = req.handover {
            self.role = role;
            self.epoch += 1;
            b.receipts
                .push(json!({"request":req.id,"tick":t,"role":self.role,"epoch":self.epoch}));
        }
        for (seq, d) in req.commands.iter().enumerate() {
            let status = if d.kind == "zone"
                && d.worker.is_some_and(|p| {
                    view.workers
                        .iter()
                        .any(|w| w.id == p && (w.busy || w.carried_sample.is_some()))
                }) {
                "rejected"
            } else {
                self.direct(c, b, r, d, t, v)
            };
            b.receipts.push(json!({"id":d.id,"kind":d.kind,"status":status,"tick":t,"request":req.id,"seq":seq}));
            b.log
                .push(json!({"tick":t,"command":d,"status":status,"request":req.id,"seq":seq}));
        }
        if let Some(q) = req.observe.or_else(|| {
            self.camera.map(|target| Query {
                kind: "camera".into(),
                target,
            })
        }) {
            self.camera = (q.kind == "camera").then_some(q.target);
            self.capture(c, b, view, q, t, r.communication);
        }
        Ok(())
    }
}

#[derive(Copy, Clone)]
struct Intent {
    approach: Option<u64>,
    i: usize,
    station: S,
    action: PhysicalAction,
}
#[derive(Copy, Clone)]
struct Offer {
    handoff: bool,
    i: usize,
    station: S,
    action: PhysicalAction,
    destination: GridPos,
    tier: i32,
    priority: i32,
    due: u64,
}
// Each person exposes only the request they have reached in their own list.
// A rejected action exposes the next one, which must compete again, even if
// the first choice was for a different item. No claim survives this round.
struct Requests {
    worker: P,
    options: Vec<Intent>,
    retry: usize,
}

impl Requests {
    fn current(&self) -> Intent {
        self.options[self.retry]
    }
}

// Compete only for the same ready output or staged item. Equal bids retain
// the configured arbitration order. Grid distance is not a promised ETA.
fn next_request(pending: &[Requests], rule: staff::PickupOrder) -> usize {
    use staff::PickupOrder;
    let first = pending[0].current();
    if matches!(rule, PickupOrder::Queue) || first.approach.is_none() {
        return 0;
    }
    pending
        .iter()
        .enumerate()
        .filter_map(|(k, requests)| {
            let next = requests.current();
            if (next.i, next.station) != (first.i, first.station) {
                return None;
            }
            let distance = next.approach?;
            let bid = match rule {
                PickupOrder::Ready => u64::from(distance != 0),
                PickupOrder::Nearby => distance,
                PickupOrder::Queue => unreachable!(),
            };
            Some((bid, k))
        })
        .min()
        .unwrap()
        .1
}

impl staff::Person {
    // No case, World, private draws, colleagues' calendar or remote station state here.
    fn choose(
        &mut self,
        me: &staff::Profile,
        pos: GridPos,
        offers: Vec<Offer>,
        policy: strategy::Policy,
        t: u64,
    ) -> Vec<Intent> {
        let mut options = vec![];
        for o in offers {
            if self
                .blocked
                .get(&(o.i, o.station))
                .is_some_and(|&at| at > t)
            {
                continue;
            }
            let dist = u64::from(pos.x.abs_diff(o.destination.x))
                + u64::from(pos.y.abs_diff(o.destination.y));
            let ability = self
                .skill
                .get(&o.station)
                .copied()
                .unwrap_or_default()
                .min(100);
            let pref = if self.preference.or(me.preferred) == Some(o.station) {
                30
            } else {
                0
            };
            let slack = o.due as i64 - t as i64;
            let rank = policy.rank(o.tier, Channel::Direct, Some(slack));
            let score = policy.score(
                100 * i64::from(o.priority) + pref + i64::from(ability),
                dist,
                slack,
                false,
            );
            let action = if dist > 0 {
                PhysicalAction::MoveWorker {
                    worker_id: me.worker,
                    destination: o.destination,
                }
            } else {
                o.action
            };
            options.push((
                rank,
                score,
                Intent {
                    approach: o.handoff.then_some(dist),
                    i: o.i,
                    station: o.station,
                    action,
                },
            ));
        }
        self.focus.select(policy.persistence, &mut options, |x| {
            json!([x.i, x.station])
        });
        options.sort_by_key(|&(tier, score, _)| std::cmp::Reverse((tier, score)));
        if !policy.fallback {
            options.truncate(1)
        }
        options.into_iter().map(|x| x.2).collect()
    }
}

impl Office {
    pub(super) fn work(
        &mut self,
        c: &Input,
        b: &mut Board,
        w: &mut World,
        view: &WorldView,
        r: &Rules,
        t: u64,
    ) {
        b.start_loaded(c, w, view, t);
        for door in w.airlocks() {
            *self
                .activity
                .entry("threshold_queue_ticks".into())
                .or_default() += door.queue.len() as u64;
            *self
                .activity
                .entry("threshold_occupied_ticks".into())
                .or_default() += door.occupants.len() as u64;
        }
        self.organize(c, b, r, t);
        // A confirmed take reserves its downstream shelf until physical placement.
        // Occupancy then belongs to World until the next carrier really picks up.
        let mut reserved: Set<_> = b
            .cards
            .iter()
            .filter(|x| x.collected && x.staged.is_none() && x.returned.is_none())
            .filter_map(|x| x.route.and_then(|s| r.relay(s)))
            .collect();
        reserved.extend(
            view.storage_slots
                .iter()
                .filter(|s| s.occupant.is_some())
                .map(|s| s.id)
                .filter(|id| r.is_relay(*id)),
        );
        // One approach per station. A chamber and its discharge shelf can progress
        // concurrently. Do not send a third carrier into a full downstream route.
        // A carrier may wait for autonomous ejection only if it needs no
        // human unload first. Never commit the last free hands to that cycle.
        let mut intake_busy: Set<_> = view
            .stations
            .iter()
            .filter(|s| {
                match w.equipment(s.id).and_then(|e| e.output_capacity) {
                    // Undeclared buffers share the chamber with the finished item.
                    None => s.process.is_some() || !s.output_samples.is_empty(),
                    Some(cap) => s.process.is_some() && s.output_samples.len() >= cap as usize,
                }
            })
            .map(|s| s.id)
            .collect();
        let mut in_process = Set::new();
        for x in &b.cards {
            if let Some(station) = x.route {
                if x.loaded.is_none() {
                    intake_busy.insert(station);
                } else if !x.collected {
                    in_process.insert(station);
                }
            }
        }
        let blocked = |s, reserved: &Set<StorageSlotId>| {
            r.relay(s).is_some_and(|slot| reserved.contains(&slot))
        };
        let mut suggestions = vec![];
        let mut worked = Set::new();
        let available: Vec<_> = b
            .cards
            .iter()
            .enumerate()
            .filter(|(_, x)| x.offered.is_some() && x.returned.is_none())
            .map(|(i, _)| i)
            .collect();
        for me in &r.profiles {
            let worker_id = me.worker;
            let person = self.persons.get_mut(&worker_id).unwrap();
            let obs = w.worker_port(worker_id).unwrap().observe();
            if obs.worker.busy {
                worked.insert(worker_id);
                continue;
            }
            if !c.present(worker_id, t) || !r.on_duty(worker_id, t, c.period) || t < person.until {
                continue;
            }
            if person.fatigue >= r.rest_after && obs.worker.carried_sample.is_none() {
                person.fatigue = 0;
                person.until = t + r.rest_length;
                if r.rest_length > 0 {
                    continue;
                }
            }
            let mut offers = vec![];
            for &i in &available {
                let j = &c.jobs[i];
                let x = &b.cards[i];
                let sample_id = c.scene.samples[i].id;
                let slot_id = c.scene.samples[i].home_slot;
                if !j.eligible.contains(&worker_id) {
                    continue;
                }
                let offer = |station: S, tier, action, destination| Offer {
                    handoff: matches!(action, PhysicalAction::TakeFromRun { .. })
                        || matches!(action, PhysicalAction::PickupSample {slot_id, ..} if r.is_relay(slot_id)),
                    i,
                    station,
                    action,
                    destination,
                    tier,
                    priority: x.priority,
                    due: j.due,
                };
                let rack = |slot_id| {
                    c.scene
                        .storage_slots
                        .iter()
                        .find(|s| s.id == slot_id)
                        .unwrap()
                        .interaction_pos
                };
                let dock = |s: S| {
                    view.stations
                        .iter()
                        .find(|z| z.id == s)
                        .unwrap()
                        .interaction_pos
                };
                let allowed = |s: S| me.zones.contains(&s) && person.zone.is_none_or(|z| z == s);
                if obs.worker.carried_sample == Some(sample_id) {
                    let Some(station_id) = x.route else { continue };
                    if x.loaded.is_none() {
                        offers.push(offer(
                            station_id,
                            4,
                            PhysicalAction::LoadChamber {
                                worker_id,
                                sample_id,
                                station_id,
                            },
                            dock(station_id),
                        ))
                    } else {
                        let slot_id = r
                            .relay(station_id)
                            .filter(|_| x.staged.is_none())
                            .unwrap_or(slot_id);
                        offers.push(offer(
                            station_id,
                            4,
                            PhysicalAction::PlaceSample {
                                worker_id,
                                sample_id,
                                slot_id,
                            },
                            rack(slot_id),
                        ))
                    }
                } else if obs.worker.carried_sample.is_none()
                    && let (Some(station), Some(at)) = (x.route, x.staged)
                    && t >= at + r.communication
                    && allowed(station)
                    && let Some(slot_id) = r.relay(station)
                    && view.samples[i].location == (SampleLocation::StorageSlot { slot_id })
                {
                    offers.push(offer(
                        station,
                        3,
                        PhysicalAction::PickupSample {
                            worker_id,
                            sample_id,
                            slot_id,
                        },
                        rack(slot_id),
                    ))
                } else if obs.worker.carried_sample.is_none()
                    && let Some((at, station_id, process_id)) = x.output
                    && at <= t
                    && allowed(station_id)
                    && !blocked(station_id, &reserved)
                {
                    offers.push(offer(
                        station_id,
                        3,
                        PhysicalAction::TakeFromRun {
                            worker_id,
                            sample_id,
                            station_id,
                            process_id,
                        },
                        dock(station_id),
                    ))
                } else if x.route.is_none() && obs.worker.carried_sample.is_none() {
                    if x.promise
                        .map_or(x.lead.unwrap_or(j.owner) != worker_id, |(p, _)| {
                            p != worker_id
                        })
                    {
                        continue;
                    }
                    for &s in &j.stations {
                        if allowed(s)
                            && x.promise.is_none_or(|(_, z)| z == s)
                            && !intake_busy.contains(&s)
                            && !(in_process.contains(&s) && blocked(s, &reserved))
                        {
                            offers.push(offer(
                                s,
                                if x.promise.is_some() { 2 } else { 1 },
                                PhysicalAction::PickupSample {
                                    worker_id,
                                    sample_id,
                                    slot_id,
                                },
                                rack(slot_id),
                            ))
                        }
                    }
                }
            }
            let options = person.choose(me, obs.worker.pos, offers, r.policy, t);
            if let Some(first) = options.first() {
                b.log.push(json!({"tick":t,"worker":worker_id,"intent":c.jobs[first.i].id,"station":first.station,"options":options.len()}));
                suggestions.push(Requests {
                    worker: worker_id,
                    options,
                    retry: 0,
                });
            }
        }
        r.policy.arbitrate(&mut suggestions, t);
        let mut claimed = Set::new();
        while !suggestions.is_empty() {
            let k = next_request(&suggestions, r.pickup_order);
            let req = &suggestions[k];
            let (p, retry) = (req.worker, req.retry);
            let Intent {
                i, station, action, ..
            } = req.current();
            // A relay pickup continues the existing route and never buys new stock.
            let picking =
                b.cards[i].route.is_none() && matches!(action, PhysicalAction::PickupSample { .. });
            let unloading = matches!(action, PhysicalAction::TakeFromRun { .. });
            let denied = claimed.contains(&i)
                || unloading && blocked(station, &reserved)
                || b.cards[i].walking.is_some_and(|who| who != p)
                || picking
                    && (self.stock == 0
                        || self.clean.get(&station).is_some_and(|&at| at > t)
                        || intake_busy.contains(&station)
                        || in_process.contains(&station) && blocked(station, &reserved));
            let person = self.persons.get_mut(&p).unwrap();
            let me = r.profiles.iter().find(|q| q.worker == p).unwrap();
            let left = if me.duration == c.period {
                u64::MAX
            } else {
                me.duration - ((t + c.period - me.shift) % c.period)
            };
            if denied
                || matches!(action, PhysicalAction::LoadChamber { .. })
                    && self.clean.get(&station).is_some_and(|&at| t < at)
                || w.check_action(&action).is_err()
                || left < c.period && !launch_ticks(w, &action).is_ok_and(|ticks| ticks <= left)
            {
                person.blocked.insert((i, station), t + 2);
                *self
                    .activity
                    .entry(if denied {
                        "contended".into()
                    } else {
                        "refused".into()
                    })
                    .or_default() += 1;
            } else if let CommandOutcome::Accepted { job_id, .. } =
                w.apply_command(Command::SubmitAction { action })
            {
                claimed.insert(i);
                if matches!(action, PhysicalAction::MoveWorker { .. }) {
                    b.cards[i].walking = Some(p)
                }
                if picking {
                    intake_busy.insert(station);
                    b.cards[i].route = Some(station);
                    b.cards[i].expires = None;
                    *self.activity.entry("issued".into()).or_default() += 1;
                    self.stock -= 1
                }
                // Handling a device draws on attention as well as elapsed duty time.
                // Familiar operators spend less effort. Travel and the machine clock are unchanged.
                if matches!(
                    action,
                    PhysicalAction::TakeFromRun { .. } | PhysicalAction::LoadChamber { .. }
                ) {
                    let proficiency =
                        me.skill + person.skill.get(&station).copied().unwrap_or_default();
                    let effort = 12_u32.saturating_sub(proficiency);
                    person.fatigue += u64::from(effort);
                    *self.activity.entry("handling_effort".into()).or_default() +=
                        u64::from(effort);
                }
                if r.policy.learning != Learning::None
                    && matches!(
                        action,
                        PhysicalAction::TakeFromRun { .. } | PhysicalAction::LoadChamber { .. }
                    )
                {
                    *person.skill.entry(station).or_default() += 1;
                }
                worked.insert(p);
                if matches!(action, PhysicalAction::TakeFromRun { .. }) {
                    if let Some(slot) = r.relay(station) {
                        reserved.insert(slot);
                    }
                    b.cards[i].collected = true;
                    b.cards[i].output = None;
                }
                let j = &c.jobs[i];
                b.log.push(json!({"tick":t,"job":j.id,"lead":b.cards[i].lead.unwrap_or(j.owner),"physical":job_id,"action":action,"fallback":retry}));
                suggestions.remove(k);
                continue;
            }
            suggestions[k].retry += 1;
            if suggestions[k].retry == suggestions[k].options.len() {
                suggestions.remove(k);
            }
        }
        for (&p, u) in &mut self.persons {
            let phase = if worked.contains(&p) {
                u.fatigue += 1;
                "busy"
            } else if !c.present(p, t) || !r.on_duty(p, t, c.period) {
                "off"
            } else if t < u.until {
                "rest"
            } else {
                "ready"
            };
            *self.activity.entry(phase.into()).or_default() += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use staff::PickupOrder::*;

    #[test]
    fn fallback_reenters_the_same_pickup_competition() {
        let request = |worker, i, distance| Intent {
            i,
            station: S(1),
            approach: Some(distance),
            action: if distance == 0 {
                PhysicalAction::PickupSample {
                    worker_id: P(worker),
                    sample_id: SampleId(i as u32 + 1),
                    slot_id: StorageSlotId(101),
                }
            } else {
                PhysicalAction::MoveWorker {
                    worker_id: P(worker),
                    destination: GridPos { x: 1, y: 2 },
                }
            },
        };
        let mut requests = [
            Requests {
                worker: P(1),
                options: vec![request(1, 1, 2), request(1, 0, 4)],
                retry: 0,
            },
            Requests {
                worker: P(2),
                options: vec![request(2, 0, 0)],
                retry: 0,
            },
        ];
        // On-site interest in a different job cannot preempt the first choice.
        assert_eq!(next_request(&requests, Nearby), 0);
        requests[0].retry += 1;
        assert_eq!(next_request(&requests, Queue), 0);
        assert_eq!(next_request(&requests, Ready), 1);
        assert_eq!(next_request(&requests, Nearby), 1);
        requests[1].options[0] = request(2, 0, 4);
        assert_eq!(next_request(&requests, Nearby), 0);
    }
}
