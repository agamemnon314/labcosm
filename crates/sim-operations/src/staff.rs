//! Information delivery, expiring delegation, local duty and practice memory.
use super::*;
use strategy::{Attention, Policy};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Relay {
    pub(super) station: S,
    pub(super) slot: StorageSlotId,
}

#[derive(Copy, Clone, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PickupOrder {
    #[default]
    Queue,
    Ready,
    Nearby,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rules {
    #[serde(default)]
    pub(super) pickup_order: PickupOrder,
    #[serde(default)]
    relays: Vec<Relay>,
    pub(super) policy: Policy,
    pub(super) lease: u64,
    pub(super) practice: bool,
    pub(super) rights: Vec<String>,
    pub(super) profiles: Vec<Profile>,
    pub(super) cooperation: bool,
    pub(super) communication: u64,
    pub(super) rest_after: u64,
    pub(super) rest_length: u64,
    pub(super) supply: u32,
    pub(super) replenish: u32,
    pub(super) cleanup: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub(super) worker: P,
    pub(super) shift: u64,
    pub(super) duration: u64,
    pub(super) zones: Vec<S>,
    pub(super) preferred: Option<S>,
    pub(super) skill: u32,
}
impl Rules {
    pub(super) fn is_relay(&self, id: StorageSlotId) -> bool {
        self.relays.iter().any(|link| link.slot == id)
    }
    pub(super) fn relay(&self, station: S) -> Option<StorageSlotId> {
        self.relays
            .iter()
            .find(|link| link.station == station)
            .map(|link| link.slot)
    }

    pub(super) fn on_duty(&self, p: P, t: u64, period: u64) -> bool {
        self.profiles
            .iter()
            .find(|q| q.worker == p)
            .is_some_and(|q| (t + period - q.shift) % period < q.duration)
    }
}

#[derive(Default)]
pub(super) struct Person {
    pub(super) focus: Attention,
    pub(super) fatigue: u64,
    pub(super) until: u64,
    pub(super) skill: Map<S, u32>,
    pub(super) blocked: Map<(usize, S), u64>,
    pub(super) zone: Option<S>,
    pub(super) preference: Option<S>,
}
pub(super) struct Call {
    pub(super) from: P,
    pub(super) to: P,
    pub(super) received: u64,
    pub(super) until: u64,
    pub(super) generation: u64,
}
#[derive(Default)]
pub(super) struct Office {
    pub(super) persons: Map<P, Person>,
    pub(super) calls: Map<usize, Call>,
    pub(super) attempts: Map<usize, usize>,
    pub(super) retry: Map<usize, u64>,
    pub(super) clean: Map<S, u64>,
    pub(super) stock: u32,
    pub(super) role: String,
    pub(super) epoch: u64,
    pub(super) ids: Set<String>,
    pub(super) pending: Vec<(u64, Value)>,
    pub(super) camera: Option<u32>,
    pub(super) activity: Map<String, u64>,
}
impl Office {
    pub(super) fn new(c: &Input, people: &[P], view: &WorldView) -> Result<Self, String> {
        let mut office = Self {
            role: "human".into(),
            ..Self::default()
        };
        let Some(r) = &c.rules else { return Ok(office) };
        let valid = |s: S| view.stations.iter().any(|v| v.id == s);
        let mut destinations = Set::new();
        let mut sources = Set::new();
        for link in &r.relays {
            if !valid(link.station)
                || !sources.insert(link.station)
                || !destinations.insert(link.slot)
                || !c.scene.storage_slots.iter().any(|s| s.id == link.slot)
                || c.scene.samples.iter().any(|s| s.home_slot == link.slot)
            {
                return Err("invalid relay station or slot".into());
            }
        }
        if r.policy.cooperation != strategy::Cooperation::Immediate
            || r.policy.prediction == strategy::Prediction::Reply
            || r.policy.learning == strategy::Learning::Feedback
            || r.profiles.len() != people.len()
            || r.profiles.iter().any(|q| {
                !people.contains(&q.worker)
                    || q.shift >= c.period
                    || q.duration == 0
                    || q.duration > c.period
                    || q.zones.is_empty()
                    || q.zones.iter().any(|&s| !valid(s))
                    || q.preferred.is_some_and(|s| !valid(s))
                    || q.skill > 100
                    || office.persons.insert(q.worker, Person::default()).is_some()
            })
            || r.lease <= r.communication
            || r.lease > 10000
            || r.communication == 0
            || r.rest_after == 0
            || r.rest_length > c.period
            || r.cleanup > c.period
            || r.rights.iter().any(|s| {
                !matches!(
                    s.as_str(),
                    "priority" | "lead" | "assign" | "negotiate" | "zone" | "duty"
                )
            })
            || c.jobs.iter().enumerate().any(|(i, j)| {
                j.due > 1000000
                    || view.samples[i].id != SampleId(i as u32 + 1)
                    || !c
                        .scene
                        .storage_slots
                        .iter()
                        .any(|a| a.id == view.samples[i].home_slot)
                    || !r.profiles.iter().any(|q| {
                        j.eligible.contains(&q.worker)
                            && q.zones.iter().any(|s| j.stations.contains(s))
                    })
            })
            || c.goals.iter().any(|g| {
                !matches!(g["direction"].as_str(), Some("max" | "min"))
                    || !g["unit"].is_string()
                    || !matches!(g["settle"].as_str(), Some("separate" | "sum"))
            })
            || c.away
                .iter()
                .any(|&(p, a, b)| !people.contains(&p) || a >= b)
            || c.outages.iter().any(|&(s, a, b)| !valid(s) || a >= b)
        {
            return Err("invalid staff, work, goal or operating rules".into());
        }
        for station in std::iter::once(&c.scene.station).chain(&c.scene.extra_stations) {
            if station.equipment.output_capacity == Some(0)
                || station.physical_mode.is_none_or(|mode| {
                    mode.start_trigger != sim_core::StartTrigger::ExplicitStart
                        || mode.completion_disposition
                            != sim_core::CompletionDisposition::EjectToOutput
                })
            {
                return Err("v2 requires explicit start and automatic output".into());
            }
        }
        office.stock = r.supply;
        Ok(office)
    }
    pub(super) fn deliver(
        &mut self,
        c: &Input,
        b: &mut Board,
        view: &WorldView,
        w: &World,
        r: &Rules,
        t: u64,
    ) {
        if t > 0 && t.is_multiple_of(c.period) {
            self.stock = self.stock.saturating_add(r.replenish)
        }
        self.pending.retain(|(at, msg)| {
            if *at <= t {
                b.messages.push(msg.clone());
                false
            } else {
                true
            }
        });
        for (x, item) in b.cards.iter_mut().zip(&view.samples) {
            if !x.collected
                && x.output.is_none()
                && let SampleLocation::StationOutput { station_id } = item.location
                && let Some(process) = w.sample_process(item.id)
            {
                x.output = Some((t + r.communication, station_id, process));
                self.clean.insert(station_id, t + r.cleanup);
            }
        }
        let mut replies = vec![];
        for (&i, a) in &self.calls {
            let x = &b.cards[i];
            let j = &c.jobs[i];
            let invalid = x.generation != a.generation
                || x.route.is_some()
                || x.promise.is_some()
                || x.lead.unwrap_or(j.owner) != a.from;
            if invalid || t >= a.until {
                replies.push((i, if invalid { "withdrawn" } else { "timeout" }, None));
                continue;
            }
            if t < a.received || !c.present(a.to, t) || !r.on_duty(a.to, t, c.period) {
                continue;
            }
            let q = r.profiles.iter().find(|q| q.worker == a.to).unwrap();
            let person = &self.persons[&a.to];
            let free = view
                .workers
                .iter()
                .any(|p| p.id == a.to && !p.busy && p.carried_sample.is_none())
                && person.until <= t
                && !b
                    .cards
                    .iter()
                    .any(|x| x.route.is_none() && x.promise.is_some_and(|(p, _)| p == a.to));
            let s = j
                .stations
                .iter()
                .find(|s| q.zones.contains(s) && person.zone.is_none_or(|z| z == **s));
            if s.is_none() || !free {
                replies.push((i, "decline", None))
            } else {
                replies.push((i, "accept", s.copied()))
            }
        }
        for (i, mut status, s) in replies {
            let a = self.calls.remove(&i).unwrap();
            if let Some(station) = s {
                if b.cards
                    .iter()
                    .any(|x| x.route.is_none() && x.promise.is_some_and(|(p, _)| p == a.to))
                {
                    status = "conflict";
                } else {
                    let x = &mut b.cards[i];
                    x.promise = Some((a.to, station));
                    x.generation += 1;
                    x.expires = Some(t + r.lease);
                }
            }
            self.retry.insert(i, t + r.communication);
            b.log.push(json!({"tick":t,"reply":status,"id":c.jobs[i].id,"from":a.from,"to":a.to,"generation":a.generation}));
        }
    }
    // An invitation uses published qualifications only. Private attendance is checked by the recipient.
    pub(super) fn organize(&mut self, c: &Input, b: &mut Board, r: &Rules, t: u64) {
        if !r.cooperation {
            return;
        }
        let mut sent = Set::new();
        for (i, j) in c.jobs.iter().enumerate() {
            let x = &b.cards[i];
            let Some(at) = x.offered else { continue };
            let lead = x.lead.unwrap_or(j.owner);
            if x.promise.is_some()
                || x.route.is_some()
                || x.walking.is_some()
                || self.calls.contains_key(&i)
                || self.retry.get(&i).is_some_and(|&n| n > t)
                || !c.present(lead, t)
                || !r.on_duty(lead, t, c.period)
                || self.persons[&lead].until > t
                || j.eligible.contains(&lead) && t < at + c.lag(at)
                || !sent.insert(lead)
            {
                continue;
            }
            let choices: Vec<_> = j.eligible.iter().copied().filter(|&p| p != lead).collect();
            if choices.is_empty() {
                continue;
            }
            let n = self.attempts.entry(i).or_default();
            let to = choices[*n % choices.len()];
            *n += 1;
            self.calls.insert(
                i,
                Call {
                    from: lead,
                    to,
                    received: t + r.communication,
                    until: t + r.lease,
                    generation: x.generation,
                },
            );
            b.log
                .push(json!({"tick":t,"ask":j.id,"from":lead,"to":to,"generation":x.generation}));
        }
    }
}
