//! Per-worker providers. Discovery, eligibility, target scanning and commitment
//! are separate operations; providers never mutate the world or claim resources.
use super::*;
use crate::dispatch::{ScoredWorkProposal, WorkProposal};

type Distances = BTreeMap<GridPos, Vec<u32>>;

trait WorkGiver {
    fn id(&self) -> &'static str;
    fn category(&self) -> WorkCategory;
    fn priority_in_type(&self) -> u16 {
        0
    }
    fn potential_jobs(&self, world: &World) -> Vec<CandidateWork>;
    fn should_skip(&self, world: &World, worker: &WorkerId) -> bool {
        world
            .workers
            .get(worker)
            .is_none_or(|w| w.preferences.get(&self.category()).copied().unwrap_or(0) == 0)
    }
    fn job_on(
        &self,
        world: &World,
        worker: &WorkerId,
        candidate: &CandidateWork,
        boost: bool,
        distances: &mut Distances,
    ) -> Option<ScoredWorkProposal> {
        let result = world.score_work_candidate(worker, candidate, boost, distances)?;
        world
            .proposal_follows_queue(&result.proposal)
            .then_some(result)
    }
}

struct StageWorkGiver(WorkCategory);
impl WorkGiver for StageWorkGiver {
    fn id(&self) -> &'static str {
        match self.0 {
            WorkCategory::BufferPrep => "advance_buffer_prep",
            WorkCategory::Prep => "advance_prep",
            WorkCategory::Centrifuge => "advance_centrifuge",
            WorkCategory::Chromatography => "advance_chromatography",
            WorkCategory::Tff => "advance_tff",
            WorkCategory::Analytics => "advance_analytics",
            WorkCategory::Archive => "archive_sample",
            WorkCategory::Cleaning => "invalid_stage_giver",
        }
    }
    fn category(&self) -> WorkCategory {
        self.0
    }
    fn potential_jobs(&self, world: &World) -> Vec<CandidateWork> {
        let mut result = Vec::new();
        for order in world
            .orders
            .values()
            .filter(|o| matches!(o.status, OrderStatus::Active))
        {
            let Some(stage) = world
                .scenario
                .recipes
                .iter()
                .find(|r| r.id == order.recipe_id)
                .and_then(|r| r.stages.get(order.current_stage_index))
                .filter(|s| s.category == self.0)
            else {
                continue;
            };
            let sample = &world.samples[&order.sample_id];
            if world.reservations.sample_tokens.contains_key(&sample.id) {
                continue;
            }
            let source = match &sample.location {
                SampleLocation::Stored { station_id } => station_id,
                SampleLocation::OnStation { station_id } if world.stations.get(station_id).is_some_and(|s|
                    matches!(s.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == sample.id)) => station_id,
                _ => continue,
            };
            if stage.consumables.iter().any(|(id, qty)| {
                world
                    .materials
                    .get(id)
                    .is_none_or(|m| m.reservable() < *qty)
            }) {
                continue;
            }
            let stores: Vec<_> = if stage.consumables.is_empty() {
                vec![None]
            } else {
                world
                    .stations
                    .values()
                    .filter(|s| {
                        s.kind == StationKind::Storage
                            && s.availability == StationAvailability::Active
                            && s.fault.is_none()
                    })
                    .map(|s| Some(s.id.clone()))
                    .collect()
            };
            for station in world
                .stations
                .values()
                .filter(|s| s.kind == stage.station_kind)
            {
                if station.availability != StationAvailability::Active
                    || station.fault.is_some()
                    || world.reservations.station_tokens.contains_key(&station.id)
                    || !matches!(station.slot, ProcessSlot::Empty)
                    || (station.kind == StationKind::Archive
                        && station.archived_samples.len()
                            >= station.archive_capacity.unwrap_or(0) as usize)
                    || (station.kind != StationKind::Archive
                        && !matches!(station.cleanliness, StationCleanliness::Clean))
                {
                    continue;
                }
                for storage_id in &stores {
                    result.push(CandidateWork::AdvanceOrder {
                        order_id: order.id,
                        sample_id: sample.id,
                        stage_index: order.current_stage_index,
                        category: stage.category,
                        priority: order.priority,
                        source_station_id: source.clone(),
                        target_station_id: station.id.clone(),
                        consumables: stage.consumables.clone(),
                        storage_id: storage_id.clone(),
                    });
                }
            }
        }
        result
    }
}

struct CleaningWorkGiver;
impl WorkGiver for CleaningWorkGiver {
    fn id(&self) -> &'static str {
        "clean_station"
    }
    fn category(&self) -> WorkCategory {
        WorkCategory::Cleaning
    }
    fn potential_jobs(&self, world: &World) -> Vec<CandidateWork> {
        let mut result = Vec::new();
        for station in world.stations.values().filter(|s| {
            s.kind.is_processing()
                && matches!(s.cleanliness, StationCleanliness::Dirty { .. })
                && matches!(s.slot, ProcessSlot::Empty)
                && s.fault.is_none()
                && !world.reservations.station_tokens.contains_key(&s.id)
        }) {
            // Every compatible tool is considered, not just the first ID.
            for tool in world.tools.values().filter(|t| {
                t.accepting_reservations
                    && matches!(t.state, SharedToolState::Docked { .. })
                    && !world.reservations.tool_tokens.contains_key(&t.id)
            }) {
                if !world.stations.get(&tool.dock_station_id).is_some_and(|s| {
                    s.availability == StationAvailability::Active && s.fault.is_none()
                }) {
                    continue;
                }
                result.push(CandidateWork::CleanStation {
                    station_id: station.id.clone(),
                    tool_id: tool.id.clone(),
                    dock_id: tool.dock_station_id.clone(),
                });
            }
        }
        result
    }
}

fn registry() -> Vec<Box<dyn WorkGiver>> {
    use WorkCategory::*;
    let mut givers: Vec<Box<dyn WorkGiver>> = vec![Box::new(CleaningWorkGiver)];
    for category in [
        BufferPrep,
        Prep,
        Centrifuge,
        Chromatography,
        Tff,
        Analytics,
        Archive,
    ] {
        givers.push(Box::new(StageWorkGiver(category)));
    }
    givers
}

impl World {
    /// A pawn walks its enabled WorkGivers in work-priority order. Target rank is
    /// compared within that provider, not against every worker in the colony.
    pub(super) fn work_for_worker(
        &self,
        id: &WorkerId,
        boost: bool,
        distances: &mut Distances,
    ) -> Option<(ScoredWorkProposal, String)> {
        let worker = self.workers.get(id)?;
        let mut givers = registry();
        givers.sort_by_key(|giver| {
            let rank = worker
                .preferences
                .get(&giver.category())
                .copied()
                .unwrap_or(0);
            (
                if boost && giver.category() == WorkCategory::Cleaning && rank > 0 {
                    1
                } else {
                    rank
                },
                std::cmp::Reverse(giver.priority_in_type()),
            )
        });
        for giver in givers {
            if giver.should_skip(self, id) {
                continue;
            }
            let mut jobs: Vec<_> = giver
                .potential_jobs(self)
                .iter()
                .filter_map(|candidate| giver.job_on(self, id, candidate, boost, distances))
                .collect();
            // Stable sort retains provider/tool/storage declaration order for a
            // complete tie; those orderings are deterministic BTree iteration.
            jobs.sort_by(|a, b| a.key.cmp(&b.key));
            if let Some(job) = jobs.into_iter().next() {
                return Some((job, giver.id().into()));
            }
        }
        None
    }

    pub(super) fn ready_work_candidates(&self) -> Vec<CandidateWork> {
        registry()
            .into_iter()
            .flat_map(|giver| giver.potential_jobs(self))
            .collect()
    }

    pub(super) fn scored_proposals(
        &self,
        workers: &[WorkerId],
        candidates: &[CandidateWork],
        boost: bool,
        distances: &mut Distances,
    ) -> Vec<ScoredWorkProposal> {
        workers
            .iter()
            .flat_map(|id| {
                candidates
                    .iter()
                    .filter_map(|candidate| {
                        self.score_work_candidate(id, candidate, boost, distances)
                            .filter(|p| self.proposal_follows_queue(&p.proposal))
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(super) fn proposal_resources_match(
        &self,
        proposal: &WorkProposal,
        candidate: &CandidateWork,
    ) -> bool {
        match candidate {
            CandidateWork::AdvanceOrder { storage_id, .. } => {
                proposal.storage_id == *storage_id && proposal.tool_id.is_none()
            }
            CandidateWork::CleanStation { tool_id, .. } => {
                proposal.tool_id.as_ref() == Some(tool_id) && proposal.storage_id.is_none()
            }
        }
    }
    pub(super) fn score_work_candidate(
        &self,
        wid: &WorkerId,
        cand: &CandidateWork,
        boost_dirty_cleaning: bool,
        dist_tables: &mut BTreeMap<GridPos, Vec<u32>>,
    ) -> Option<ScoredWorkProposal> {
        let worker = self.workers.get(wid)?;
        let (cat, urgency_rank, stage_rev, primary_id, target_st_id, waypoints) = match cand {
            CandidateWork::CleanStation {
                station_id,
                dock_id,
                ..
            } => (
                WorkCategory::Cleaning,
                1u8,
                0u8,
                station_id.to_string(),
                station_id.clone(),
                vec![
                    self.stations[dock_id].entry_pos,
                    self.stations[station_id].entry_pos,
                    self.stations[dock_id].entry_pos,
                ],
            ),
            CandidateWork::AdvanceOrder {
                order_id,
                stage_index,
                category,
                priority,
                source_station_id,
                target_station_id,
                storage_id,
                ..
            } => {
                let mut wps = Vec::with_capacity(3);
                if let Some(sid) = storage_id {
                    wps.push(self.stations[sid].entry_pos);
                }
                wps.push(self.stations[source_station_id].entry_pos);
                wps.push(self.stations[target_station_id].entry_pos);
                (
                    *category,
                    priority.urgency_rank(),
                    u8::MAX.saturating_sub((*stage_index).min(255) as u8),
                    order_id.to_string(),
                    target_station_id.clone(),
                    wps,
                )
            }
        };

        let raw_pref = worker.preferences.get(&cat).copied().unwrap_or(0);
        if raw_pref == 0 {
            return None;
        }
        let pref_rank = if boost_dirty_cleaning && cat == WorkCategory::Cleaning {
            1
        } else {
            raw_pref
        };
        let mut total_tiles = 0u32;
        let mut cur_pos = worker.pos;
        let mut reachable = true;
        for &wp in &waypoints {
            let table = dist_tables
                .entry(cur_pos)
                .or_insert_with(|| self.grid.distances_from(cur_pos));
            let Some(d) = self.grid.lookup_distance(table, wp) else {
                reachable = false;
                break;
            };
            total_tiles = total_tiles.saturating_add(d);
            cur_pos = wp;
        }
        if !reachable {
            return None;
        }
        let key = DispatchKey {
            worker_pref_rank: pref_rank,
            urgency_rank,
            stage_reverse: stage_rev,
            total_route_tiles: total_tiles,
            primary_id,
            worker_id: wid.clone(),
            target_station_id: target_st_id,
        };
        Some(ScoredWorkProposal {
            proposal: WorkProposal {
                worker_id: wid.clone(),
                task_id: self.candidate_task_id(cand),
                target_station_id: key.target_station_id.clone(),
                storage_id: match cand {
                    CandidateWork::AdvanceOrder { storage_id, .. } => storage_id.clone(),
                    _ => None,
                },
                tool_id: match cand {
                    CandidateWork::CleanStation { tool_id, .. } => Some(tool_id.clone()),
                    _ => None,
                },
            },
            key,
        })
    }
}
