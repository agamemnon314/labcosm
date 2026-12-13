//! Host-side admission for both protocols. Only project the acting person's
//! choices. Ranking cannot inspect the world or another person's decisions.
use sim_core::{ActionBlock, PhysicalAction, StationId, WorkerId, WorkerObservation, World};
use std::collections::BTreeMap;

pub(in crate::shift) struct Choice {
    pub station: StationId,
    pub duration: u64,
    pub access: Access,
}

/// The absence of a preflight error does not establish that work is possible.
/// Only an active reservation, process or repair gives a local reason to wait.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::shift) enum Access {
    Unseen,
    Unavailable,
    Busy,
    Open,
    Blocked(ActionBlock),
    OutsideWindow,
}

pub(in crate::shift) fn panel_access(obs: &WorkerObservation, station: StationId) -> Access {
    let Some(a) = obs.stations.iter().find(|a| a.station_id == station) else {
        return Access::Unseen;
    };
    if a.supply_interrupted || !a.output_samples.is_empty() || (a.fault && !a.under_repair) {
        Access::Unavailable
    } else if a.under_repair || a.occupied_by_worker.is_some() || a.process_id.is_some() {
        Access::Busy
    } else {
        Access::Open
    }
}

pub(in crate::shift) fn choices(
    world: &World,
    obs: &WorkerObservation,
    declared: &[(WorkerId, StationId, u64)],
    forced: Option<StationId>,
    joint: bool,
    auto_ticks: Option<u64>,
) -> Vec<Choice> {
    let operator = obs.worker.id;
    declared
        .iter()
        .filter(|&&(p, s, _)| p == operator && forced.is_none_or(|f| f == s))
        .map(|&(_, station, duration)| {
            // Never probe a hidden panel, a busy station that may be worth
            // waiting for, or the other person's availability before consent.
            let mut access = panel_access(obs, station);
            if joint
                && obs
                    .stations
                    .iter()
                    .any(|panel| panel.station_id == station && panel.interaction_spots.len() < 2)
            {
                access = Access::Unavailable;
            }
            if access == Access::Open && !joint {
                let action = match auto_ticks {
                    Some(ticks) => PhysicalAction::SetupSelfCheck {
                        operator,
                        station_id: station,
                        setup_ticks: duration,
                        auto_ticks: ticks,
                    },
                    None => PhysicalAction::ManualCheck {
                        operator,
                        station_id: station,
                        duration_ticks: duration,
                    },
                };
                if let Err(reason) = world.check_action(&action) {
                    access = Access::Blocked(reason);
                }
            }
            Choice {
                station,
                duration,
                access,
            }
        })
        .collect()
}

/// A worker consents to roles only if a joint action won locally. Alternatives
/// must be at the same priority (an instruction cannot be displaced by a favor).
/// Only an invitation already in the inbox can supply a role.
pub(in crate::shift) struct Role<'a> {
    pub id: &'a str,
    pub due: u64,
    /// Some for the operator, None for the volunteer.
    pub witness: Option<WorkerId>,
}

pub(in crate::shift) struct Selection<'a, I> {
    pub first: I,
    fallback: Option<I>,
    roles: Vec<(Role<'a>, I)>,
}

impl<'a, I: Copy> Selection<'a, I> {
    pub fn single(first: I) -> Self {
        Self {
            first,
            fallback: Some(first),
            roles: vec![],
        }
    }

    pub fn rank(
        mut options: Vec<(i32, i64, I)>,
        role: impl Fn(I) -> Option<Role<'a>>,
    ) -> Option<Self> {
        options.sort_by_key(|&(rank, score, _)| std::cmp::Reverse((rank, score)));
        let &(priority, _, first) = options.first()?;
        if role(first).is_none() {
            return Some(Self::single(first));
        }
        let mut roles = vec![];
        let mut fallback = None;
        for (rank, _, intent) in options {
            if rank != priority {
                break;
            }
            if let Some(role) = role(intent) {
                roles.push((role, intent));
            } else {
                fallback.get_or_insert(intent);
            }
        }
        Some(Self {
            first,
            fallback,
            roles,
        })
    }
}

/// Resolve reciprocal invitations after all independent choices. Break cycles
/// by the common deadline and step identity. Check physical admission only
/// after consent and before excluding either person from other pairs.
pub(in crate::shift) fn coordinate<I: Copy>(
    proposals: &BTreeMap<WorkerId, Selection<'_, I>>,
    mut admissible: impl FnMut(WorkerId, &str, WorkerId) -> bool,
) -> BTreeMap<WorkerId, I> {
    let mut pairs = vec![];
    for (&operator, selection) in proposals {
        for (role, work) in &selection.roles {
            if let Some(witness) = role.witness
                && let Some(peer) = proposals.get(&witness)
                && let Some((_, help)) = peer
                    .roles
                    .iter()
                    .find(|(r, _)| r.id == role.id && r.witness.is_none())
            {
                pairs.push(((role.due, role.id), operator, witness, *work, *help));
            }
        }
    }
    pairs.sort_by_key(|p| p.0);
    // Admission considers all the operator's panels in preference order.
    pairs.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let mut chosen = BTreeMap::new();
    for ((_, id), operator, witness, work, help) in pairs {
        if !chosen.contains_key(&operator)
            && !chosen.contains_key(&witness)
            && admissible(operator, id, witness)
        {
            chosen.insert(operator, work);
            chosen.insert(witness, help);
        }
    }
    for (&p, selection) in proposals {
        if let Some(intent) = selection.fallback {
            chosen.entry(p).or_insert(intent);
        }
    }
    chosen
}

/// The operator can propose several stations for the same joint step. Only
/// after the witness agrees do we test the pair, in the operator's score order.
/// This list excludes invisible panels, wait intents and other people's scores.
#[derive(Default)]
pub(in crate::shift) struct JointOptions<'a> {
    candidates: Vec<(&'a str, StationId, u64, i64)>,
}

impl<'a> JointOptions<'a> {
    pub fn add(&mut self, id: &'a str, station: StationId, duration: u64, score: i64) {
        self.candidates.push((id, station, duration, score));
    }

    pub fn resolve(
        &mut self,
        world: &World,
        id: &str,
        operator: WorkerId,
        witness: WorkerId,
    ) -> Result<(StationId, u64), ActionBlock> {
        self.resolve_checked(id, operator, witness, |action| world.check_action(action))
    }

    pub fn resolve_checked<E>(
        &mut self,
        id: &str,
        operator: WorkerId,
        witness: WorkerId,
        check: impl Fn(&PhysicalAction) -> Result<(), E>,
    ) -> Result<(StationId, u64), E> {
        self.candidates
            .sort_by_key(|entry| std::cmp::Reverse(entry.3));
        let mut blocked = None;
        for &(step, station_id, duration_ticks, _) in &self.candidates {
            if step != id {
                continue;
            }
            match check(&PhysicalAction::JointCheck {
                operator,
                witness,
                station_id,
                witness_skill: sim_core::SkillMask::NONE,
                duration_ticks,
            }) {
                Ok(()) => return Ok((station_id, duration_ticks)),
                Err(reason) => {
                    blocked.get_or_insert(reason);
                }
            }
        }
        Err(blocked.expect("joint intent has a scored station"))
    }
}

pub(in crate::shift) fn repair(world: &World, obs: &WorkerObservation) -> Option<(StationId, u64)> {
    repair_if(world, obs, |_, _| true)
}

pub(in crate::shift) fn repair_if(
    world: &World,
    obs: &WorkerObservation,
    needed: impl Fn(StationId, u64) -> bool,
) -> Option<(StationId, u64)> {
    obs.stations.iter().find_map(|panel| {
        let generation = panel.service_generation?;
        if !panel.fault
            || panel.under_repair
            || panel.occupied_by_worker.is_some()
            || !panel.interaction_spots.contains(&obs.worker.pos)
            || !needed(panel.station_id, generation)
        {
            return None;
        }
        world
            .check_action(&PhysicalAction::Maintain {
                operator: obs.worker.id,
                station_id: panel.station_id,
                generation,
            })
            .ok()?;
        Some((panel.station_id, generation))
    })
}
