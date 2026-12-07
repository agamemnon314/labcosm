use crate::ids::{JobDefId, JobId, StationId, TaskId, UniqueIdsManager, WorkerId};
use crate::job::{
    JOB_DEF_MANUAL_CHECK, Job, JobCondition, JobDriver, PawnPather, TOIL_GOTO_INTERACTION,
    TOIL_MANUAL_CHECK, Toil, ToilCompleteMode,
};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::spatial::find_shortest_path;
use crate::time::{SimTick, TickManager};
use serde::{Deserialize, Serialize};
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
    pub status: TaskStatus,
    pub created_tick: SimTick,
}

/// Authoritative runtime state for the worker.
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
    pub occupied_by: Option<StationOccupancy>,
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
    pub station: StationView,
    pub tasks: Vec<TaskRecord>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
}

/// Single authoritative S1–S4 simulation world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    scenario_id: String,
    scenario_title: String,
    room: RoomRect,
    obstacles: Vec<GridPos>,
    clock: TickManager,
    ids: UniqueIdsManager,
    worker: WorkerState,
    station: StationState,
    tasks: Vec<TaskRecord>,
    completions: Vec<CompletionRecord>,
    cancellations: Vec<CancellationRecord>,
    logs: Vec<SimLogEntry>,
}

impl World {
    /// Initializes a [`World`] from a validated S1–S4 [`ScenarioDef`].
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        let initial_tasks = scenario.initial_tasks;
        let mut world = Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            worker: WorkerState {
                id: scenario.worker.id,
                name: scenario.worker.name,
                pos: scenario.worker.pos,
                pather: PawnPather::idle(),
                cur_job: None,
                cur_driver: None,
            },
            station: StationState {
                id: scenario.station.id,
                name: scenario.station.name,
                footprint_pos: scenario.station.footprint_pos,
                interaction_pos: scenario.station.interaction_pos,
                default_check_duration_ticks: scenario.station.default_check_duration_ticks,
                occupied_by: None,
            },
            tasks: Vec::new(),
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
                status: TaskStatus::Pending,
                created_tick: SimTick(0),
            });
        }
        world.dispatch_pending_tasks(SimTick(0));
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
            } => self.enqueue_manual_check(station_id, duration_ticks),
            Command::CancelTask { task_id } => self.cancel_task(task_id),
            Command::CancelJob { job_id } => self.cancel_job(job_id),
        }
    }

    fn blocked_cells(&self) -> Vec<GridPos> {
        let mut blocked = Vec::with_capacity(self.obstacles.len() + 1);
        blocked.extend_from_slice(&self.obstacles);
        blocked.push(self.station.footprint_pos);
        blocked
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
                CommandOutcome::Cancelled {
                    task_id: Some(task_id),
                    job_id: None,
                    cancelled_tick: now,
                }
            }
            TaskStatus::InProgress { job_id, .. } => {
                // Identity guard (mirrors `Pawn_JobTracker.EndCurrentOrQueuedJob` `curJob == job`).
                if !self.worker.cur_job.as_ref().is_some_and(|j| j.id == job_id) {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::JobNotActive { job_id },
                    };
                }
                self.cleanup_current_job(JobCondition::InterruptForced, now);
                self.dispatch_pending_tasks(now);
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
        let Some(active) = &self.worker.cur_job else {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        };
        if active.id != job_id {
            return CommandOutcome::Rejected {
                reason: RejectReason::JobNotActive { job_id },
            };
        }
        let task_id = active.task_id;
        self.cleanup_current_job(JobCondition::InterruptForced, now);
        self.dispatch_pending_tasks(now);
        CommandOutcome::Cancelled {
            task_id,
            job_id: Some(job_id),
            cancelled_tick: now,
        }
    }

    fn enqueue_manual_check(
        &mut self,
        station_id: StationId,
        duration_ticks: Option<u64>,
    ) -> CommandOutcome {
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

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::ManualCheck {
                duration_ticks: duration,
            },
            status: TaskStatus::Pending,
            created_tick: now,
        });
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增待办 {}（检查 {}，时长 {} ticks）",
                task_id, self.station.name, duration
            ),
        });

        let started_job_id = self.dispatch_pending_tasks(now);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    fn start_manual_check(
        &mut self,
        worker_id: WorkerId,
        station_id: StationId,
        duration_ticks: Option<u64>,
    ) -> CommandOutcome {
        if worker_id != self.worker.id {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id },
            };
        }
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
        if let Some(active) = &self.worker.cur_job {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerBusy {
                    worker_id,
                    active_job_id: active.id,
                },
            };
        }
        if let Some(occ) = self.station.occupied_by {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationOccupied {
                    station_id,
                    occupied_by: occ,
                },
            };
        }

        let blocked = self.blocked_cells();
        let Some(steps) = find_shortest_path(
            self.room,
            &blocked,
            self.worker.pos,
            self.station.interaction_pos,
        ) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos: self.worker.pos,
                    interaction_pos: self.station.interaction_pos,
                },
            };
        };

        let now = self.clock.ticks_game;
        let (job_id, expected_end_tick) = self.launch_manual_job(None, duration, steps, now);
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    fn launch_manual_job(
        &mut self,
        task_id: Option<TaskId>,
        duration: u64,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let worker_id = self.worker.id;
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
            self.worker.pather.stop_dead();
            let _ = driver.advance_to_next_toil(now);
        } else {
            self.worker
                .pather
                .start_path(self.station.interaction_pos, steps);
        }

        self.station.occupied_by = Some(StationOccupancy { worker_id, job_id });
        self.worker.cur_job = Some(job);
        self.worker.cur_driver = Some(driver);

        let expected_end_tick = SimTick(now.0.saturating_add(walk_ticks).saturating_add(duration));
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: if walk_ticks == 0 {
                format!(
                    "{task_prefix}{} 就地开始检查 {}（{}, 时长 {} tick，预计 t={} 完成）",
                    self.worker.name, self.station.name, job_id, duration, expected_end_tick
                )
            } else {
                format!(
                    "{task_prefix}{} 接单前往 {} 操作位 ({},{})（{}, 步行 {} + 检查 {} ticks，预计 t={} 完成）",
                    self.worker.name,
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

    fn dispatch_pending_tasks(&mut self, now: SimTick) -> Option<JobId> {
        if self.worker.cur_job.is_some() || self.station.occupied_by.is_some() {
            return None;
        }
        let blocked = self.blocked_cells();
        let next_idx = self.tasks.iter().position(|t| {
            matches!(t.status, TaskStatus::Pending) && t.station_id == self.station.id
        })?;

        let steps = find_shortest_path(
            self.room,
            &blocked,
            self.worker.pos,
            self.station.interaction_pos,
        )?;

        let task_id = self.tasks[next_idx].id;
        let TaskKind::ManualCheck { duration_ticks } = self.tasks[next_idx].kind;
        let (job_id, _) = self.launch_manual_job(Some(task_id), duration_ticks, steps, now);
        self.tasks[next_idx].status = TaskStatus::InProgress {
            worker_id: self.worker.id,
            job_id,
            started_tick: now,
        };
        Some(job_id)
    }

    /// Executes one deterministic simulation tick (`DoSingleTick` -> `PatherTick` -> `DriverTick` -> `Cleanup` -> `DispatchNext`).
    pub fn step_tick(&mut self) -> SimTick {
        let now = self.clock.increment_tick();

        if self.worker.pather.pather_tick(&mut self.worker.pos) {
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_arrive".to_owned(),
                message: format!(
                    "{} 已到达 {} 操作位 ({},{})，开始检查",
                    self.worker.name, self.station.name, self.worker.pos.x, self.worker.pos.y
                ),
            });
            let arrival_cond = self
                .worker
                .cur_driver
                .as_mut()
                .and_then(|d| d.notify_pather_arrived(now));
            if let Some(cond) = arrival_cond {
                self.cleanup_current_job(cond, now);
                self.dispatch_pending_tasks(now);
                return now;
            }
        }

        let end_condition = self
            .worker
            .cur_driver
            .as_mut()
            .and_then(|d| d.driver_tick(now));
        if let Some(cond) = end_condition {
            self.cleanup_current_job(cond, now);
            self.dispatch_pending_tasks(now);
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
    fn cleanup_current_job(&mut self, condition: JobCondition, now: SimTick) {
        let was_moving = self.worker.pather.moving;
        self.worker.pather.stop_dead();
        let Some(job) = self.worker.cur_job.take() else {
            return;
        };
        if let Some(driver) = self.worker.cur_driver.as_mut() {
            driver.ended = true;
        }
        self.worker.cur_driver = None;

        if self
            .station
            .occupied_by
            .is_some_and(|occ| occ.job_id == job.id)
        {
            self.station.occupied_by = None;
        }

        if condition == JobCondition::Succeeded {
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Completed {
                    worker_id: self.worker.id,
                    job_id: job.id,
                    completed_tick: now,
                };
            }
            self.completions.push(CompletionRecord {
                job_id: job.id,
                task_id: job.task_id,
                worker_id: self.worker.id,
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
                    "{} 完成检查 {}（{}, {}->{} tick），人员与设备已释放",
                    self.worker.name, self.station.name, job.id, job.start_tick, now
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
                worker_id: Some(self.worker.id),
                station_id: job.target_station,
                cancelled_tick: now,
                was_moving,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_cancelled".to_owned(),
                message: format!(
                    "{} 取消任务 {}（原因 {:?}），已释放人员与设备",
                    self.worker.name, job.id, condition
                ),
            });
        }
    }

    /// Pure read-only view for UI, CLI, and WASM inspection (zero mutation).
    #[must_use]
    pub fn view(&self) -> WorldView {
        let (active_job_id, cur_toil_kind, ticks_spent, ticks_remaining, total_duration) =
            match (&self.worker.cur_job, &self.worker.cur_driver) {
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

        WorldView {
            scenario_id: self.scenario_id.clone(),
            scenario_title: self.scenario_title.clone(),
            room: self.room,
            obstacles: self.obstacles.clone(),
            now_tick: self.clock.ticks_game,
            paused: self.clock.paused,
            worker: WorkerView {
                id: self.worker.id,
                name: self.worker.name.clone(),
                pos: self.worker.pos,
                busy: active_job_id.is_some(),
                moving: self.worker.pather.moving,
                cur_toil_kind,
                path_remaining: self.worker.pather.remaining_steps.iter().copied().collect(),
                active_job_id,
                ticks_spent,
                ticks_remaining,
                total_duration,
            },
            station: StationView {
                id: self.station.id,
                name: self.station.name.clone(),
                footprint_pos: self.station.footprint_pos,
                interaction_pos: self.station.interaction_pos,
                default_check_duration_ticks: self.station.default_check_duration_ticks,
                occupied_by: self.station.occupied_by,
            },
            tasks: self.tasks.clone(),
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
