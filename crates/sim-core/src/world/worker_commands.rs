//! Manager intent and per-worker queues; no intent reserves a physical object.
use super::*;
use crate::dispatch::{MAX_QUEUED_JOBS, RETURN_TO_WORK_WINDOW_MS};
use crate::tasks::TaskStatus;

impl World {
    pub fn effective_work_selection_mode(&self, id: &WorkerId) -> WorkSelectionMode {
        self.worker_work_modes
            .get(id)
            .copied()
            .unwrap_or(self.work_selection_mode)
    }

    pub(super) fn pending_directive(&self, id: &WorkerId) -> Option<&WorkDirective> {
        self.work_queues.get(id).and_then(|queue| queue.first())
    }

    pub(super) fn directive_owner(&self, task: &TaskId) -> Option<&WorkerId> {
        self.work_queues
            .iter()
            .find(|(_, queue)| queue.iter().any(|d| &d.task_id == task))
            .map(|(id, _)| id)
    }

    pub(super) fn proposal_follows_queue(&self, p: &crate::dispatch::WorkProposal) -> bool {
        if self
            .directive_owner(&p.task_id)
            .is_some_and(|id| id != &p.worker_id)
        {
            return false;
        }
        self.pending_directive(&p.worker_id).is_none_or(|d| {
            d.task_id == p.task_id
                && d.target_station_id
                    .as_ref()
                    .is_none_or(|id| id == &p.target_station_id)
        })
    }

    pub(super) fn consume_queued_task(&mut self, worker: &WorkerId, task: &TaskId) {
        if let Some(queue) = self.work_queues.get_mut(worker) {
            if queue.first().is_some_and(|d| &d.task_id == task) {
                queue.remove(0);
            }
            if queue.is_empty() {
                self.work_queues.remove(worker);
            }
        }
    }

    pub(super) fn handle_set_work_selection_mode(
        &mut self,
        mode: WorkSelectionMode,
        source: &str,
    ) -> (bool, String, String, bool) {
        self.work_selection_mode = mode;
        self.push_audit(
            AuditEventKind::WorkSelectionChanged,
            "player",
            vec![],
            source,
            format!(
                "默认选工方式：{}；已接手工作按安全边界继续",
                mode.label_zh()
            ),
        );
        (true, "OK".into(), mode.label_zh().into(), true)
    }

    pub(super) fn handle_set_worker_work_mode(
        &mut self,
        id: &WorkerId,
        mode: Option<WorkSelectionMode>,
        source: &str,
    ) -> (bool, String, String, bool) {
        if !self.workers.contains_key(id) {
            return reject("UNKNOWN_WORKER", format!("未知人员 {id}"));
        }
        if let Some(mode) = mode {
            self.worker_work_modes.insert(id.clone(), mode);
        } else {
            self.worker_work_modes.remove(id);
        }
        self.push_audit(
            AuditEventKind::WorkSelectionChanged,
            "player",
            vec![id.to_string()],
            source,
            format!(
                "个人选工方式：{}",
                mode.map(|m| m.label_zh()).unwrap_or("跟随默认")
            ),
        );
        (true, "OK".into(), "已更新个人选工方式".into(), true)
    }

    pub(super) fn handle_assign_task(
        &mut self,
        worker_id: &WorkerId,
        task_id: TaskId,
        target_station_id: Option<StationId>,
        source: &str,
    ) -> (bool, String, String, bool) {
        self.handle_queue_task(worker_id, task_id, target_station_id, false, source)
    }

    pub(super) fn handle_queue_task(
        &mut self,
        worker_id: &WorkerId,
        task_id: TaskId,
        target_station_id: Option<StationId>,
        append: bool,
        source: &str,
    ) -> (bool, String, String, bool) {
        let Some(worker) = self.workers.get(worker_id) else {
            return reject("UNKNOWN_WORKER", format!("未知人员 {worker_id}"));
        };
        let Some((status, _)) = self.live_task_state(&task_id) else {
            return reject("STALE_TASK", "任务已结束或代次不匹配");
        };
        if matches!(status, TaskStatus::Claimed | TaskStatus::Running) {
            return reject("TASK_ALREADY_CLAIMED", "任务已被接手");
        }
        if self
            .directive_owner(&task_id)
            .is_some_and(|id| id != worker_id)
        {
            return reject("TASK_ALREADY_DIRECTED", "任务已在另一人的队列中");
        }
        if !self
            .task_category(&task_id)
            .is_some_and(|c| worker.preferences.get(&c).copied().unwrap_or(0) > 0)
        {
            return reject("WORK_CATEGORY_DISABLED", "该人员未启用对应分工");
        }
        if let Some(station) = &target_station_id {
            if !self.stations.contains_key(station) {
                return reject("UNKNOWN_STATION", "未知设备");
            }
            if !self.task_station_matches(&task_id, station) {
                return reject("TASK_STATION_MISMATCH", "设备不匹配该任务");
            }
        }
        if append && let Some(queue) = self.work_queues.get(worker_id) {
            if queue.iter().any(|d| d.task_id == task_id) {
                return reject("TASK_ALREADY_QUEUED", "任务已在该人员的队列中");
            }
            if queue.len() >= MAX_QUEUED_JOBS {
                return reject("QUEUE_FULL", "待执行队列已满");
            }
        }
        let directive = WorkDirective {
            task_id,
            target_station_id,
            issued_at_ms: self.now_ms,
        };
        if append {
            self.work_queues
                .entry(worker_id.clone())
                .or_default()
                .push(directive);
        } else {
            self.work_queues.insert(worker_id.clone(), vec![directive]);
        }
        self.push_audit(
            AuditEventKind::WorkerDirectiveChanged,
            "player",
            vec![worker_id.to_string()],
            source,
            if append {
                "工作已加入队尾；接手前重新校验人员、任务和资源"
            } else {
                "待执行队列已替换；当前工作继续"
            }
            .into(),
        );
        (true, "OK".into(), "已更新待执行队列".into(), true)
    }

    pub(super) fn handle_clear_worker_directive(
        &mut self,
        id: &WorkerId,
        source: &str,
    ) -> (bool, String, String, bool) {
        if !self.workers.contains_key(id) {
            return reject("UNKNOWN_WORKER", "未知人员");
        }
        if self.work_queues.remove(id).is_none() {
            return reject("NO_PENDING_DIRECTIVE", "没有待执行指派");
        }
        self.push_audit(
            AuditEventKind::WorkerDirectiveChanged,
            "player",
            vec![id.to_string()],
            source,
            "已清空待执行队列".into(),
        );
        (true, "OK".into(), "已清空待执行队列".into(), true)
    }

    pub(super) fn handle_interrupt_worker(
        &mut self,
        id: &WorkerId,
        source: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        if !self.workers.contains_key(id) {
            return Ok(reject("UNKNOWN_WORKER", "未知人员"));
        }
        let outcome = self.try_interrupt_job(id, JobCondition::InterruptForced, self.now_ms)?;
        let message = match outcome {
            InterruptOutcome::NoJob => {
                return Ok(reject("NO_CURRENT_JOB", "该人员没有正在执行的工作"));
            }
            InterruptOutcome::Interrupted => "已在安全边界中止当前工作",
            InterruptOutcome::Deferred => {
                self.pending_job_interruptions
                    .insert(id.clone(), JobCondition::InterruptForced);
                "已登记中止请求；先安全完成已发料、样品或工具的当前承诺"
            }
        };
        self.push_audit(
            AuditEventKind::WorkerDirectiveChanged,
            "player",
            vec![id.to_string()],
            source,
            message.into(),
        );
        Ok((
            true,
            if outcome == InterruptOutcome::Deferred {
                "DEFERRED"
            } else {
                "OK"
            }
            .into(),
            message.into(),
            true,
        ))
    }

    pub(super) fn handle_request_worker_return(
        &mut self,
        id: &WorkerId,
        source: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let Some(worker) = self.workers.get(id) else {
            return Ok(reject("UNKNOWN_WORKER", "未知人员"));
        };
        let slacking = worker.assignment_id.and_then(|a| self.assignments.get(&a))
            .is_some_and(|a| matches!(a.kind, WorkRequestKind::Personal { activity, .. } if activity.is_slack()));
        if !slacking {
            return Ok(reject("NOT_SLACKING", "当前没有可结束的休闲活动"));
        }
        let until = self
            .now_ms
            .checked_add_ms(RETURN_TO_WORK_WINDOW_MS)
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.try_interrupt_job(id, JobCondition::InterruptOptional, self.now_ms)?;
        self.return_to_work_until.insert(id.clone(), until);
        self.push_event(
            until,
            EventPhase::WorldChange,
            EventPayload::ReturnToWorkExpired {
                worker_id: id.clone(),
                until_ms: until,
            },
        );
        self.push_audit(
            AuditEventKind::WorkerReturnRequested,
            "player",
            vec![id.to_string()],
            source,
            "请求返岗：保留已发生的休息效果，暂缓新休闲任务，生理需求与下班仍按行为树判断".into(),
        );
        Ok((true, "OK".into(), "已请求返岗".into(), true))
    }

    pub(super) fn prune_work_intents(&mut self, now: SimTime) {
        let retained: BTreeMap<_, _> =
            self.work_queues
                .iter()
                .filter_map(|(id, queue)| {
                    let worker = self.workers.get(id)?;
                    let queue: Vec<_> = queue
                        .iter()
                        .filter(|d| {
                            self.task_category(&d.task_id).is_some_and(|c| {
                                worker.preferences.get(&c).copied().unwrap_or(0) > 0
                            }) && self.live_task_state(&d.task_id).is_some_and(|(s, _)| {
                                !matches!(s, TaskStatus::Claimed | TaskStatus::Running)
                            }) && d.target_station_id.as_ref().is_none_or(|st| {
                                self.stations.contains_key(st)
                                    && self.task_station_matches(&d.task_id, st)
                            })
                        })
                        .cloned()
                        .collect();
                    (!queue.is_empty()).then_some((id.clone(), queue))
                })
                .collect();
        self.work_queues = retained;
        self.worker_work_modes
            .retain(|id, _| self.workers.contains_key(id));
        self.return_to_work_until
            .retain(|id, until| self.workers.contains_key(id) && *until > now);
        self.pending_job_interruptions.retain(|id, _| {
            self.workers
                .get(id)
                .is_some_and(|w| w.assignment_id.is_some())
        });
        if self
            .autonomy_cursor
            .as_ref()
            .is_some_and(|id| !self.workers.contains_key(id))
        {
            self.autonomy_cursor = None;
        }
    }

    pub(super) fn validate_work_intents(&self) -> Result<(), SimError> {
        let err = |message: &str| SimError::InvariantViolation {
            message: message.into(),
        };
        if self
            .worker_work_modes
            .keys()
            .any(|id| !self.workers.contains_key(id))
            || self
                .autonomy_cursor
                .as_ref()
                .is_some_and(|id| !self.workers.contains_key(id))
        {
            return Err(err("work policy references unknown worker"));
        }
        let mut seen = BTreeSet::new();
        for (id, queue) in &self.work_queues {
            let Some(worker) = self.workers.get(id) else {
                return Err(err("queue references unknown worker"));
            };
            if queue.is_empty() || queue.len() > MAX_QUEUED_JOBS {
                return Err(err("invalid queue length"));
            }
            for d in queue {
                if d.issued_at_ms > self.now_ms || !seen.insert(d.task_id.clone()) {
                    return Err(err("future intent or duplicate queued task"));
                }
                if !self
                    .live_task_state(&d.task_id)
                    .is_some_and(|(s, _)| !matches!(s, TaskStatus::Claimed | TaskStatus::Running))
                    || !self
                        .task_category(&d.task_id)
                        .is_some_and(|c| worker.preferences.get(&c).copied().unwrap_or(0) > 0)
                    || d.target_station_id.as_ref().is_some_and(|st| {
                        !self.stations.contains_key(st)
                            || !self.task_station_matches(&d.task_id, st)
                    })
                {
                    return Err(err("queue contains an obsolete or invalid task"));
                }
            }
        }
        for id in self.pending_job_interruptions.keys() {
            if !self
                .workers
                .get(id)
                .is_some_and(|w| w.assignment_id.is_some())
            {
                return Err(err("orphaned pending interruption"));
            }
        }
        let events = self.event_queue.to_sorted_vec();
        for (id, until) in &self.return_to_work_until {
            if !self.workers.contains_key(id) || *until <= self.now_ms || !events.iter().any(|e| e.time_ms == *until
                && matches!(&e.payload, EventPayload::ReturnToWorkExpired { worker_id, until_ms } if worker_id == id && until_ms == until)) {
                return Err(err("return intent lacks a valid future wakeup"));
            }
        }
        Ok(())
    }
}

fn reject(code: &str, message: impl Into<String>) -> (bool, String, String, bool) {
    (false, code.into(), message.into(), false)
}
