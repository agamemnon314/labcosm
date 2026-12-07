use crate::ids::{JobDefId, JobId, StationId, UniqueIdsManager, WorkerId};
use crate::job::{JOB_DEF_MANUAL_CHECK, Job, JobCondition, JobDriver, Toil, ToilCompleteMode};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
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
    WorkerNotAtInteractionPos {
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
            Self::WorkerNotAtInteractionPos {
                worker_pos,
                interaction_pos,
            } => write!(
                f,
                "人员当前位置 ({},{}) 不在设备操作位 ({},{})",
                worker_pos.x, worker_pos.y, interaction_pos.x, interaction_pos.y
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
    pub now_tick: SimTick,
    pub paused: bool,
    pub worker: WorkerView,
    pub station: StationView,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub logs: Vec<SimLogEntry>,
}

/// Single authoritative S1 simulation world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    scenario_id: String,
    scenario_title: String,
    room: RoomRect,
    clock: TickManager,
    ids: UniqueIdsManager,
    worker: WorkerState,
    station: StationState,
    completions: Vec<CompletionRecord>,
    logs: Vec<SimLogEntry>,
}

impl World {
    /// Initializes an S1 [`World`] from a validated [`ScenarioDef`].
    pub fn new(scenario: ScenarioDef) -> Result<Self, ScenarioError> {
        scenario.validate()?;
        Ok(Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            worker: WorkerState {
                id: scenario.worker.id,
                name: scenario.worker.name,
                pos: scenario.worker.pos,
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
                message: "世界初始化完成（S1：单人设备检查就绪）".to_owned(),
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
        if self.worker.pos != self.station.interaction_pos {
            return CommandOutcome::Rejected {
                reason: RejectReason::WorkerNotAtInteractionPos {
                    worker_pos: self.worker.pos,
                    interaction_pos: self.station.interaction_pos,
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

        // Validation succeeded: atomically allocate Job, reserve station, and start JobDriver.
        let now = self.clock.ticks_game;
        let job_id = self.ids.alloc_job_id();
        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_MANUAL_CHECK.to_owned()),
            target_station: station_id,
            duration_ticks: duration,
            start_tick: now,
        };
        let toil = Toil {
            debug_name: "ManualStationCheck".to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: duration,
            target_station: station_id,
        };
        let driver = JobDriver::start(&job, vec![toil]);
        self.station.occupied_by = Some(StationOccupancy { worker_id, job_id });
        self.worker.cur_job = Some(job);
        self.worker.cur_driver = Some(driver);

        let expected_end_tick = SimTick(now.0.saturating_add(duration));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: format!(
                "{} 开始检查 {}（{}, 时长 {} tick，预计 t={} 完成）",
                self.worker.name, self.station.name, job_id, duration, expected_end_tick
            ),
        });

        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    /// Executes exactly one deterministic simulation tick (`DoSingleTick` -> `DriverTick` -> `CleanupCurrentJob`).
    pub fn step_tick(&mut self) -> SimTick {
        let now = self.clock.increment_tick();
        let end_condition = self
            .worker
            .cur_driver
            .as_mut()
            .and_then(JobDriver::driver_tick);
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
        }
    }

    /// Pure read-only view for UI, CLI, and WASM inspection (zero mutation).
    #[must_use]
    pub fn view(&self) -> WorldView {
        let (active_job_id, ticks_spent, ticks_remaining, total_duration) =
            match (&self.worker.cur_job, &self.worker.cur_driver) {
                (Some(job), Some(driver)) if !driver.ended => (
                    Some(job.id),
                    driver.ticks_spent_this_toil,
                    driver.ticks_left_this_toil,
                    job.duration_ticks,
                ),
                _ => (None, 0, 0, 0),
            };

        WorldView {
            scenario_id: self.scenario_id.clone(),
            scenario_title: self.scenario_title.clone(),
            room: self.room,
            now_tick: self.clock.ticks_game,
            paused: self.clock.paused,
            worker: WorkerView {
                id: self.worker.id,
                name: self.worker.name.clone(),
                pos: self.worker.pos,
                busy: active_job_id.is_some(),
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
