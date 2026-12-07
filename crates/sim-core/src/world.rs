use crate::ids::{JobDefId, JobId, RequestId, StationId, TaskId, UniqueIdsManager, WorkerId};
use crate::job::{
    JOB_DEF_MANUAL_CHECK, Job, JobCondition, JobDriver, PawnPather, TOIL_GOTO_INTERACTION,
    TOIL_MANUAL_CHECK, Toil, ToilCompleteMode,
};
use crate::reservation::{ReservationManager, StationReservation};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::spatial::find_shortest_path;
use crate::time::{SimTick, TickManager};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

/// Authoritative ownership record pairing a worker and job occupying a station.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationOccupancy {
    pub worker_id: WorkerId,
    pub job_id: JobId,
}

/// Kind of task registered on the world task board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskKind {
    ManualCheck { duration_ticks: u64 },
}

/// Lifecycle state of a task on the world task board (mirrors pending Bill vs active Job split).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress {
        worker_id: WorkerId,
        job_id: JobId,
        started_tick: SimTick,
    },
    Completed {
        worker_id: WorkerId,
        job_id: JobId,
        completed_tick: SimTick,
    },
    Cancelled {
        cancelled_tick: SimTick,
    },
}

/// Authoritative persistent task record independent of any worker's active `Job`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: TaskId,
    pub station_id: StationId,
    pub kind: TaskKind,
    pub assigned_worker: Option<WorkerId>,
    pub auto_claim: bool,
    pub status: TaskStatus,
    pub created_tick: SimTick,
}

/// Pending request from a worker waiting for the station (management intent, NOT reservation ownership).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitRequest {
    pub id: RequestId,
    pub worker_id: WorkerId,
    pub task_id: TaskId,
    pub station_id: StationId,
    pub submitted_tick: SimTick,
}

/// Authoritative runtime state for one worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    pub pather: PawnPather,
    pub cur_job: Option<Job>,
    pub cur_driver: Option<JobDriver>,
}

/// Authoritative runtime state for the station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
}

/// Historical completion record emitted exactly once per finished manual check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRecord {
    pub job_id: JobId,
    pub task_id: Option<TaskId>,
    pub worker_id: WorkerId,
    pub station_id: StationId,
    pub start_tick: SimTick,
    pub completed_tick: SimTick,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
}

/// Historical cancellation record emitted once per cleanly aborted task/job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancellationRecord {
    pub task_id: Option<TaskId>,
    pub job_id: Option<JobId>,
    pub worker_id: Option<WorkerId>,
    pub station_id: StationId,
    pub cancelled_tick: SimTick,
    pub was_moving: bool,
}

/// Traceable simulation log entry recording key lifecycle transitions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimLogEntry {
    pub tick: SimTick,
    pub kind: String,
    pub message: String,
}

/// External commands accepted by [`World::apply_command`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    StartManualCheck {
        worker_id: WorkerId,
        station_id: StationId,
        duration_ticks: Option<u64>,
    },
    EnqueueManualCheck {
        station_id: StationId,
        duration_ticks: Option<u64>,
    },
    EnqueueAssignedManualCheck {
        station_id: StationId,
        assigned_worker: Option<WorkerId>,
        duration_ticks: Option<u64>,
        auto_dispatch: bool,
    },
    RequestTask {
        worker_id: WorkerId,
        task_id: TaskId,
    },
    CancelWaitRequest {
        request_id: RequestId,
    },
    CancelTask {
        task_id: TaskId,
    },
    CancelJob {
        job_id: JobId,
    },
}

/// Structured rejection reasons (world state remains completely untouched on rejection).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RejectReason {
    UnknownWorker {
        worker_id: WorkerId,
    },
    UnknownStation {
        station_id: StationId,
    },
    InvalidDuration {
        duration_ticks: u64,
    },
    UnreachableInteractionPos {
        worker_pos: GridPos,
        interaction_pos: GridPos,
    },
    WorkerBusy {
        worker_id: WorkerId,
        active_job_id: JobId,
    },
    StationOccupied {
        station_id: StationId,
        occupied_by: StationOccupancy,
    },
    UnknownTask {
        task_id: TaskId,
    },
    TaskAlreadyCompleted {
        task_id: TaskId,
    },
    TaskAlreadyCancelled {
        task_id: TaskId,
    },
    TaskNotPending {
        task_id: TaskId,
    },
    TaskAssignedToOtherWorker {
        task_id: TaskId,
        assigned_worker: WorkerId,
    },
    WorkerAlreadyWaiting {
        worker_id: WorkerId,
        existing_request_id: RequestId,
    },
    UnknownRequest {
        request_id: RequestId,
    },
    JobNotActive {
        job_id: JobId,
    },
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWorker { worker_id } => write!(f, "不存在人员 {worker_id}"),
            Self::UnknownStation { station_id } => write!(f, "不存在设备 {station_id}"),
            Self::InvalidDuration { duration_ticks } => {
                write!(f, "非法检查时长 {duration_ticks} tick（必须 >= 1）")
            }
            Self::UnreachableInteractionPos {
                worker_pos,
                interaction_pos,
            } => write!(
                f,
                "操作位 ({},{}) 从人员当前位置 ({},{}) 不可达",
                interaction_pos.x, interaction_pos.y, worker_pos.x, worker_pos.y
            ),
            Self::WorkerBusy {
                worker_id,
                active_job_id,
            } => write!(f, "人员 {worker_id} 正在执行 {active_job_id}，不能重复接单"),
            Self::StationOccupied {
                station_id,
                occupied_by,
            } => write!(
                f,
                "设备 {station_id} 已被 {}/{} 占用",
                occupied_by.worker_id, occupied_by.job_id
            ),
            Self::UnknownTask { task_id } => write!(f, "不存在任务 {task_id}"),
            Self::TaskAlreadyCompleted { task_id } => {
                write!(f, "任务 {task_id} 已完成，不能取消或回滚")
            }
            Self::TaskAlreadyCancelled { task_id } => {
                write!(f, "任务 {task_id} 已取消，不能重复取消")
            }
            Self::TaskNotPending { task_id } => {
                write!(f, "任务 {task_id} 已被他人领取或结束，不能重复申请")
            }
            Self::TaskAssignedToOtherWorker {
                task_id,
                assigned_worker,
            } => write!(f, "任务 {task_id} 已指派给 {assigned_worker}"),
            Self::WorkerAlreadyWaiting {
                worker_id,
                existing_request_id,
            } => write!(f, "人员 {worker_id} 已有挂起等待请求 {existing_request_id}"),
            Self::UnknownRequest { request_id } => write!(f, "不存在等待请求 {request_id}"),
            Self::JobNotActive { job_id } => {
                write!(f, "作业 {job_id} 当前未在执行中，不能取消")
            }
        }
    }
}

/// Result of [`World::apply_command`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CommandOutcome {
    Accepted {
        job_id: JobId,
        start_tick: SimTick,
        expected_end_tick: SimTick,
    },
    TaskEnqueued {
        task_id: TaskId,
        started_job_id: Option<JobId>,
    },
    RequestSubmitted {
        request_id: RequestId,
        granted_job_id: Option<JobId>,
    },
    WaitRequestCancelled {
        request_id: RequestId,
    },
    Cancelled {
        task_id: Option<TaskId>,
        job_id: Option<JobId>,
        cancelled_tick: SimTick,
    },
    Rejected {
        reason: RejectReason,
    },
}

/// Errors returned by simulation progression controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimError {
    BackwardAdvance { current: SimTick, target: SimTick },
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BackwardAdvance { current, target } => {
                write!(
                    f,
                    "cannot advance backwards from tick {current} to {target}"
                )
            }
        }
    }
}

impl std::error::Error for SimError {}

/// Read-only UI/headless projection of [`World`] state (`view()` has zero side effects).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
    pub busy: bool,
    pub moving: bool,
    pub cur_toil_kind: Option<String>,
    pub path_remaining: Vec<GridPos>,
    pub active_job_id: Option<JobId>,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_duration: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub occupied_by: Option<StationOccupancy>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    pub scenario_id: String,
    pub scenario_title: String,
    pub room: RoomRect,
    pub obstacles: Vec<GridPos>,
    pub now_tick: SimTick,
    pub paused: bool,
    pub worker: WorkerView,
    pub workers: Vec<WorkerView>,
    pub station: StationView,
    pub tasks: Vec<TaskRecord>,
    pub wait_queue: Vec<WaitRequest>,
    pub reservations: Vec<StationReservation>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
}

/// Single authoritative S1–S5 simulation world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    scenario_id: String,
    scenario_title: String,
    room: RoomRect,
    obstacles: Vec<GridPos>,
    clock: TickManager,
    ids: UniqueIdsManager,
    workers: Vec<WorkerState>,
    station: StationState,
    reservations: ReservationManager,
    tasks: Vec<TaskRecord>,
    wait_queue: Vec<WaitRequest>,
    completions: Vec<CompletionRecord>,
    cancellations: Vec<CancellationRecord>,
    logs: Vec<SimLogEntry>,
}

impl World {
    /// Initializes a [`World`] from a validated S1–S5 [`ScenarioDef`].
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let initial_tasks = scenario.initial_tasks;
        let mut workers = Vec::with_capacity(1 + scenario.extra_workers.len());
        workers.push(WorkerState {
            id: scenario.worker.id,
            name: scenario.worker.name,
            pos: scenario.worker.pos,
            pather: PawnPather::idle(),
            cur_job: None,
            cur_driver: None,
        });
        for extra in scenario.extra_workers {
            workers.push(WorkerState {
                id: extra.id,
                name: extra.name,
                pos: extra.pos,
                pather: PawnPather::idle(),
                cur_job: None,
                cur_driver: None,
            });
        }

        let mut world = Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            workers,
            station: StationState {
                id: scenario.station.id,
                name: scenario.station.name,
                footprint_pos: scenario.station.footprint_pos,
                interaction_pos: scenario.station.interaction_pos,
                default_check_duration_ticks: scenario.station.default_check_duration_ticks,
            },
            reservations: ReservationManager::default(),
            tasks: Vec::new(),
            wait_queue: Vec::new(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            logs: vec![SimLogEntry {
                tick: SimTick(0),
                kind: "init".to_owned(),
                message: "世界初始化完成（准备接受设备检查指令）".to_owned(),
            }],
        };

        for t in initial_tasks {
            let duration = t
                .duration_ticks
                .unwrap_or(world.station.default_check_duration_ticks);
            let task_id = world.ids.alloc_task_id();
            world.tasks.push(TaskRecord {
                id: task_id,
                station_id: t.station_id,
                kind: TaskKind::ManualCheck {
                    duration_ticks: duration,
                },
                assigned_worker: t.assigned_worker,
                auto_claim: true,
                status: TaskStatus::Pending,
                created_tick: SimTick(0),
            });
        }
        world.arbitrate_work(SimTick(0));
        Ok(world)
    }

    #[must_use]
    pub fn now_tick(&self) -> SimTick {
        self.clock.ticks_game
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.clock.set_paused(paused);
    }

    /// Applies an external command atomically at `now_tick()`.
    /// Rejected commands never mutate world state.
    pub fn apply_command(&mut self, cmd: Command) -> CommandOutcome {
        match cmd {
            Command::StartManualCheck {
                worker_id,
                station_id,
                duration_ticks,
            } => self.start_manual_check(worker_id, station_id, duration_ticks),
            Command::EnqueueManualCheck {
                station_id,
                duration_ticks,
            } => self.enqueue_assigned_manual_check(station_id, None, duration_ticks, true),
            Command::EnqueueAssignedManualCheck {
                station_id,
                assigned_worker,
                duration_ticks,
                auto_dispatch,
            } => self.enqueue_assigned_manual_check(
                station_id,
                assigned_worker,
                duration_ticks,
                auto_dispatch,
            ),
            Command::RequestTask { worker_id, task_id } => self.request_task(worker_id, task_id),
            Command::CancelWaitRequest { request_id } => self.cancel_wait_request(request_id),
            Command::CancelTask { task_id } => self.cancel_task(task_id),
            Command::CancelJob { job_id } => self.cancel_job(job_id),
        }
    }

    fn worker_idx(&self, worker_id: WorkerId) -> Option<usize> {
        self.workers.iter().position(|w| w.id == worker_id)
    }

    fn blocked_cells(&self) -> Vec<GridPos> {
        let mut blocked = Vec::with_capacity(self.obstacles.len() + 1);
        blocked.extend_from_slice(&self.obstacles);
        blocked.push(self.station.footprint_pos);
        blocked
    }

    fn enqueue_assigned_manual_check(
        &mut self,
        station_id: StationId,
        assigned_worker: Option<WorkerId>,
        duration_ticks: Option<u64>,
        auto_dispatch: bool,
    ) -> CommandOutcome {
        if station_id != self.station.id {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        }
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let duration = duration_ticks.unwrap_or(self.station.default_check_duration_ticks);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::ManualCheck {
                duration_ticks: duration,
            },
            assigned_worker,
            auto_claim: auto_dispatch,
            status: TaskStatus::Pending,
            created_tick: now,
        });
        let assign_tag = assigned_worker.map_or_else(String::new, |w| format!(" · 指派 {w}"));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增待办 {}（检查 {}，时长 {} ticks{assign_tag}）",
                task_id, self.station.name, duration
            ),
        });

        let started_job_id = if auto_dispatch {
            self.arbitrate_work(now)
                .into_iter()
                .find(|(tid, _)| *tid == task_id)
                .map(|(_, jid)| jid)
        } else {
            None
        };
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    fn request_task(&mut self, worker_id: WorkerId, task_id: TaskId) -> CommandOutcome {
        let Some(w_idx) = self.worker_idx(worker_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id },
            };
        };
        if let Some(active) = &self.workers[w_idx].cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(existing) = self.wait_queue.iter().find(|r| r.worker_id == worker_id) {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerAlreadyWaiting {
                    worker_id,
                    existing_request_id: existing.id,
                },
            };
        }
        let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };
        if !matches!(self.tasks[t_idx].status, TaskStatus::Pending) {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskNotPending { task_id },
            };
        }
        if let Some(assigned) = self.tasks[t_idx].assigned_worker
            && assigned != worker_id
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAssignedToOtherWorker {
                    task_id,
                    assigned_worker: assigned,
                },
            };
        }

        let blocked = self.blocked_cells();
        let worker_pos = self.workers[w_idx].pos;
        if find_shortest_path(
            self.room,
            &blocked,
            worker_pos,
            self.station.interaction_pos,
        )
        .is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos: self.station.interaction_pos,
                },
            };
        }

        let now = self.clock.ticks_game;
        let request_id = self.ids.alloc_request_id();
        self.wait_queue.push(WaitRequest {
            id: request_id,
            worker_id,
            task_id,
            station_id: self.tasks[t_idx].station_id,
            submitted_tick: now,
        });
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "request_submitted".to_owned(),
            message: format!("{worker_id} 提交任务申请 {request_id} -> {task_id}"),
        });

        let granted = self.grant_station_requests(now);
        let granted_job_id = granted
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::RequestSubmitted {
            request_id,
            granted_job_id,
        }
    }

    fn cancel_wait_request(&mut self, request_id: RequestId) -> CommandOutcome {
        let Some(pos) = self.wait_queue.iter().position(|r| r.id == request_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownRequest { request_id },
            };
        };
        let req = self.wait_queue.remove(pos);
        let now = self.clock.ticks_game;
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "request_cancelled".to_owned(),
            message: format!(
                "撤销等待请求 {request_id}（{} -> {}）",
                req.worker_id, req.task_id
            ),
        });
        CommandOutcome::WaitRequestCancelled { request_id }
    }

    fn cancel_task(&mut self, task_id: TaskId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(idx) = self.tasks.iter().position(|t| t.id == task_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownTask { task_id },
            };
        };

        let station_id = self.tasks[idx].station_id;
        match self.tasks[idx].status.clone() {
            TaskStatus::Completed { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCompleted { task_id },
            },
            TaskStatus::Cancelled { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelled { task_id },
            },
            TaskStatus::Pending => {
                self.wait_queue.retain(|r| r.task_id != task_id);
                self.tasks[idx].status = TaskStatus::Cancelled {
                    cancelled_tick: now,
                };
                self.cancellations.push(CancellationRecord {
                    task_id: Some(task_id),
                    job_id: None,
                    worker_id: None,
                    station_id,
                    cancelled_tick: now,
                    was_moving: false,
                });
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "task_cancelled".to_owned(),
                    message: format!("待办任务 {task_id} 已取消（未占用设备）"),
                });
                self.arbitrate_work(now);
                CommandOutcome::Cancelled {
                    task_id: Some(task_id),
                    job_id: None,
                    cancelled_tick: now,
                }
            }
            TaskStatus::InProgress {
                worker_id, job_id, ..
            } => {
                let Some(w_idx) = self.worker_idx(worker_id) else {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::JobNotActive { job_id },
                    };
                };
                if !self.workers[w_idx]
                    .cur_job
                    .as_ref()
                    .is_some_and(|j| j.id == job_id)
                {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::JobNotActive { job_id },
                    };
                }
                self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
                self.arbitrate_work(now);
                CommandOutcome::Cancelled {
                    task_id: Some(task_id),
                    job_id: Some(job_id),
                    cancelled_tick: now,
                }
            }
        }
    }

    fn cancel_job(&mut self, job_id: JobId) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let Some(w_idx) = self
            .workers
            .iter()
            .position(|w| w.cur_job.as_ref().is_some_and(|j| j.id == job_id))
        else {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        };
        let task_id = self.workers[w_idx].cur_job.as_ref().and_then(|j| j.task_id);
        self.cleanup_current_job(w_idx, JobCondition::InterruptForced, now);
        self.arbitrate_work(now);
        CommandOutcome::Cancelled {
            task_id,
            job_id: Some(job_id),
            cancelled_tick: now,
        }
    }

    fn start_manual_check(
        &mut self,
        worker_id: WorkerId,
        station_id: StationId,
        duration_ticks: Option<u64>,
    ) -> CommandOutcome {
        let Some(w_idx) = self.worker_idx(worker_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id },
            };
        };
        if station_id != self.station.id {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        }
        let duration = duration_ticks.unwrap_or(self.station.default_check_duration_ticks);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }
        if let Some(active) = &self.workers[w_idx].cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(res) = self.reservations.reserved_by(station_id) {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationOccupied {
                    station_id,
                    occupied_by: StationOccupancy {
                        worker_id: res.claimant,
                        job_id: res.job_id,
                    },
                },
            };
        }

        let blocked = self.blocked_cells();
        let worker_pos = self.workers[w_idx].pos;
        let Some(steps) = find_shortest_path(
            self.room,
            &blocked,
            worker_pos,
            self.station.interaction_pos,
        ) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos: self.station.interaction_pos,
                },
            };
        };

        let now = self.clock.ticks_game;
        let (job_id, expected_end_tick) = self.launch_manual_job(w_idx, None, duration, steps, now);
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    fn launch_manual_job(
        &mut self,
        w_idx: usize,
        task_id: Option<TaskId>,
        duration: u64,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let station_id = self.station.id;
        let walk_ticks = steps.len() as u64;
        let job_id = self.ids.alloc_job_id();
        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_MANUAL_CHECK.to_owned()),
            task_id,
            target_station: station_id,
            walk_ticks,
            duration_ticks: duration,
            start_tick: now,
        };
        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: walk_ticks,
                target_station: station_id,
            },
            Toil {
                debug_name: TOIL_MANUAL_CHECK.to_owned(),
                complete_mode: ToilCompleteMode::Delay,
                default_duration: duration,
                target_station: station_id,
            },
        ];
        let mut driver = JobDriver::start(&job, toils);
        if steps.is_empty() {
            self.workers[w_idx].pather.stop_dead();
            let _ = driver.advance_to_next_toil(now);
        } else {
            self.workers[w_idx]
                .pather
                .start_path(self.station.interaction_pos, steps);
        }

        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, task_id, now);
        debug_assert!(
            reserved,
            "launch_manual_job called while station already reserved"
        );
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);

        let expected_end_tick = SimTick(now.0.saturating_add(walk_ticks).saturating_add(duration));
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: if walk_ticks == 0 {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 就地开始检查 {}（{}, 时长 {} tick，预计 t={} 完成）",
                    self.station.name, job_id, duration, expected_end_tick
                )
            } else {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 预约并出发前往 {} 操作位 ({},{})（{}, 步行 {} + 检查 {} ticks，预计 t={} 完成）",
                    self.station.name,
                    self.station.interaction_pos.x,
                    self.station.interaction_pos.y,
                    job_id,
                    walk_ticks,
                    duration,
                    expected_end_tick
                )
            },
        });
        (job_id, expected_end_tick)
    }

    /// Two-phase fair FIFO arbitration:
    /// 1) Grant existing `wait_queue` requests in `RequestId` FIFO order while station is unreserved
    ///    (prevents a just-finished worker from cutting ahead of an already waiting worker).
    /// 2) Idle workers without an active `WaitRequest` claim eligible `auto_claim` `Pending` tasks
    ///    and enter `wait_queue`, then re-run `grant_station_requests` if station is still free.
    fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut granted = self.grant_station_requests(now);
        let added = self.refresh_worker_requests(now);
        if added && !self.reservations.is_reserved(self.station.id) {
            granted.extend(self.grant_station_requests(now));
        }
        granted
    }

    fn grant_station_requests(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut granted = Vec::new();
        if self.reservations.is_reserved(self.station.id) {
            return granted;
        }
        let blocked = self.blocked_cells();

        while !self.wait_queue.is_empty() && !self.reservations.is_reserved(self.station.id) {
            let req = self.wait_queue.remove(0);
            let Some(w_idx) = self.worker_idx(req.worker_id) else {
                continue;
            };
            if self.workers[w_idx].cur_job.is_some() {
                continue;
            }
            let Some(t_idx) = self.tasks.iter().position(|t| t.id == req.task_id) else {
                continue;
            };
            if !matches!(self.tasks[t_idx].status, TaskStatus::Pending) {
                continue;
            }
            if let Some(assigned) = self.tasks[t_idx].assigned_worker
                && assigned != req.worker_id
            {
                continue;
            }
            let worker_pos = self.workers[w_idx].pos;
            let Some(steps) = find_shortest_path(
                self.room,
                &blocked,
                worker_pos,
                self.station.interaction_pos,
            ) else {
                continue;
            };

            let TaskKind::ManualCheck { duration_ticks } = self.tasks[t_idx].kind;
            let (job_id, _) =
                self.launch_manual_job(w_idx, Some(req.task_id), duration_ticks, steps, now);
            self.tasks[t_idx].status = TaskStatus::InProgress {
                worker_id: req.worker_id,
                job_id,
                started_tick: now,
            };
            // Invalidate any duplicate requests from other workers targeting this newly claimed task.
            self.wait_queue.retain(|r| r.task_id != req.task_id);
            granted.push((req.task_id, job_id));
        }
        granted
    }

    fn refresh_worker_requests(&mut self, now: SimTick) -> bool {
        let blocked = self.blocked_cells();
        let mut targeted_tasks: HashSet<TaskId> =
            self.wait_queue.iter().map(|r| r.task_id).collect();
        let waiting_workers: HashSet<WorkerId> =
            self.wait_queue.iter().map(|r| r.worker_id).collect();

        let mut worker_order: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.cur_job.is_none() && !waiting_workers.contains(&w.id))
            .map(|(idx, w)| (w.id, idx))
            .collect();
        worker_order.sort_by_key(|(wid, _)| *wid);

        let mut added = false;
        for (worker_id, w_idx) in worker_order {
            let worker_pos = self.workers[w_idx].pos;
            // Pre-departure reachability check: unreachable workers do not create phantom reservations.
            if find_shortest_path(
                self.room,
                &blocked,
                worker_pos,
                self.station.interaction_pos,
            )
            .is_none()
            {
                continue;
            }

            let candidate = self.tasks.iter().find(|t| {
                matches!(t.status, TaskStatus::Pending)
                    && t.auto_claim
                    && t.station_id == self.station.id
                    && (t.assigned_worker.is_none() || t.assigned_worker == Some(worker_id))
                    && !targeted_tasks.contains(&t.id)
            });
            if let Some(task) = candidate {
                let req_id = self.ids.alloc_request_id();
                targeted_tasks.insert(task.id);
                self.wait_queue.push(WaitRequest {
                    id: req_id,
                    worker_id,
                    task_id: task.id,
                    station_id: task.station_id,
                    submitted_tick: now,
                });
                added = true;
            }
        }
        added
    }

    /// Executes one deterministic simulation tick.
    pub fn step_tick(&mut self) -> SimTick {
        let now = self.clock.increment_tick();
        let mut finished_any = false;

        for w_idx in 0..self.workers.len() {
            let arrived = {
                let w = &mut self.workers[w_idx];
                w.pather.pather_tick(&mut w.pos)
            };
            if arrived {
                let pos = self.workers[w_idx].pos;
                let w_name = self.workers[w_idx].name.clone();
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "job_arrive".to_owned(),
                    message: format!(
                        "{w_name} 已到达 {} 操作位 ({},{})，开始检查",
                        self.station.name, pos.x, pos.y
                    ),
                });
                let arrival_cond = self.workers[w_idx]
                    .cur_driver
                    .as_mut()
                    .and_then(|d| d.notify_pather_arrived(now));
                if let Some(cond) = arrival_cond {
                    self.cleanup_current_job(w_idx, cond, now);
                    finished_any = true;
                    continue;
                }
            }

            let end_condition = self.workers[w_idx]
                .cur_driver
                .as_mut()
                .and_then(|d| d.driver_tick(now));
            if let Some(cond) = end_condition {
                self.cleanup_current_job(w_idx, cond, now);
                finished_any = true;
            }
        }

        if finished_any {
            self.arbitrate_work(now);
        }
        now
    }

    /// Advances simulation monotonically to `target` ticks.
    pub fn advance_to(&mut self, target: SimTick) -> Result<u64, SimError> {
        let current = self.clock.ticks_game;
        if target < current {
            return Err(SimError::BackwardAdvance { current, target });
        }
        let delta = target.0 - current.0;
        for _ in 0..delta {
            self.step_tick();
        }
        Ok(delta)
    }

    /// Advances wall-clock frame delta when unpaused; does nothing while paused.
    pub fn advance_real_time(&mut self, dt_secs: f64, speed_multiplier: u32) -> u64 {
        let ticks = self.clock.consume_real_time(dt_secs, speed_multiplier);
        for _ in 0..ticks {
            self.step_tick();
        }
        ticks
    }

    /// Unified termination and cleanup path (mirrors `Pawn_JobTracker.CleanupCurrentJob`).
    fn cleanup_current_job(&mut self, w_idx: usize, condition: JobCondition, now: SimTick) {
        let was_moving = self.workers[w_idx].pather.moving;
        self.workers[w_idx].pather.stop_dead();
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();

        let Some(job) = self.workers[w_idx].cur_job.take() else {
            return;
        };
        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
            driver.ended = true;
        }
        self.workers[w_idx].cur_driver = None;

        // Release only the reservation owned by `(worker_id, job.id)`.
        self.reservations.release_claimed_by(worker_id, job.id);

        if condition == JobCondition::Succeeded {
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Completed {
                    worker_id,
                    job_id: job.id,
                    completed_tick: now,
                };
            }
            self.completions.push(CompletionRecord {
                job_id: job.id,
                task_id: job.task_id,
                worker_id,
                station_id: job.target_station,
                start_tick: job.start_tick,
                completed_tick: now,
                walk_ticks: job.walk_ticks,
                duration_ticks: job.duration_ticks,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_complete".to_owned(),
                message: format!(
                    "{worker_name}({worker_id}) 完成检查 {}（{}, {}->{} tick），人员与设备已释放",
                    self.station.name, job.id, job.start_tick, now
                ),
            });
        } else {
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Cancelled {
                    cancelled_tick: now,
                };
            }
            self.cancellations.push(CancellationRecord {
                task_id: job.task_id,
                job_id: Some(job.id),
                worker_id: Some(worker_id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_cancelled".to_owned(),
                message: format!(
                    "{worker_name}({worker_id}) 取消任务 {}（原因 {:?}），已释放人员与设备",
                    job.id, condition
                ),
            });
        }
    }

    fn project_worker(w: &WorkerState) -> WorkerView {
        let (active_job_id, cur_toil_kind, ticks_spent, ticks_remaining, total_duration) =
            match (&w.cur_job, &w.cur_driver) {
                (Some(job), Some(driver)) if !driver.ended => {
                    let toil_opt = driver.cur_toil();
                    let toil_name = toil_opt.map(|t| t.debug_name.clone());
                    let is_delay =
                        toil_opt.is_some_and(|t| t.complete_mode == ToilCompleteMode::Delay);
                    if is_delay {
                        (
                            Some(job.id),
                            toil_name,
                            driver.ticks_spent_this_toil,
                            driver.ticks_left_this_toil,
                            job.duration_ticks,
                        )
                    } else {
                        (
                            Some(job.id),
                            toil_name,
                            0,
                            job.duration_ticks,
                            job.duration_ticks,
                        )
                    }
                }
                _ => (None, None, 0, 0, 0),
            };
        WorkerView {
            id: w.id,
            name: w.name.clone(),
            pos: w.pos,
            busy: active_job_id.is_some(),
            moving: w.pather.moving,
            cur_toil_kind,
            path_remaining: w.pather.remaining_steps.iter().copied().collect(),
            active_job_id,
            ticks_spent,
            ticks_remaining,
            total_duration,
        }
    }

    /// Pure read-only view for UI, CLI, and WASM inspection (zero mutation).
    #[must_use]
    pub fn view(&self) -> WorldView {
        let worker_views: Vec<WorkerView> = self.workers.iter().map(Self::project_worker).collect();
        let primary_worker = worker_views[0].clone();
        let occupied_by =
            self.reservations
                .reserved_by(self.station.id)
                .map(|r| StationOccupancy {
                    worker_id: r.claimant,
                    job_id: r.job_id,
                });

        WorldView {
            scenario_id: self.scenario_id.clone(),
            scenario_title: self.scenario_title.clone(),
            room: self.room,
            obstacles: self.obstacles.clone(),
            now_tick: self.clock.ticks_game,
            paused: self.clock.paused,
            worker: primary_worker,
            workers: worker_views,
            station: StationView {
                id: self.station.id,
                name: self.station.name.clone(),
                footprint_pos: self.station.footprint_pos,
                interaction_pos: self.station.interaction_pos,
                default_check_duration_ticks: self.station.default_check_duration_ticks,
                occupied_by,
            },
            tasks: self.tasks.clone(),
            wait_queue: self.wait_queue.clone(),
            reservations: self.reservations.all().to_vec(),
            completed_count: self.completions.len() as u64,
            completions: self.completions.clone(),
            cancelled_count: self.cancellations.len() as u64,
            cancellations: self.cancellations.clone(),
            logs: self.logs.clone(),
        }
    }

    /// Deterministic auxiliary FNV-1a 64-bit hex digest of the canonical `WorldView` JSON.
    /// Auxiliary parity check only; tests assert concrete fields directly.
    #[must_use]
    pub fn state_digest(&self) -> String {
        let bytes = serde_json::to_vec(&self.view()).unwrap_or_default();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}
