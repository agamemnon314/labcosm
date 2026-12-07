use super::*;
use crate::tasks::{TaskBlockingReason, TaskStatus};

impl World {
    pub fn discover_tasks(&self) -> Vec<TaskView> {
        let mut tasks = Vec::new();
        for order in self
            .orders
            .values()
            .filter(|order| matches!(order.status, OrderStatus::Active))
        {
            let Some(stage) = self
                .scenario
                .recipes
                .iter()
                .find(|recipe| recipe.id == order.recipe_id)
                .and_then(|recipe| recipe.stages.get(order.current_stage_index))
            else {
                continue;
            };
            tasks.push(TaskView {
                id: TaskId::AdvanceOrder {
                    order_id: order.id,
                    stage_index: order.current_stage_index,
                },
                label_zh: format!(
                    "{} · 第 {} 步 · {}",
                    order.order_code,
                    order.current_stage_index + 1,
                    stage.category.label_zh()
                ),
                category: stage.category,
                priority: Some(order.priority),
                status: TaskStatus::Available,
                station_ids: self
                    .stations
                    .values()
                    .filter(|station| station.kind == stage.station_kind)
                    .map(|station| station.id.clone())
                    .collect(),
                available_station_ids: Vec::new(),
                claimed_by: None,
                directed_to: None,
                blocking_reasons: Vec::new(),
            });
        }
        for station in self.stations.values().filter(|station| {
            station.kind.is_processing()
                && !matches!(station.cleanliness, StationCleanliness::Clean)
        }) {
            tasks.push(TaskView {
                id: self.cleaning_task_id(&station.id),
                label_zh: format!("清洁 {}", station.name_zh),
                category: WorkCategory::Cleaning,
                priority: None,
                status: TaskStatus::Available,
                station_ids: vec![station.id.clone()],
                available_station_ids: Vec::new(),
                claimed_by: None,
                directed_to: None,
                blocking_reasons: Vec::new(),
            });
        }
        let candidates = self.ready_work_candidates();
        let mut distances = BTreeMap::new();
        for task in &mut tasks {
            let Some((status, claimed_by)) = self.live_task_state(&task.id) else {
                continue;
            };
            task.status = status;
            task.claimed_by = claimed_by;
            let directive = self.work_queues.iter().find_map(|(id, queue)| {
                queue.iter().find(|d| d.task_id == task.id).map(|d| (id, d))
            });
            task.directed_to = directive.map(|(worker_id, _)| worker_id.clone());
            let pinned_station =
                directive.and_then(|(_, directive)| directive.target_station_id.as_ref());
            if matches!(status, TaskStatus::Claimed | TaskStatus::Running) {
                if self.operations.values().any(|operation| {
                    operation.paused_by_fault
                        && match &task.id {
                            TaskId::AdvanceOrder {
                                order_id,
                                stage_index,
                            } => {
                                operation.order_id == Some(*order_id)
                                    && operation.stage_index == Some(*stage_index)
                            }
                            TaskId::CleanStation { station_id, .. } => {
                                operation.kind == OperationKind::Cleaning
                                    && operation.station_id.as_ref() == Some(station_id)
                            }
                        }
                }) {
                    task.blocking_reasons
                        .push(TaskBlockingReason::StationFaulted);
                }
                continue;
            }
            let mut blockers = BTreeSet::new();
            match &task.id {
                TaskId::AdvanceOrder {
                    order_id,
                    stage_index,
                } => {
                    let order = &self.orders[order_id];
                    let stage = &self
                        .scenario
                        .recipes
                        .iter()
                        .find(|recipe| recipe.id == order.recipe_id)
                        .unwrap()
                        .stages[*stage_index];
                    if stage.consumables.iter().any(|(id, quantity)| {
                        self.materials
                            .get(id)
                            .is_none_or(|material| material.reservable() < *quantity)
                    }) {
                        blockers.insert(TaskBlockingReason::MissingMaterial);
                    }
                    let sample_available = self.samples.get(&order.sample_id).is_some_and(|sample| {
                        !self.reservations.sample_tokens.contains_key(&sample.id) && match &sample.location {
                            SampleLocation::Stored { .. } => true,
                            SampleLocation::OnStation { station_id } => self.stations.get(station_id).is_some_and(|station| matches!(station.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == sample.id)),
                            SampleLocation::Carried { .. } | SampleLocation::Archived { .. } => false,
                        }
                    });
                    if !sample_available {
                        blockers.insert(TaskBlockingReason::SampleUnavailable);
                    }
                    let active: Vec<_> = task
                        .station_ids
                        .iter()
                        .filter_map(|id| self.stations.get(id))
                        .filter(|station| {
                            station.availability == StationAvailability::Active
                                && pinned_station.is_none_or(|id| *id == station.id)
                        })
                        .collect();
                    if active.is_empty() {
                        blockers.insert(TaskBlockingReason::NoActiveStation);
                    }
                    let mut station_blockers = BTreeSet::new();
                    for station in active {
                        let ready = if station.fault.is_some() {
                            station_blockers.insert(TaskBlockingReason::StationFaulted);
                            false
                        } else if self.reservations.station_tokens.contains_key(&station.id)
                            || (station.kind == StationKind::Archive
                                && station.archived_samples.len()
                                    >= station.archive_capacity.unwrap_or(0) as usize)
                            || !matches!(station.slot, ProcessSlot::Empty)
                        {
                            station_blockers.insert(TaskBlockingReason::StationBusy);
                            false
                        } else if station.kind != StationKind::Archive
                            && !matches!(station.cleanliness, StationCleanliness::Clean)
                        {
                            station_blockers.insert(TaskBlockingReason::StationDirty);
                            false
                        } else {
                            true
                        };
                        if ready {
                            task.available_station_ids.push(station.id.clone());
                        }
                    }
                    if task.available_station_ids.is_empty() {
                        blockers.extend(station_blockers);
                    }
                }
                TaskId::CleanStation { station_id, .. } => {
                    let station = &self.stations[station_id];
                    if station.fault.is_some() {
                        blockers.insert(TaskBlockingReason::StationFaulted);
                    } else if !matches!(station.slot, ProcessSlot::Empty)
                        || self.reservations.station_tokens.contains_key(station_id)
                    {
                        blockers.insert(TaskBlockingReason::StationBusy);
                    } else {
                        task.available_station_ids.push(station_id.clone());
                    }
                    if !self.tools.values().any(|tool| {
                        tool.accepting_reservations
                            && matches!(tool.state, SharedToolState::Docked { .. })
                            && !self.reservations.tool_tokens.contains_key(&tool.id)
                    }) {
                        blockers.insert(TaskBlockingReason::CleaningToolUnavailable);
                    }
                }
            }
            let eligible_workers: Vec<_> = self
                .workers
                .values()
                .filter(|worker| {
                    task.directed_to.as_ref().is_none_or(|id| *id == worker.id)
                        && self
                            .pending_directive(&worker.id)
                            .is_none_or(|directive| directive.task_id == task.id)
                        && worker.preferences.get(&task.category).copied().unwrap_or(0) > 0
                        && self.worker_ready_for_work(&worker.id, self.now_ms)
                })
                .map(|worker| worker.id.clone())
                .collect();
            if eligible_workers.is_empty() {
                blockers.insert(if task.directed_to.is_some() {
                    TaskBlockingReason::AwaitingDirectiveWorker
                } else {
                    TaskBlockingReason::NoAvailableWorker
                });
            } else {
                let task_candidates: Vec<_> = candidates
                    .iter()
                    .filter(|candidate| {
                        self.candidate_task_id(candidate) == task.id
                            && pinned_station.is_none_or(|pinned| match candidate {
                                CandidateWork::AdvanceOrder {
                                    target_station_id, ..
                                } => pinned == target_station_id,
                                CandidateWork::CleanStation { station_id, .. } => {
                                    pinned == station_id
                                }
                            })
                    })
                    .cloned()
                    .collect();
                if !task_candidates.is_empty()
                    && self
                        .scored_proposals(
                            &eligible_workers,
                            &task_candidates,
                            false,
                            &mut distances,
                        )
                        .is_empty()
                {
                    blockers.insert(TaskBlockingReason::Unreachable);
                }
            }
            task.blocking_reasons = blockers.into_iter().collect();
            task.status = if task.blocking_reasons.is_empty() {
                TaskStatus::Available
            } else {
                TaskStatus::Blocked
            };
        }
        tasks.sort_by(|a, b| a.id.cmp(&b.id));
        tasks
    }

    pub(super) fn cleaning_task_id(&self, station_id: &StationId) -> TaskId {
        TaskId::CleanStation {
            station_id: station_id.clone(),
            cycle: self.stations[station_id].cleaning_cycle,
        }
    }

    pub(super) fn candidate_task_id(&self, candidate: &CandidateWork) -> TaskId {
        match candidate {
            CandidateWork::AdvanceOrder {
                order_id,
                stage_index,
                ..
            } => TaskId::AdvanceOrder {
                order_id: *order_id,
                stage_index: *stage_index,
            },
            CandidateWork::CleanStation { station_id, .. } => self.cleaning_task_id(station_id),
        }
    }

    pub(super) fn live_task_state(
        &self,
        task_id: &TaskId,
    ) -> Option<(TaskStatus, Option<WorkerId>)> {
        match task_id {
            TaskId::AdvanceOrder {
                order_id,
                stage_index,
            } => {
                let order = self.orders.get(order_id)?;
                if !matches!(order.status, OrderStatus::Active)
                    || order.current_stage_index != *stage_index
                    || self
                        .scenario
                        .recipes
                        .iter()
                        .find(|r| r.id == order.recipe_id)?
                        .stages
                        .get(*stage_index)
                        .is_none()
                {
                    return None;
                }
                if let Some(operation) = self.operations.values().find(|operation| {
                    operation.order_id == Some(*order_id)
                        && operation.stage_index == Some(*stage_index)
                }) {
                    return Some((TaskStatus::Running, operation.worker_id.clone()));
                }
                if let Some(assignment) = self.assignments.values().find(|assignment| {
                    matches!(&assignment.kind, WorkRequestKind::AdvanceSampleStage { order_id: oid, stage_index: si, .. }
                        if oid == order_id && si == stage_index)
                }) {
                    return Some((TaskStatus::Claimed, Some(assignment.worker_id.clone())));
                }
                Some((TaskStatus::Available, None))
            }
            TaskId::CleanStation { station_id, .. } => {
                let station = self.stations.get(station_id)?;
                if !station.kind.is_processing()
                    || matches!(station.cleanliness, StationCleanliness::Clean)
                    || self.cleaning_task_id(station_id) != *task_id
                {
                    return None;
                }
                if let Some(assignment) = self.assignments.values().find(|assignment| {
                    matches!(&assignment.kind, WorkRequestKind::CleanStation { station_id: sid, .. } if sid == station_id)
                }) {
                    let status = if matches!(station.cleanliness,
                        StationCleanliness::CleaningInProgress { .. } | StationCleanliness::WaitingToolReturn { .. }) {
                        TaskStatus::Running
                    } else {
                        TaskStatus::Claimed
                    };
                    return Some((status, Some(assignment.worker_id.clone())));
                }
                Some((TaskStatus::Available, None))
            }
        }
    }

    pub(super) fn task_category(&self, task_id: &TaskId) -> Option<WorkCategory> {
        match task_id {
            TaskId::CleanStation { .. } => Some(WorkCategory::Cleaning),
            TaskId::AdvanceOrder {
                order_id,
                stage_index,
            } => {
                let order = self.orders.get(order_id)?;
                self.scenario
                    .recipes
                    .iter()
                    .find(|r| r.id == order.recipe_id)?
                    .stages
                    .get(*stage_index)
                    .map(|s| s.category)
            }
        }
    }

    pub(super) fn task_station_matches(&self, task_id: &TaskId, station_id: &StationId) -> bool {
        match task_id {
            TaskId::CleanStation {
                station_id: required,
                ..
            } => required == station_id,
            TaskId::AdvanceOrder {
                order_id,
                stage_index,
            } => {
                let Some(order) = self.orders.get(order_id) else {
                    return false;
                };
                let stage = self
                    .scenario
                    .recipes
                    .iter()
                    .find(|r| r.id == order.recipe_id)
                    .and_then(|r| r.stages.get(*stage_index));
                stage.is_some_and(|stage| {
                    self.stations
                        .get(station_id)
                        .is_some_and(|station| station.kind == stage.station_kind)
                })
            }
        }
    }
}
