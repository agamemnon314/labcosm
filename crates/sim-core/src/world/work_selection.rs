use super::*;
use crate::dispatch::WorkProposal;
use crate::tasks::TaskStatus;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ClaimRejection {
    StaleTask,
    AlreadyClaimed,
    WorkerUnavailable,
    CategoryDisabled,
    DirectedElsewhere,
    ResourcesUnavailable,
    Unreachable,
    ReservationRejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ClaimOutcome {
    Claimed(AssignmentId),
    Rejected(ClaimRejection),
}

impl World {
    /// Recheck live eligibility, intent ownership, routes and resources before committing.
    fn validate_work_proposal(
        &self,
        proposal: &WorkProposal,
        now: SimTime,
    ) -> Result<CandidateWork, ClaimRejection> {
        let Some((status, _)) = self.live_task_state(&proposal.task_id) else {
            return Err(ClaimRejection::StaleTask);
        };
        if matches!(status, TaskStatus::Claimed | TaskStatus::Running) {
            return Err(ClaimRejection::AlreadyClaimed);
        }
        if !self.worker_ready_for_work(&proposal.worker_id, now) {
            return Err(ClaimRejection::WorkerUnavailable);
        }
        let category = self
            .task_category(&proposal.task_id)
            .ok_or(ClaimRejection::StaleTask)?;
        if self.workers[&proposal.worker_id]
            .preferences
            .get(&category)
            .copied()
            .unwrap_or(0)
            == 0
        {
            return Err(ClaimRejection::CategoryDisabled);
        }
        if !self.proposal_follows_queue(proposal) {
            return Err(ClaimRejection::DirectedElsewhere);
        }
        let candidate = self
            .ready_work_candidates()
            .into_iter()
            .find(|candidate| {
                self.candidate_task_id(candidate) == proposal.task_id
                    && self.proposal_resources_match(proposal, candidate)
                    && match candidate {
                        CandidateWork::AdvanceOrder {
                            target_station_id, ..
                        } => *target_station_id == proposal.target_station_id,
                        CandidateWork::CleanStation { station_id, .. } => {
                            *station_id == proposal.target_station_id
                        }
                    }
            })
            .ok_or(ClaimRejection::ResourcesUnavailable)?;
        if self
            .score_work_candidate(&proposal.worker_id, &candidate, false, &mut BTreeMap::new())
            .is_none()
        {
            return Err(ClaimRejection::Unreachable);
        }
        Ok(candidate)
    }

    /// The only entrance to lab execution. Policies and directives submit a
    /// proposal; this path rechecks authoritative state before reserving anything.
    pub(super) fn claim_and_start(
        &mut self,
        proposal: WorkProposal,
        now: SimTime,
        source_ref: &str,
    ) -> Result<ClaimOutcome, SimError> {
        let candidate = match self.validate_work_proposal(&proposal, now) {
            Ok(candidate) => candidate,
            Err(reason) => return Ok(ClaimOutcome::Rejected(reason)),
        };
        self.commit_work_candidate(proposal.worker_id, candidate, now, source_ref)
    }
}

impl World {
    fn commit_work_candidate(
        &mut self,
        worker_id: WorkerId,
        chosen: CandidateWork,
        now: SimTime,
        source_ref: &str,
    ) -> Result<ClaimOutcome, SimError> {
        let task_id = self.candidate_task_id(&chosen);
        let target_station_id = match &chosen {
            CandidateWork::AdvanceOrder {
                target_station_id, ..
            } => target_station_id.clone(),
            CandidateWork::CleanStation { station_id, .. } => station_id.clone(),
        };
        let mut requests = vec![ResourceRequest::Worker(worker_id.clone())];
        match &chosen {
            CandidateWork::CleanStation {
                station_id,
                tool_id,
                ..
            } => {
                requests.push(ResourceRequest::StationClean(station_id.clone()));
                requests.push(ResourceRequest::SharedTool(tool_id.clone()));
            }
            CandidateWork::AdvanceOrder {
                sample_id,
                target_station_id,
                consumables,
                ..
            } => {
                requests.push(ResourceRequest::SamplePickup(*sample_id));
                requests.push(ResourceRequest::StationCapacity(target_station_id.clone()));
                for (material_id, quantity) in consumables {
                    requests.push(ResourceRequest::MaterialShelf {
                        material_id: material_id.clone(),
                        qty: *quantity,
                    });
                }
            }
        }
        // Capture metrics under the old reservation state, then atomically try
        // the full resource bundle. Failed claims consume neither IDs nor time.
        let station_metrics = self.stations[&target_station_id].metrics_at(&self.reservations, now);
        let worker_metrics =
            self.workers[&worker_id].metrics_at(&self.assignments, &self.operations, now);
        let mut next_ids = self.id_counters.clone();
        let asg_id = next_ids.alloc_assignment();
        let req_id = next_ids.alloc_work_request();
        let owner = ReservationOwner::Assignment { id: asg_id };
        let tokens = match try_reserve_all(
            owner,
            &requests,
            now,
            &mut next_ids,
            &mut self.reservations,
            &self.workers,
            &self.samples,
            &self.stations,
            &mut self.materials,
            &self.tools,
        ) {
            Ok(tokens) => tokens,
            Err(message) => {
                return Ok(ClaimOutcome::Rejected(ClaimRejection::ReservationRejected(
                    message,
                )));
            }
        };
        self.id_counters = next_ids;
        let station = self.stations.get_mut(&target_station_id).unwrap();
        station.metrics_base = station_metrics;
        station.metrics_last_updated_ms = now;
        let worker = self.workers.get_mut(&worker_id).unwrap();
        worker.metrics_base = worker_metrics;
        worker.metrics_last_updated_ms = now;

        match chosen {
            CandidateWork::CleanStation {
                station_id,
                tool_id,
                dock_id,
            } => {
                let kind = WorkRequestKind::CleanStation {
                    station_id: station_id.clone(),
                    tool_id: tool_id.clone(),
                };
                self.work_requests.insert(
                    req_id,
                    WorkRequest {
                        id: req_id,
                        kind: kind.clone(),
                        created_at_ms: now,
                    },
                );
                let dock_goal = self.stations[&dock_id].entry_pos;
                self.assignments.insert(
                    asg_id,
                    Assignment {
                        id: asg_id,
                        work_request_id: req_id,
                        worker_id: worker_id.clone(),
                        kind,
                        driver: JobDriver::clean(
                            (dock_id.clone(), dock_goal),
                            (station_id.clone(), self.stations[&station_id].entry_pos),
                        ),
                        started_at_ms: now,
                        worker_token: tokens[0],
                        sample_token: None,
                        material_tokens: BTreeMap::new(),
                        station_token: Some(tokens[1]),
                        tool_token: Some(tokens[2]),
                        carried_materials: BTreeMap::new(),
                        facility_token: None,
                    },
                );
                self.workers.get_mut(&worker_id).unwrap().assignment_id = Some(asg_id);
                self.push_audit(
                    AuditEventKind::AssignmentStarted,
                    worker_id.as_str(),
                    vec![
                        asg_id.to_string(),
                        station_id.to_string(),
                        tool_id.to_string(),
                    ],
                    source_ref,
                    format!(
                        "{} 领取清洁 {} 任务（工具 {}）",
                        worker_id, station_id, tool_id
                    ),
                );
                self.advance_assignment_sync(asg_id, now)?;
            }
            CandidateWork::AdvanceOrder {
                order_id,
                sample_id,
                stage_index,
                category,
                source_station_id,
                target_station_id,
                consumables,
                storage_id,
                ..
            } => {
                let mat_list: Vec<(MaterialId, u64)> = consumables.into_iter().collect();
                let mut material_tokens = BTreeMap::new();
                for (idx, (mid, qty)) in mat_list.iter().enumerate() {
                    material_tokens.insert(mid.clone(), (tokens[3 + idx], *qty));
                }

                let driver = JobDriver::advance_stage(
                    storage_id.map(|id| {
                        let pos = self.stations[&id].entry_pos;
                        (id, pos)
                    }),
                    (
                        source_station_id.clone(),
                        self.stations[&source_station_id].entry_pos,
                    ),
                    (
                        target_station_id.clone(),
                        self.stations[&target_station_id].entry_pos,
                    ),
                );

                let kind = WorkRequestKind::AdvanceSampleStage {
                    order_id,
                    sample_id,
                    stage_index,
                    category,
                    target_station_id: target_station_id.clone(),
                };
                self.work_requests.insert(
                    req_id,
                    WorkRequest {
                        id: req_id,
                        kind: kind.clone(),
                        created_at_ms: now,
                    },
                );
                self.assignments.insert(
                    asg_id,
                    Assignment {
                        id: asg_id,
                        work_request_id: req_id,
                        worker_id: worker_id.clone(),
                        kind,
                        driver,
                        started_at_ms: now,
                        worker_token: tokens[0],
                        sample_token: Some(tokens[1]),
                        material_tokens,
                        station_token: Some(tokens[2]),
                        tool_token: None,
                        carried_materials: BTreeMap::new(),
                        facility_token: None,
                    },
                );
                self.workers.get_mut(&worker_id).unwrap().assignment_id = Some(asg_id);
                self.push_audit(
                    AuditEventKind::AssignmentStarted,
                    worker_id.as_str(),
                    vec![
                        asg_id.to_string(),
                        order_id.to_string(),
                        sample_id.to_string(),
                        target_station_id.to_string(),
                    ],
                    source_ref,
                    format!(
                        "{} 领取订单 {}（样品 {} → {}）",
                        worker_id, order_id, sample_id, target_station_id
                    ),
                );
                self.advance_assignment_sync(asg_id, now)?;
            }
        }
        self.consume_queued_task(&worker_id, &task_id);
        self.return_to_work_until.remove(&worker_id);
        Ok(ClaimOutcome::Claimed(asg_id))
    }
}
