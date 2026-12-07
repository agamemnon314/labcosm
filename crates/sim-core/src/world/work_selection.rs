use super::*;
use crate::dispatch::{
    AutonomousWorkerPolicy, GreedyDispatchPolicy, RETURN_TO_WORK_WINDOW_MS, ScoredWorkProposal,
    WorkProposal,
};
use crate::tasks::{TaskBlockingReason, TaskStatus};

impl World {
    /// Discover live work without changing IDs, reservations, events or needs.
    /// Blocked tasks remain on this board; assignments and automatic operations
    /// retain the same identity until their current stage/cleaning episode ends.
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
            let directive = self
                .work_directives
                .iter()
                .find(|(_, directive)| directive.task_id == task.id);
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
                            .work_directives
                            .get(&worker.id)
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ClaimRejection {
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
enum ClaimOutcome {
    Claimed(AssignmentId),
    Rejected(ClaimRejection),
}

impl World {
    pub(super) fn handle_set_work_selection_mode(
        &mut self,
        mode: WorkSelectionMode,
        source_ref: &str,
    ) -> (bool, String, String, bool) {
        self.work_selection_mode = mode;
        self.push_audit(
            AuditEventKind::WorkSelectionChanged,
            "player",
            Vec::new(),
            source_ref,
            format!(
                "默认接活方式改为「{}」，已领取工作继续执行",
                mode.label_zh()
            ),
        );
        (
            true,
            "OK".to_string(),
            format!("默认接活方式：{}", mode.label_zh()),
            true,
        )
    }

    pub(super) fn handle_set_worker_work_mode(
        &mut self,
        worker_id: &WorkerId,
        mode: Option<WorkSelectionMode>,
        source_ref: &str,
    ) -> (bool, String, String, bool) {
        if !self.workers.contains_key(worker_id) {
            return (
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            );
        }
        if let Some(mode) = mode {
            self.worker_work_modes.insert(worker_id.clone(), mode);
        } else {
            self.worker_work_modes.remove(worker_id);
        }
        let detail = mode.map(|mode| mode.label_zh()).unwrap_or("跟随默认");
        self.push_audit(
            AuditEventKind::WorkSelectionChanged,
            "player",
            vec![worker_id.to_string()],
            source_ref,
            format!("{worker_id} 接活方式改为「{detail}」，已领取工作继续执行"),
        );
        (
            true,
            "OK".to_string(),
            format!("{worker_id} 接活方式：{detail}"),
            true,
        )
    }

    pub(super) fn handle_assign_task(
        &mut self,
        worker_id: &WorkerId,
        task_id: TaskId,
        target_station_id: Option<StationId>,
        source_ref: &str,
    ) -> (bool, String, String, bool) {
        let Some(worker) = self.workers.get(worker_id) else {
            return (
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            );
        };
        let Some((status, _)) = self.live_task_state(&task_id) else {
            return (
                false,
                "STALE_TASK".to_string(),
                "任务已结束或任务代次不匹配，请刷新任务板".to_string(),
                false,
            );
        };
        if matches!(status, TaskStatus::Claimed | TaskStatus::Running) {
            return (
                false,
                "TASK_ALREADY_CLAIMED".to_string(),
                "该任务已被领取或正在运行".to_string(),
                false,
            );
        }
        if self
            .work_directives
            .iter()
            .any(|(id, directive)| *id != *worker_id && directive.task_id == task_id)
        {
            return (
                false,
                "TASK_ALREADY_DIRECTED".to_string(),
                "该任务已指派给另一名人员".to_string(),
                false,
            );
        }
        let Some(category) = self.task_category(&task_id) else {
            return (
                false,
                "STALE_TASK".to_string(),
                "任务已不再有效".to_string(),
                false,
            );
        };
        if worker.preferences.get(&category).copied().unwrap_or(0) == 0 {
            return (
                false,
                "WORK_CATEGORY_DISABLED".to_string(),
                format!("{worker_id} 未启用「{}」工作", category.label_zh()),
                false,
            );
        }
        if let Some(station_id) = &target_station_id {
            if !self.stations.contains_key(station_id) {
                return (
                    false,
                    "UNKNOWN_STATION".to_string(),
                    format!("未知设备 {station_id}"),
                    false,
                );
            }
            if !self.task_station_matches(&task_id, station_id) {
                return (
                    false,
                    "TASK_STATION_MISMATCH".to_string(),
                    "指定设备不匹配任务工序".to_string(),
                    false,
                );
            }
        }
        // A directive is intent only. Busy/absent workers and blocked resources
        // are accepted, then re-evaluated at ordinary decision boundaries.
        self.work_directives.insert(
            worker_id.clone(),
            WorkDirective {
                task_id,
                target_station_id,
                issued_at_ms: self.now_ms,
            },
        );
        self.push_audit(
            AuditEventKind::WorkerDirectiveChanged,
            "player",
            vec![worker_id.to_string()],
            source_ref,
            format!("为 {worker_id} 指定下一项工作；等待人员与资源条件满足后领取"),
        );
        (
            true,
            "OK".to_string(),
            format!("已为 {worker_id} 设置下一项工作"),
            true,
        )
    }

    pub(super) fn handle_clear_worker_directive(
        &mut self,
        worker_id: &WorkerId,
        source_ref: &str,
    ) -> (bool, String, String, bool) {
        if !self.workers.contains_key(worker_id) {
            return (
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            );
        }
        if self.work_directives.remove(worker_id).is_none() {
            return (
                false,
                "NO_PENDING_DIRECTIVE".to_string(),
                "该人员没有待执行指令；已领取任务需继续完成".to_string(),
                false,
            );
        }
        self.push_audit(
            AuditEventKind::WorkerDirectiveChanged,
            "player",
            vec![worker_id.to_string()],
            source_ref,
            format!("撤销 {worker_id} 的待执行工作指令"),
        );
        (true, "OK".to_string(), "已撤销待执行指令".to_string(), true)
    }

    pub(super) fn handle_request_worker_return(
        &mut self,
        worker_id: &WorkerId,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let Some(worker) = self.workers.get(worker_id) else {
            return Ok((
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            ));
        };
        let Some(assignment_id) = worker.assignment_id else {
            return Ok((
                false,
                "NOT_SLACKING".to_string(),
                "该人员当前没有可中断的摸鱼活动".to_string(),
                false,
            ));
        };
        if !self.assignments.get(&assignment_id).is_some_and(|assignment| {
            matches!(assignment.kind, WorkRequestKind::Personal { activity, .. } if activity.is_slack())
        }) {
            return Ok((false, "NOT_SLACKING".to_string(), "当前活动需要继续完成，返岗请求只中断摸鱼".to_string(), false));
        }
        let until = match self.now_ms.checked_add_ms(RETURN_TO_WORK_WINDOW_MS) {
            Ok(until) => until,
            Err(message) => return Ok((false, "TIME_LIMIT".to_string(), message, false)),
        };
        self.flush_all_colony_needs(self.now_ms);
        // Close the old activity's metrics before removing its operation. No
        // completion effect is applied: food/rest/joy/bladder stay unchanged.
        self.workers.get_mut(worker_id).unwrap().flush_metrics(
            &self.assignments,
            &self.operations,
            self.now_ms,
        );
        let assignment = self.assignments.remove(&assignment_id).unwrap();
        if let AssignmentStep::PerformingPersonal {
            operation_id,
            station_id,
            ..
        } = assignment.step
        {
            self.operations.remove(&operation_id);
            if let Some(station_id) = station_id
                && let Some(station) = self.stations.get_mut(&station_id)
            {
                station.facility_occupants.remove(worker_id);
            }
        }
        self.reservations
            .release(
                assignment.worker_token,
                &ReservationOwner::Assignment { id: assignment_id },
                &mut self.materials,
            )
            .map_err(|message| SimError::InvariantViolation { message })?;
        let worker = self.workers.get_mut(worker_id).unwrap();
        worker.assignment_id = None;
        worker.motion = None;
        self.return_to_work_until.insert(worker_id.clone(), until);
        self.push_event(
            until,
            EventPhase::WorldChange,
            EventPayload::ReturnToWorkExpired {
                worker_id: worker_id.clone(),
                until_ms: until,
            },
        );
        self.push_audit(
            AuditEventKind::WorkerReturnRequested,
            "player",
            vec![worker_id.to_string()],
            source_ref,
            format!("请求 {worker_id} 返岗；短暂推迟摸鱼，身体需要和排班仍优先"),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("已请求 {worker_id} 返岗"),
            true,
        ))
    }

    pub(super) fn prune_work_intents(&mut self, now: SimTime) {
        let obsolete: Vec<_> = self
            .work_directives
            .iter()
            .filter(|(worker_id, directive)| {
                let category = self.task_category(&directive.task_id);
                !self.workers.get(*worker_id).is_some_and(|worker| {
                    category.is_some_and(|category| {
                        worker.preferences.get(&category).copied().unwrap_or(0) > 0
                    })
                }) || !self
                    .live_task_state(&directive.task_id)
                    .is_some_and(|(status, _)| {
                        !matches!(status, TaskStatus::Claimed | TaskStatus::Running)
                    })
                    || directive.target_station_id.as_ref().is_some_and(|id| {
                        !self.stations.contains_key(id)
                            || !self.task_station_matches(&directive.task_id, id)
                    })
            })
            .map(|(worker_id, _)| worker_id.clone())
            .collect();
        for worker_id in obsolete {
            self.work_directives.remove(&worker_id);
        }
        self.worker_work_modes
            .retain(|id, _| self.workers.contains_key(id));
        self.return_to_work_until
            .retain(|id, until| self.workers.contains_key(id) && *until > now);
        if self
            .autonomy_cursor
            .as_ref()
            .is_some_and(|id| !self.workers.contains_key(id))
        {
            self.autonomy_cursor = None;
        }
    }

    pub(super) fn validate_work_intents(&self) -> Result<(), SimError> {
        let err = |message: String| SimError::InvariantViolation { message };
        if self
            .worker_work_modes
            .keys()
            .any(|id| !self.workers.contains_key(id))
        {
            return Err(err("worker mode references unknown worker".to_string()));
        }
        if self
            .autonomy_cursor
            .as_ref()
            .is_some_and(|id| !self.workers.contains_key(id))
        {
            return Err(err("autonomy cursor references unknown worker".to_string()));
        }
        let mut directed_tasks = BTreeSet::new();
        for (worker_id, directive) in &self.work_directives {
            let Some(worker) = self.workers.get(worker_id) else {
                return Err(err(format!(
                    "directive references unknown worker {worker_id}"
                )));
            };
            if directive.issued_at_ms > self.now_ms || !directed_tasks.insert(&directive.task_id) {
                return Err(err(
                    "directive has future issue time or duplicate task ownership".to_string(),
                ));
            }
            if !self
                .live_task_state(&directive.task_id)
                .is_some_and(|(status, _)| {
                    !matches!(status, TaskStatus::Claimed | TaskStatus::Running)
                })
            {
                return Err(err(
                    "directive references obsolete or already claimed task".to_string()
                ));
            }
            if !self
                .task_category(&directive.task_id)
                .is_some_and(|category| worker.preferences.get(&category).copied().unwrap_or(0) > 0)
            {
                return Err(err(
                    "directive references disabled worker category".to_string()
                ));
            }
            if directive.target_station_id.as_ref().is_some_and(|id| {
                !self.stations.contains_key(id)
                    || !self.task_station_matches(&directive.task_id, id)
            }) {
                return Err(err(
                    "directive references incompatible or unknown target station".to_string(),
                ));
            }
        }
        let events = self.event_queue.to_sorted_vec();
        for (worker_id, until) in &self.return_to_work_until {
            if !self.workers.contains_key(worker_id) || *until <= self.now_ms || !events.iter().any(|event| {
                event.time_ms == *until && matches!(&event.payload, EventPayload::ReturnToWorkExpired { worker_id: id, until_ms } if id == worker_id && until_ms == until)
            }) {
                return Err(err(format!("return intent for {worker_id} is expired, orphaned or lacks expiry wakeup")));
            }
        }
        Ok(())
    }
}

impl World {
    pub fn effective_work_selection_mode(&self, worker_id: &WorkerId) -> WorkSelectionMode {
        self.worker_work_modes
            .get(worker_id)
            .copied()
            .unwrap_or(self.work_selection_mode)
    }

    fn cleaning_request_count(&self, station_id: &StationId) -> u64 {
        self.work_requests.values().filter(|request| {
            matches!(&request.kind, WorkRequestKind::CleanStation { station_id: sid, .. } if sid == station_id)
        }).count() as u64
    }

    fn cleaning_task_id(&self, station_id: &StationId) -> TaskId {
        let committed = self.assignments.values().any(|assignment| {
            matches!(&assignment.kind, WorkRequestKind::CleanStation { station_id: sid, .. } if sid == station_id)
        });
        // WorkRequests are append-only history. A dirty unclaimed station names
        // the next request; the committed episode keeps that same generation.
        TaskId::CleanStation {
            station_id: station_id.clone(),
            cycle: self.cleaning_request_count(station_id) + u64::from(!committed),
        }
    }

    fn candidate_task_id(&self, candidate: &CandidateWork) -> TaskId {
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

    fn live_task_state(&self, task_id: &TaskId) -> Option<(TaskStatus, Option<WorkerId>)> {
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

    fn task_category(&self, task_id: &TaskId) -> Option<WorkCategory> {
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

    fn task_station_matches(&self, task_id: &TaskId, station_id: &StationId) -> bool {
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

    /// Evaluating needs is read-only here; dispatch flushes the same accumulators
    /// before committing. Observation between events must see current needs too.
    fn work_think_options(&self, worker_id: &WorkerId, now: SimTime) -> Vec<(u16, ThinkOption)> {
        let Some(worker) = self.workers.get(worker_id) else {
            return Vec::new();
        };
        let (Some(colony), Some(day_cycle)) = (&worker.colony, &self.scenario.day_cycle) else {
            return if worker.active {
                vec![(9_000, ThinkOption::LabWork)]
            } else {
                Vec::new()
            };
        };
        let mut colony = colony.clone();
        let (_, hour, _, _, _) = calendar_at(now, day_cycle);
        let time_assignment = colony
            .schedule
            .get(hour as usize)
            .copied()
            .unwrap_or(TimeAssignment::Work);
        let heavy = worker
            .assignment_id
            .and_then(|id| self.assignments.get(&id))
            .is_some_and(|assignment| {
                matches!(
                    assignment.step,
                    AssignmentStep::PerformingManualStage { .. }
                        | AssignmentStep::PerformingClean { .. }
                )
            });
        let offsite = colony.attendance == AttendanceState::OffSite;
        colony.flush_needs(
            now,
            day_cycle.ms_per_game_hour,
            heavy,
            offsite,
            time_assignment,
        );
        let mut options = evaluate_think_options(worker, &colony, now, day_cycle);
        if self
            .return_to_work_until
            .get(worker_id)
            .is_some_and(|until| *until > now)
        {
            options.retain(|(_, option)| !matches!(option, ThinkOption::Personal(activity) if activity.is_slack()));
        }
        options
    }

    fn worker_ready_for_work(&self, worker_id: &WorkerId, now: SimTime) -> bool {
        let Some(worker) = self.workers.get(worker_id) else {
            return false;
        };
        if !worker.active
            || worker.assignment_id.is_some()
            || self.reservations.worker_tokens.contains_key(worker_id)
            || worker
                .colony
                .as_ref()
                .is_some_and(|c| c.attendance != AttendanceState::OnDuty)
        {
            return false;
        }
        let options = self.work_think_options(worker_id, now);
        // Legacy replay compatibility: the original greedy dispatcher tried
        // personal facilities first, then allowed work if none could serve the
        // need. Opt-in autonomy and explicit instructions keep urgent needs as
        // a hard boundary, even when a facility is temporarily unavailable.
        let legacy_need_fallback = self.effective_work_selection_mode(worker_id)
            == WorkSelectionMode::Greedy
            && !self.work_directives.contains_key(worker_id)
            && !self
                .return_to_work_until
                .get(worker_id)
                .is_some_and(|until| *until > now);
        options
            .iter()
            .any(|(_, option)| *option == ThinkOption::LabWork)
            && (legacy_need_fallback
                || !options.iter().any(|(priority, option)| {
                    *priority >= 9_400 && *option != ThinkOption::LabWork
                }))
    }

    fn scored_proposals(
        &self,
        worker_ids: &[WorkerId],
        candidates: &[CandidateWork],
        boost_dirty_cleaning: bool,
        dist_tables: &mut BTreeMap<GridPos, Vec<u32>>,
    ) -> Vec<ScoredWorkProposal> {
        let mut proposals = Vec::new();
        for worker_id in worker_ids {
            for candidate in candidates {
                let task_id = self.candidate_task_id(candidate);
                if self
                    .work_directives
                    .iter()
                    .any(|(id, directive)| directive.task_id == task_id && id != worker_id)
                {
                    continue;
                }
                if let Some(directive) = self.work_directives.get(worker_id)
                    && (directive.task_id != task_id
                        || directive.target_station_id.as_ref().is_some_and(|station| {
                            match candidate {
                                CandidateWork::AdvanceOrder {
                                    target_station_id, ..
                                } => station != target_station_id,
                                CandidateWork::CleanStation { station_id, .. } => {
                                    station != station_id
                                }
                            }
                        }))
                {
                    continue;
                }
                if let Some(proposal) = self.score_work_candidate(
                    worker_id,
                    candidate,
                    boost_dirty_cleaning,
                    dist_tables,
                ) {
                    proposals.push(proposal);
                }
            }
        }
        proposals
    }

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
        if self.work_directives.iter().any(|(worker_id, directive)| {
            (directive.task_id == proposal.task_id && *worker_id != proposal.worker_id)
                || (*worker_id == proposal.worker_id
                    && (directive.task_id != proposal.task_id
                        || directive
                            .target_station_id
                            .as_ref()
                            .is_some_and(|id| *id != proposal.target_station_id)))
        }) {
            return Err(ClaimRejection::DirectedElsewhere);
        }
        let candidate = self
            .ready_work_candidates()
            .into_iter()
            .find(|candidate| {
                self.candidate_task_id(candidate) == proposal.task_id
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
    fn claim_and_start(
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

    pub(super) fn dispatch_phase(
        &mut self,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        self.flush_all_colony_needs(now);
        self.prune_work_intents(now);
        let boost_dirty_cleaning = self.evaluate_standing_policies(now, source_ref)?;
        let mut dist_tables = BTreeMap::new();

        // Personal decisions happen at commitment boundaries, including managed
        // workers. Instructions never interrupt an already committed lab task.
        if self.scenario.day_cycle.is_some() {
            let free_ids: Vec<_> = self
                .workers
                .values()
                .filter(|worker| {
                    worker.assignment_id.is_none()
                        && worker.colony.is_some()
                        && !self.reservations.worker_tokens.contains_key(&worker.id)
                })
                .map(|worker| worker.id.clone())
                .collect();
            for worker_id in free_ids {
                for (_, option) in self.work_think_options(&worker_id, now) {
                    let activity = match option {
                        ThinkOption::LabWork => break,
                        ThinkOption::PunchIn => PersonalActivityKind::PunchIn,
                        ThinkOption::PunchOut => PersonalActivityKind::PunchOut,
                        ThinkOption::Personal(activity) => activity,
                    };
                    if self.try_start_personal_option(&worker_id, activity, now, source_ref)? {
                        break;
                    }
                }
            }
        }

        let directed_workers: Vec<_> = self.work_directives.keys().cloned().collect();
        for worker_id in directed_workers {
            if !self.worker_ready_for_work(&worker_id, now) {
                continue;
            }
            let candidates = self.ready_work_candidates();
            let proposals = self.scored_proposals(
                std::slice::from_ref(&worker_id),
                &candidates,
                boost_dirty_cleaning,
                &mut dist_tables,
            );
            if let Some(proposal) =
                AutonomousWorkerPolicy::select_for_worker(&worker_id, &proposals)
            {
                self.claim_and_start(proposal, now, source_ref)?;
            }
        }

        // Each autonomous worker gets one pull opportunity in cursor order.
        // Mixed-mode worlds service these explicit local decisions before the
        // central optimizer fills the remaining resources with greedy workers.
        let autonomous_workers: Vec<_> = self
            .workers
            .keys()
            .filter(|id| {
                self.effective_work_selection_mode(id) == WorkSelectionMode::Autonomous
                    && !self.work_directives.contains_key(*id)
                    && self.worker_ready_for_work(id, now)
            })
            .cloned()
            .collect();
        for worker_id in
            AutonomousWorkerPolicy::worker_order(&autonomous_workers, self.autonomy_cursor.as_ref())
        {
            let candidates = self.ready_work_candidates();
            let proposals = self.scored_proposals(
                std::slice::from_ref(&worker_id),
                &candidates,
                boost_dirty_cleaning,
                &mut dist_tables,
            );
            if let Some(proposal) =
                AutonomousWorkerPolicy::select_for_worker(&worker_id, &proposals)
                && matches!(
                    self.claim_and_start(proposal, now, source_ref)?,
                    ClaimOutcome::Claimed(_)
                )
            {
                self.autonomy_cursor = Some(worker_id);
            }
        }

        loop {
            let workers: Vec<_> = self
                .workers
                .keys()
                .filter(|id| {
                    self.effective_work_selection_mode(id) == WorkSelectionMode::Greedy
                        && !self.work_directives.contains_key(*id)
                        && self.worker_ready_for_work(id, now)
                })
                .cloned()
                .collect();
            if workers.is_empty() {
                break;
            }
            let candidates = self.ready_work_candidates();
            let proposals = self.scored_proposals(
                &workers,
                &candidates,
                boost_dirty_cleaning,
                &mut dist_tables,
            );
            let Some(proposal) = GreedyDispatchPolicy::select(&proposals) else {
                break;
            };
            if !matches!(
                self.claim_and_start(proposal, now, source_ref)?,
                ClaimOutcome::Claimed(_)
            ) {
                break;
            }
        }

        if self.scenario.day_cycle.is_some() {
            let leftover_ids: Vec<_> = self
                .workers
                .values()
                .filter(|worker| {
                    worker.active
                        && worker.assignment_id.is_none()
                        && !self.reservations.worker_tokens.contains_key(&worker.id)
                        && worker
                            .colony
                            .as_ref()
                            .is_some_and(|colony| colony.attendance == AttendanceState::OnDuty)
                })
                .map(|worker| worker.id.clone())
                .collect();
            for worker_id in leftover_ids {
                for (_, option) in self.work_think_options(&worker_id, now) {
                    if let ThinkOption::Personal(activity) = option
                        && self.try_start_personal_option(&worker_id, activity, now, source_ref)?
                    {
                        break;
                    }
                }
            }
        }
        self.refresh_waiting_since(now);
        Ok(())
    }
}

impl World {
    fn ready_work_candidates(&self) -> Vec<CandidateWork> {
        let default_storage = self.default_storage_id();
        let mut candidates: Vec<CandidateWork> = Vec::new();

        // 1. CleanStation candidates
        let docked_tool = self
            .tools
            .values()
            .find(|t| {
                t.accepting_reservations
                    && matches!(t.state, SharedToolState::Docked { .. })
                    && !self.reservations.tool_tokens.contains_key(&t.id)
            })
            .cloned();

        if let Some(tool) = docked_tool {
            for st in self.stations.values() {
                if st.kind.is_processing()
                    && matches!(st.cleanliness, StationCleanliness::Dirty { .. })
                    && matches!(st.slot, ProcessSlot::Empty)
                    && st.fault.is_none()
                    && !self.reservations.station_tokens.contains_key(&st.id)
                {
                    candidates.push(CandidateWork::CleanStation {
                        station_id: st.id.clone(),
                        tool_id: tool.id.clone(),
                        dock_id: tool.dock_station_id.clone(),
                    });
                }
            }
        }

        // 2. AdvanceOrder candidates
        for ord in self.orders.values() {
            if !matches!(ord.status, OrderStatus::Active) {
                continue;
            }
            let sample = &self.samples[&ord.sample_id];
            if self.reservations.sample_tokens.contains_key(&sample.id) {
                continue;
            }
            let source_station_id = match &sample.location {
                SampleLocation::Stored { station_id } => station_id.clone(),
                SampleLocation::OnStation { station_id } => {
                    let st = &self.stations[station_id];
                    if !matches!(st.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == sample.id)
                    {
                        continue;
                    }
                    station_id.clone()
                }
                SampleLocation::Carried { .. } | SampleLocation::Archived { .. } => continue,
            };

            let Some(recipe) = self.scenario.recipes.iter().find(|r| r.id == ord.recipe_id) else {
                continue;
            };
            let Some(stage) = recipe.stages.get(ord.current_stage_index) else {
                continue;
            };

            // Check material availability
            let mut mats_ok = true;
            for (mat_id, &qty) in &stage.consumables {
                if self
                    .materials
                    .get(mat_id)
                    .map(|m| m.reservable() < qty)
                    .unwrap_or(true)
                {
                    mats_ok = false;
                    break;
                }
            }
            if !mats_ok {
                continue;
            }

            for st in self.stations.values() {
                if st.kind != stage.station_kind
                    || st.availability != StationAvailability::Active
                    || st.fault.is_some()
                    || self.reservations.station_tokens.contains_key(&st.id)
                {
                    continue;
                }
                let cap_ok = if st.kind == StationKind::Archive {
                    st.archived_samples.len() < st.archive_capacity.unwrap_or(0) as usize
                } else {
                    matches!(st.slot, ProcessSlot::Empty)
                        && matches!(st.cleanliness, StationCleanliness::Clean)
                };
                if !cap_ok {
                    continue;
                }
                candidates.push(CandidateWork::AdvanceOrder {
                    order_id: ord.id,
                    sample_id: sample.id,
                    stage_index: ord.current_stage_index,
                    category: stage.category,
                    priority: ord.priority,
                    source_station_id: source_station_id.clone(),
                    target_station_id: st.id.clone(),
                    consumables: stage.consumables.clone(),
                    storage_id: if stage.consumables.is_empty() {
                        None
                    } else {
                        default_storage.clone()
                    },
                });
            }
        }

        candidates
    }

    fn commit_work_candidate(
        &mut self,
        worker_id: WorkerId,
        chosen: CandidateWork,
        now: SimTime,
        source_ref: &str,
    ) -> Result<ClaimOutcome, SimError> {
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
                        step: AssignmentStep::WalkToToolDockForCheckout {
                            dock_id: dock_id.clone(),
                            goal: dock_goal,
                        },
                        started_at_ms: now,
                        worker_token: tokens[0],
                        sample_token: None,
                        material_tokens: BTreeMap::new(),
                        station_token: Some(tokens[1]),
                        tool_token: Some(tokens[2]),
                        carried_materials: BTreeMap::new(),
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

                let initial_step = if let Some(sid) = storage_id {
                    let goal = self.stations[&sid].entry_pos;
                    AssignmentStep::WalkToStorageForMaterials {
                        storage_id: sid,
                        goal,
                    }
                } else {
                    let goal = self.stations[&source_station_id].entry_pos;
                    AssignmentStep::WalkToSampleSource {
                        source_station_id: source_station_id.clone(),
                        goal,
                    }
                };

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
                        step: initial_step,
                        started_at_ms: now,
                        worker_token: tokens[0],
                        sample_token: Some(tokens[1]),
                        material_tokens,
                        station_token: Some(tokens[2]),
                        tool_token: None,
                        carried_materials: BTreeMap::new(),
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
        self.work_directives.remove(&worker_id);
        self.return_to_work_until.remove(&worker_id);
        Ok(ClaimOutcome::Claimed(asg_id))
    }
}

impl World {
    fn score_work_candidate(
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
            },
            key,
        })
    }
}
