//! Host-side admission for both protocols. Only project the acting person's
//! choices. Ranking cannot inspect the world or another person's decisions.
use sim_core::{ActionBlock, PhysicalAction, StationId, WorkerId, WorkerObservation, World};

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
        self.candidates
            .sort_by_key(|entry| std::cmp::Reverse(entry.3));
        let mut blocked = None;
        for &(step, station_id, duration_ticks, _) in &self.candidates {
            if step != id {
                continue;
            }
            match world.check_action(&PhysicalAction::JointCheck {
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
    obs.stations.iter().find_map(|panel| {
        let generation = panel.service_generation?;
        if !panel.fault
            || panel.under_repair
            || panel.occupied_by_worker.is_some()
            || !panel.interaction_spots.contains(&obs.worker.pos)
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
