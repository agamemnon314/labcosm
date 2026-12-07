use crate::ids::{JobDefId, JobId, StationId, UniqueIdsManager, WorkerId};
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
    pub worker_id: WorkerId,
    pub station_id: StationId,
    pub start_tick: SimTick,
    pub completed_tick: SimTick,
    pub walk_ticks: u64,
    pub duration_ticks: u64,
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
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub logs: Vec<SimLogEntry>,
}

/// Single authoritative S1/S2 simulation world.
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
    completions: Vec<CompletionRecord>,
    logs: Vec<SimLogEntry>,
}

impl World {
    /// Initializes a [`World`] from a validated S1 or S2 [`ScenarioDef`].
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        Ok(Self {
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
            completions: Vec::new(),
            logs: vec![SimLogEntry {
                tick: SimTick(0),
                kind: "init".to_owned(),
                message: "世界初始化完成（准备接受设备检查指令）".to_owned(),
            }],
        })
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
        }
    }

    fn blocked_cells(&self) -> Vec<GridPos> {
        let mut blocked = Vec::with_capacity(self.obstacles.len() + 1);
        blocked.extend_from_slice(&self.obstacles);
        blocked.push(self.station.footprint_pos);
        blocked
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

        // Pre-job reachability gate (mirrors `Reachability.CanReach` before reservation/allocation).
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

        // Validation succeeded: atomically allocate Job, reserve station, start Pather + JobDriver.
        let now = self.clock.ticks_game;
        let walk_ticks = steps.len() as u64;
        let job_id = self.ids.alloc_job_id();
        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_MANUAL_CHECK.to_owned()),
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
            // Mirrors `Toils_Goto.GotoCell` (`if (actor.Position == cell) curDriver.ReadyForNextToil()`).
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
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: if walk_ticks == 0 {
                format!(
                    "{} 就地开始检查 {}（{}, 时长 {} tick，预计 t={} 完成）",
                    self.worker.name, self.station.name, job_id, duration, expected_end_tick
                )
            } else {
                format!(
                    "{} 接单前往 {} 操作位 ({},{})（{}, 步行 {} + 检查 {} ticks，预计 t={} 完成）",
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

        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    /// Executes one deterministic simulation tick (`DoSingleTick` -> `PatherTick` -> `DriverTick` -> `Cleanup`).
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
            self.completions.push(CompletionRecord {
                job_id: job.id,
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
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_abort".to_owned(),
                message: format!(
                    "{} 终止任务 {}（原因 {:?}），人员与设备已释放",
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
            completed_count: self.completions.len() as u64,
            completions: self.completions.clone(),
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
