use crate::ids::{
    JobDefId, JobId, RequestId, SampleId, StationId, StorageSlotId, TaskId, UniqueIdsManager,
    WorkerId,
};
use crate::job::{
    JOB_DEF_AUTONOMOUS_SETUP, JOB_DEF_MANUAL_CHECK, JOB_DEF_SAFE_RETURN, JOB_DEF_SAMPLE_LOAD,
    JOB_DEF_SAMPLE_UNLOAD_RETURN, Job, JobCondition, JobDriver, PawnPather, TOIL_AUTONOMOUS_SETUP,
    TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION, TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE,
    TOIL_LOAD_SAMPLE, TOIL_MANUAL_CHECK, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE,
    TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, TOIL_UNLOAD_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::material::{
    FollowupStep, ReagentLedger, ReagentLedgerView, SampleLocation, SampleState, SampleView,
    StorageSlotState, StorageSlotView,
};
use crate::reservation::{ReservationManager, StationReservation};
use crate::scenario::{GridPos, RoomRect, ScenarioDef, ScenarioError};
use crate::snapshot::{
    RecordedCommand, ReplayError, SNAPSHOT_SCHEMA_V1, SnapshotError, WorldSnapshot,
};
use crate::spatial::{NavigationGrid, SearchWorkspace};
use crate::time::{MAX_SAFE_SIM_TICK, SimTick, TickManager};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

fn default_next_command_seq() -> u64 {
    1
}

#[derive(Clone, Debug, Default)]
struct ScratchSearchWorkspace(SearchWorkspace);

impl PartialEq for ScratchSearchWorkspace {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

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
    ManualCheck {
        duration_ticks: u64,
    },
    AutonomousSelfCheck {
        setup_ticks: u64,
        auto_ticks: u64,
    },
    SampleProcess {
        sample_id: SampleId,
        load_ticks: u64,
        auto_ticks: u64,
        unload_ticks: u64,
        reagent_cost: u32,
        #[serde(default)]
        source_station: Option<StationId>,
        #[serde(default)]
        followup: Option<FollowupStep>,
    },
}

/// Lifecycle state of a task on the world task board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress {
        worker_id: WorkerId,
        job_id: JobId,
        started_tick: SimTick,
    },
    AutonomousRunning {
        started_by: WorkerId,
        setup_job_id: JobId,
        auto_started_tick: SimTick,
    },
    AwaitingUnload {
        station_id: StationId,
        sample_id: SampleId,
        ready_tick: SimTick,
    },
    Cancelling {
        stage: String,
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
    #[serde(default)]
    pub cancel_requested: bool,
    #[serde(default)]
    pub parent_task_id: Option<TaskId>,
}

/// Explicit structured reason why a `Pending` task is currently blocked (`S9/S10` Factorio/RimWorld clarity).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum TaskBlockReason {
    MissingReagent {
        required: u32,
        reservable: u32,
    },
    DownstreamStationBusy {
        station_id: StationId,
    },
    StationOutputBlocked {
        station_id: StationId,
        blocking_sample: SampleId,
    },
    StationBusy {
        station_id: StationId,
    },
    SampleUnavailable {
        sample_id: SampleId,
    },
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBlockInfo {
    pub task_id: TaskId,
    pub reason: TaskBlockReason,
}

/// Pending request from a worker waiting for a station (management intent, NOT reservation ownership).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitRequest {
    pub id: RequestId,
    pub worker_id: WorkerId,
    pub task_id: TaskId,
    pub station_id: StationId,
    pub submitted_tick: SimTick,
}

/// Independent unattended autonomous process running on a station (`Building_WorkTableAutonomous`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutonomousProcess {
    pub task_id: TaskId,
    pub started_by: WorkerId,
    pub setup_job_id: JobId,
    pub task_start_tick: SimTick,
    pub auto_start_tick: SimTick,
    pub walk_ticks: u64,
    pub setup_ticks: u64,
    pub ticks_spent: u64,
    pub ticks_remaining: u64,
    pub total_auto_ticks: u64,
    #[serde(default)]
    pub sample_id: Option<SampleId>,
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
    #[serde(default)]
    pub carried_sample: Option<SampleId>,
    #[serde(default)]
    pub carried_reagent: u32,
}

/// Authoritative runtime state for one station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    pub autonomous_process: Option<AutonomousProcess>,
    #[serde(default)]
    pub output_sample: Option<SampleId>,
}

/// Historical completion record emitted exactly once per finished task/job.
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
    #[serde(default)]
    pub auto_ticks: u64,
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
    EnqueueAutonomousSelfCheck {
        station_id: StationId,
        setup_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        assigned_worker: Option<WorkerId>,
    },
    EnqueueSampleProcess {
        station_id: StationId,
        sample_id: SampleId,
        load_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        unload_ticks: Option<u64>,
        #[serde(default)]
        reagent_cost: u32,
        #[serde(default)]
        assigned_worker: Option<WorkerId>,
        #[serde(default)]
        followup: Option<FollowupStep>,
    },
    RestockReagent {
        amount: u32,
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
    UnknownSample {
        sample_id: SampleId,
    },
    NoReagentLedger,
    InvalidAmount {
        amount: u32,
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
    StationRunningAutonomous {
        station_id: StationId,
        task_id: TaskId,
    },
    StationOutputOccupied {
        station_id: StationId,
        sample_id: SampleId,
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
    TaskAlreadyCancelling {
        task_id: TaskId,
    },
    AutonomousRunNotInterruptible {
        task_id: TaskId,
        station_id: StationId,
        ticks_remaining: u64,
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
            Self::UnknownSample { sample_id } => write!(f, "不存在物理样本 {sample_id}"),
            Self::NoReagentLedger => write!(f, "当前实验场景未配置试剂库存"),
            Self::InvalidAmount { amount } => write!(f, "非法数量 {amount}（必须 >= 1）"),
            Self::InvalidDuration { duration_ticks } => {
                write!(f, "非法时长 {duration_ticks} tick（必须 >= 1）")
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
            Self::StationRunningAutonomous {
                station_id,
                task_id,
            } => write!(f, "设备 {station_id} 正在执行 {task_id} 自动运行"),
            Self::StationOutputOccupied {
                station_id,
                sample_id,
            } => write!(f, "设备 {station_id} 输出位被样本 {sample_id} 占满等待取走"),
            Self::UnknownTask { task_id } => write!(f, "不存在任务 {task_id}"),
            Self::TaskAlreadyCompleted { task_id } => {
                write!(f, "任务 {task_id} 已完成，不能取消或回滚")
            }
            Self::TaskAlreadyCancelled { task_id } => {
                write!(f, "任务 {task_id} 已取消，不能重复取消")
            }
            Self::TaskAlreadyCancelling { task_id } => {
                write!(f, "任务 {task_id} 正在执行安全收尾归位，必要收尾不可中断")
            }
            Self::AutonomousRunNotInterruptible {
                task_id,
                station_id,
                ticks_remaining,
            } => write!(
                f,
                "任务 {task_id} 已进入设备 {station_id} 自动过程（剩余 {ticks_remaining} ticks）：自动过程不可中断"
            ),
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
    CancelRequested {
        task_id: TaskId,
        current_tick: SimTick,
    },
    ReagentRestocked {
        amount: u32,
        in_stock: u32,
        reservable: u32,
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
    pub carried_sample: Option<SampleId>,
    pub carried_reagent: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
    pub default_auto_setup_ticks: u64,
    pub default_auto_run_ticks: u64,
    pub occupied_by: Option<StationOccupancy>,
    pub autonomous: Option<AutonomousProcess>,
    pub output_sample: Option<SampleId>,
    pub is_busy: bool,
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
    pub stations: Vec<StationView>,
    pub storage_slots: Vec<StorageSlotView>,
    pub samples: Vec<SampleView>,
    pub reagent: Option<ReagentLedgerView>,
    pub tasks: Vec<TaskRecord>,
    pub task_blocks: Vec<TaskBlockInfo>,
    pub wait_queue: Vec<WaitRequest>,
    pub reservations: Vec<StationReservation>,
    pub completed_count: u64,
    pub completions: Vec<CompletionRecord>,
    pub cancelled_count: u64,
    pub cancellations: Vec<CancellationRecord>,
    pub logs: Vec<SimLogEntry>,
}

/// Single authoritative S1–S10 simulation world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    scenario_id: String,
    scenario_title: String,
    room: RoomRect,
    obstacles: Vec<GridPos>,
    clock: TickManager,
    ids: UniqueIdsManager,
    workers: Vec<WorkerState>,
    stations: Vec<StationState>,
    #[serde(default)]
    storage_slots: Vec<StorageSlotState>,
    #[serde(default)]
    samples: Vec<SampleState>,
    #[serde(default)]
    reagent: Option<ReagentLedger>,
    reservations: ReservationManager,
    tasks: Vec<TaskRecord>,
    wait_queue: Vec<WaitRequest>,
    completions: Vec<CompletionRecord>,
    cancellations: Vec<CancellationRecord>,
    logs: Vec<SimLogEntry>,
    #[serde(default = "default_next_command_seq")]
    next_command_seq: u64,
    #[serde(default)]
    command_log: Vec<RecordedCommand>,
    #[serde(skip)]
    nav: NavigationGrid,
    #[serde(skip)]
    path_ws: ScratchSearchWorkspace,
}

impl World {
    /// Initializes a [`World`] from a validated S1–S10 [`ScenarioDef`].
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
            carried_sample: None,
            carried_reagent: 0,
        });
        for extra in scenario.extra_workers {
            workers.push(WorkerState {
                id: extra.id,
                name: extra.name,
                pos: extra.pos,
                pather: PawnPather::idle(),
                cur_job: None,
                cur_driver: None,
                carried_sample: None,
                carried_reagent: 0,
            });
        }

        let mut stations = Vec::with_capacity(1 + scenario.extra_stations.len());
        stations.push(StationState {
            id: scenario.station.id,
            name: scenario.station.name,
            footprint_pos: scenario.station.footprint_pos,
            interaction_pos: scenario.station.interaction_pos,
            default_check_duration_ticks: scenario.station.default_check_duration_ticks,
            default_auto_setup_ticks: scenario.station.default_auto_setup_ticks,
            default_auto_run_ticks: scenario.station.default_auto_run_ticks,
            autonomous_process: None,
            output_sample: None,
        });
        for extra_st in scenario.extra_stations {
            stations.push(StationState {
                id: extra_st.id,
                name: extra_st.name,
                footprint_pos: extra_st.footprint_pos,
                interaction_pos: extra_st.interaction_pos,
                default_check_duration_ticks: extra_st.default_check_duration_ticks,
                default_auto_setup_ticks: extra_st.default_auto_setup_ticks,
                default_auto_run_ticks: extra_st.default_auto_run_ticks,
                autonomous_process: None,
                output_sample: None,
            });
        }

        let storage_slots: Vec<StorageSlotState> = scenario
            .storage_slots
            .into_iter()
            .map(|s| StorageSlotState {
                id: s.id,
                name: s.name,
                pos: s.pos,
                interaction_pos: s.interaction_pos,
                reserved_for_sample: None,
            })
            .collect();

        let samples: Vec<SampleState> = scenario
            .samples
            .into_iter()
            .map(|smp| SampleState {
                id: smp.id,
                name: smp.name,
                home_slot: smp.home_slot,
                location: SampleLocation::StorageSlot {
                    slot_id: smp.home_slot,
                },
                owner_task: None,
                completed_stations: Vec::new(),
            })
            .collect();

        let reagent = scenario.reagent.as_ref().map(ReagentLedger::from_def);

        let mut world = Self {
            scenario_id: scenario.id,
            scenario_title: scenario.title,
            room: scenario.room,
            obstacles: scenario.obstacles,
            clock: TickManager::new(),
            ids: UniqueIdsManager::default(),
            workers,
            stations,
            storage_slots,
            samples,
            reagent,
            reservations: ReservationManager::default(),
            tasks: Vec::new(),
            wait_queue: Vec::new(),
            completions: Vec::new(),
            cancellations: Vec::new(),
            logs: vec![SimLogEntry {
                tick: SimTick(0),
                kind: "init".to_owned(),
                message: "世界初始化完成（准备接受实验指令）".to_owned(),
            }],
            next_command_seq: 1,
            command_log: Vec::new(),
            nav: NavigationGrid::default(),
            path_ws: ScratchSearchWorkspace::default(),
        };
        world.rebuild_nav_grid();

        for t in initial_tasks {
            let task_id = world.ids.alloc_task_id();
            let st_idx = world
                .station_idx(t.station_id)
                .expect("validated initial task station");
            let kind = if let Some(sample_id) = t.sample_id {
                let load = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_setup_ticks);
                let auto = t
                    .auto_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_run_ticks);
                let unload = t.unload_ticks.unwrap_or(1);
                TaskKind::SampleProcess {
                    sample_id,
                    load_ticks: load,
                    auto_ticks: auto,
                    unload_ticks: unload,
                    reagent_cost: t.reagent_cost,
                    source_station: None,
                    followup: t.followup,
                }
            } else if t.autonomous {
                let setup = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_setup_ticks);
                let auto = t
                    .auto_ticks
                    .unwrap_or(world.stations[st_idx].default_auto_run_ticks);
                TaskKind::AutonomousSelfCheck {
                    setup_ticks: setup,
                    auto_ticks: auto,
                }
            } else {
                let duration = t
                    .duration_ticks
                    .unwrap_or(world.stations[st_idx].default_check_duration_ticks);
                TaskKind::ManualCheck {
                    duration_ticks: duration,
                }
            };
            world.tasks.push(TaskRecord {
                id: task_id,
                station_id: t.station_id,
                kind,
                assigned_worker: t.assigned_worker,
                auto_claim: true,
                status: TaskStatus::Pending,
                created_tick: SimTick(0),
                cancel_requested: false,
                parent_task_id: None,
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

    /// Presentation-only sub-tick interpolation factor `[0.0, 1.0)` (`0.0` while paused).
    #[must_use]
    pub fn subtick_progress(&self) -> f32 {
        self.clock.subtick_progress()
    }

    /// Applies an external command atomically at `now_tick()`.
    /// Rejected commands never mutate world state or append to the command log.
    pub fn apply_command(&mut self, cmd: Command) -> CommandOutcome {
        let now = self.clock.ticks_game;
        let outcome = match cmd.clone() {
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
            Command::EnqueueAutonomousSelfCheck {
                station_id,
                setup_ticks,
                auto_ticks,
                assigned_worker,
            } => self.enqueue_autonomous_self_check(
                station_id,
                setup_ticks,
                auto_ticks,
                assigned_worker,
            ),
            Command::EnqueueSampleProcess {
                station_id,
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                assigned_worker,
                followup,
            } => self.enqueue_sample_process(
                station_id,
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                assigned_worker,
                followup,
            ),
            Command::RestockReagent { amount } => self.restock_reagent(amount),
            Command::RequestTask { worker_id, task_id } => self.request_task(worker_id, task_id),
            Command::CancelWaitRequest { request_id } => self.cancel_wait_request(request_id),
            Command::CancelTask { task_id } => self.cancel_task(task_id),
            Command::CancelJob { job_id } => self.cancel_job(job_id),
        };
        if !matches!(outcome, CommandOutcome::Rejected { .. }) {
            let seq = self.next_command_seq;
            self.next_command_seq = self.next_command_seq.saturating_add(1);
            self.command_log.push(RecordedCommand {
                seq,
                tick: now,
                command: cmd,
            });
        }
        outcome
    }

    fn worker_idx(&self, worker_id: WorkerId) -> Option<usize> {
        self.workers.iter().position(|w| w.id == worker_id)
    }

    fn station_idx(&self, station_id: StationId) -> Option<usize> {
        self.stations.iter().position(|s| s.id == station_id)
    }

    fn sample_idx(&self, sample_id: SampleId) -> Option<usize> {
        self.samples.iter().position(|s| s.id == sample_id)
    }

    fn slot_idx(&self, slot_id: StorageSlotId) -> Option<usize> {
        self.storage_slots.iter().position(|s| s.id == slot_id)
    }

    fn stranded_upstream_output(&self, t_idx: usize) -> Option<(StationId, SampleId)> {
        let TaskKind::SampleProcess {
            sample_id,
            source_station: Some(src_sid),
            ..
        } = self.tasks[t_idx].kind
        else {
            return None;
        };
        let si = self.station_idx(src_sid)?;
        if self.stations[si].output_sample == Some(sample_id) {
            Some((src_sid, sample_id))
        } else {
            None
        }
    }

    fn station_is_busy(&self, station_id: StationId) -> bool {
        self.reservations.is_reserved(station_id)
            || self.station_idx(station_id).is_some_and(|i| {
                let st = &self.stations[i];
                st.autonomous_process.is_some() || st.output_sample.is_some()
            })
    }

    fn rebuild_nav_grid(&mut self) {
        let blocked = self.blocked_cells();
        self.nav = NavigationGrid::from_blocked(self.room, &blocked);
    }

    fn blocked_cells(&self) -> Vec<GridPos> {
        let mut blocked = Vec::with_capacity(
            self.obstacles.len()
                + self.stations.len()
                + self.storage_slots.len()
                + usize::from(self.reagent.is_some()),
        );
        blocked.extend_from_slice(&self.obstacles);
        for st in &self.stations {
            blocked.push(st.footprint_pos);
        }
        for slot in &self.storage_slots {
            if slot.pos != slot.interaction_pos {
                blocked.push(slot.pos);
            }
        }
        if let Some(reag) = &self.reagent
            && reag.stock_pos != reag.interaction_pos
        {
            blocked.push(reag.stock_pos);
        }
        blocked
    }

    fn sample_pickup_pos(&self, sample_id: SampleId) -> Option<(GridPos, Option<StationId>)> {
        let smp = self.samples.get(self.sample_idx(sample_id)?)?;
        match smp.location {
            SampleLocation::StorageSlot { slot_id } => self
                .slot_idx(slot_id)
                .map(|i| (self.storage_slots[i].interaction_pos, None)),
            SampleLocation::StationOutput { station_id } => self
                .station_idx(station_id)
                .map(|i| (self.stations[i].interaction_pos, Some(station_id))),
            SampleLocation::CarriedBy { .. } | SampleLocation::InsideStation { .. } => None,
        }
    }

    fn enqueue_assigned_manual_check(
        &mut self,
        station_id: StationId,
        assigned_worker: Option<WorkerId>,
        duration_ticks: Option<u64>,
        auto_dispatch: bool,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let duration = duration_ticks.unwrap_or(self.stations[st_idx].default_check_duration_ticks);
        if duration == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: duration,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        let st_name = self.stations[st_idx].name.clone();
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
            cancel_requested: false,
            parent_task_id: None,
        });
        let assign_tag = assigned_worker.map_or_else(String::new, |w| format!(" · 指派 {w}"));
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增待办 {task_id}（人工检查 {st_name}，时长 {duration} ticks{assign_tag}）"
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

    fn enqueue_autonomous_self_check(
        &mut self,
        station_id: StationId,
        setup_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        assigned_worker: Option<WorkerId>,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let setup = setup_ticks.unwrap_or(self.stations[st_idx].default_auto_setup_ticks);
        if setup == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: setup,
                },
            };
        }
        let auto = auto_ticks.unwrap_or(self.stations[st_idx].default_auto_run_ticks);
        if auto == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration {
                    duration_ticks: auto,
                },
            };
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::AutonomousSelfCheck {
                setup_ticks: setup,
                auto_ticks: auto,
            },
            assigned_worker,
            auto_claim: true,
            status: TaskStatus::Pending,
            created_tick: now,
            cancel_requested: false,
            parent_task_id: None,
        });
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!("新增待办 {task_id}（设备自动自检：人工 {setup}t + 自动 {auto}t）"),
        });

        let started_job_id = self
            .arbitrate_work(now)
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn enqueue_sample_process(
        &mut self,
        station_id: StationId,
        sample_id: SampleId,
        load_ticks: Option<u64>,
        auto_ticks: Option<u64>,
        unload_ticks: Option<u64>,
        reagent_cost: u32,
        assigned_worker: Option<WorkerId>,
        followup: Option<FollowupStep>,
    ) -> CommandOutcome {
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        if self.sample_idx(sample_id).is_none() {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownSample { sample_id },
            };
        }
        if reagent_cost > 0 && self.reagent.is_none() {
            return CommandOutcome::Rejected {
                reason: RejectReason::NoReagentLedger,
            };
        }
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownWorker { worker_id: wid },
            };
        }
        let load = load_ticks.unwrap_or(self.stations[st_idx].default_auto_setup_ticks);
        let auto = auto_ticks.unwrap_or(self.stations[st_idx].default_auto_run_ticks);
        let unload = unload_ticks.unwrap_or(1);
        if load == 0 || auto == 0 || unload == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidDuration { duration_ticks: 0 },
            };
        }
        if let Some(f) = &followup {
            if self.station_idx(f.station_id).is_none() {
                return CommandOutcome::Rejected {
                    reason: RejectReason::UnknownStation {
                        station_id: f.station_id,
                    },
                };
            }
            if f.load_ticks == 0 || f.auto_ticks == 0 || f.unload_ticks == 0 {
                return CommandOutcome::Rejected {
                    reason: RejectReason::InvalidDuration { duration_ticks: 0 },
                };
            }
        }

        let now = self.clock.ticks_game;
        let task_id = self.ids.alloc_task_id();
        self.tasks.push(TaskRecord {
            id: task_id,
            station_id,
            kind: TaskKind::SampleProcess {
                sample_id,
                load_ticks: load,
                auto_ticks: auto,
                unload_ticks: unload,
                reagent_cost,
                source_station: None,
                followup,
            },
            assigned_worker,
            auto_claim: true,
            status: TaskStatus::Pending,
            created_tick: now,
            cancel_requested: false,
            parent_task_id: None,
        });
        let reag_desc = if reagent_cost > 0 {
            format!(" · 耗试剂 {reagent_cost}")
        } else {
            String::new()
        };
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "task_enqueued".to_owned(),
            message: format!(
                "新增样本任务 {task_id}（{sample_id} -> {station_id}：上机 {load}t + 自动 {auto}t + 卸载 {unload}t{reag_desc}）"
            ),
        });

        let started_job_id = self
            .arbitrate_work(now)
            .into_iter()
            .find(|(tid, _)| *tid == task_id)
            .map(|(_, jid)| jid);
        CommandOutcome::TaskEnqueued {
            task_id,
            started_job_id,
        }
    }

    fn restock_reagent(&mut self, amount: u32) -> CommandOutcome {
        if amount == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let Some(reag) = self.reagent.as_mut() else {
            return CommandOutcome::Rejected {
                reason: RejectReason::NoReagentLedger,
            };
        };
        if let Err(err) = reag.try_restock(amount) {
            let _ = err;
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let in_stock = reag.in_stock;
        let reservable = reag.reservable();
        let name = reag.name.clone();
        let now = self.clock.ticks_game;
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "reagent_restock".to_owned(),
            message: format!(
                "试剂补货 +{amount} 份 {name}（在库 {in_stock}，可预约 {reservable}）"
            ),
        });
        self.arbitrate_work(now);
        CommandOutcome::ReagentRestocked {
            amount,
            in_stock,
            reservable,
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

        let station_id = self.tasks[t_idx].station_id;
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        let worker_pos = self.workers[w_idx].pos;
        let st_inter = self.stations[st_idx].interaction_pos;
        if !self.nav.can_reach(worker_pos, st_inter) {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos: st_inter,
                },
            };
        }

        let now = self.clock.ticks_game;
        let request_id = self.ids.alloc_request_id();
        self.wait_queue.push(WaitRequest {
            id: request_id,
            worker_id,
            task_id,
            station_id,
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
        let is_sample_task = matches!(self.tasks[idx].kind, TaskKind::SampleProcess { .. });
        if self.tasks[idx].cancel_requested
            || matches!(self.tasks[idx].status, TaskStatus::Cancelling { .. })
        {
            return CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            };
        }

        match self.tasks[idx].status.clone() {
            TaskStatus::Completed { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCompleted { task_id },
            },
            TaskStatus::Cancelled { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelled { task_id },
            },
            TaskStatus::Cancelling { .. } => CommandOutcome::Rejected {
                reason: RejectReason::TaskAlreadyCancelling { task_id },
            },
            TaskStatus::AutonomousRunning { .. } => {
                if !is_sample_task {
                    let rem = self
                        .station_idx(station_id)
                        .and_then(|i| self.stations[i].autonomous_process.as_ref())
                        .map_or(0, |p| p.ticks_remaining);
                    return CommandOutcome::Rejected {
                        reason: RejectReason::AutonomousRunNotInterruptible {
                            task_id,
                            station_id,
                            ticks_remaining: rem,
                        },
                    };
                }
                // S8/S9 safe-return cancellation during non-interruptible device run
                self.tasks[idx].cancel_requested = true;
                self.tasks[idx].status = TaskStatus::Cancelling {
                    stage: "等待设备完成并安全回收样品".to_owned(),
                };
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "cancel_requested".to_owned(),
                    message: format!("任务 {task_id} 已请求取消：设备将在完成本次运行后强制取样归位（已投试剂不退）"),
                });
                CommandOutcome::CancelRequested {
                    task_id,
                    current_tick: now,
                }
            }
            TaskStatus::AwaitingUnload { .. } => {
                self.tasks[idx].cancel_requested = true;
                self.tasks[idx].status = TaskStatus::Cancelling {
                    stage: "安全卸载并归位样品".to_owned(),
                };
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "cancel_requested".to_owned(),
                    message: format!("任务 {task_id} 已请求取消：等待人员安全卸载样品并归位"),
                });
                self.arbitrate_work(now);
                CommandOutcome::CancelRequested {
                    task_id,
                    current_tick: now,
                }
            }
            TaskStatus::Pending => {
                self.wait_queue.retain(|r| r.task_id != task_id);
                if let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx) {
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].owner_task = Some(task_id);
                    }
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "安全卸载上游滞留样品并归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!(
                            "下游任务 {task_id} 已请求取消：保留安全卸载并归位 {src_sid} 上的滞留样本 {sample_id}"
                        ),
                    });
                    self.arbitrate_work(now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }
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
                    message: format!("待办任务 {task_id} 已取消（未占用物理资源）"),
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

                // For physical SampleLoad/SampleUnload jobs: check if worker is already holding material
                let is_unload = self.workers[w_idx]
                    .cur_job
                    .as_ref()
                    .is_some_and(|j| j.def_id.0 == JOB_DEF_SAMPLE_UNLOAD_RETURN);
                if is_unload {
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "正在卸载/送回样品归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!("任务 {task_id} 已请求取消：完成样品送回存储位后终结"),
                    });
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }

                let carrying_any = self.workers[w_idx].carried_sample.is_some()
                    || self.workers[w_idx].carried_reagent > 0;
                if is_sample_task && carrying_any {
                    self.begin_safe_return_from_load(idx, w_idx, now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
                    };
                }
                if is_sample_task
                    && !carrying_any
                    && let Some((src_sid, sample_id)) = self.stranded_upstream_output(idx)
                {
                    if let Some(old_job) = self.workers[w_idx].cur_job.take() {
                        self.workers[w_idx].pather.stop_dead();
                        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                            driver.ended = true;
                        }
                        self.workers[w_idx].cur_driver = None;
                        self.reservations.release_claimed_by(worker_id, old_job.id);
                        if old_job.reagent_reserved > 0
                            && let Some(reag) = self.reagent.as_mut()
                        {
                            reag.try_release_reservation(old_job.reagent_reserved)
                                .expect("valid reagent reservation on pre-pickup cancel");
                        }
                    }
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].owner_task = Some(task_id);
                    }
                    self.tasks[idx].cancel_requested = true;
                    self.tasks[idx].status = TaskStatus::Cancelling {
                        stage: "安全卸载上游滞留样品并归位".to_owned(),
                    };
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "cancel_requested".to_owned(),
                        message: format!(
                            "下游任务 {task_id} 已于取样前取消：释放目标工位并将卸载归位 {src_sid} 上的 {sample_id}"
                        ),
                    });
                    self.arbitrate_work(now);
                    return CommandOutcome::CancelRequested {
                        task_id,
                        current_tick: now,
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

    fn begin_safe_return_from_load(&mut self, t_idx: usize, w_idx: usize, now: SimTick) {
        let task_id = self.tasks[t_idx].id;
        let station_id = self.tasks[t_idx].station_id;
        let worker_id = self.workers[w_idx].id;

        if let Some(old_job) = self.workers[w_idx].cur_job.take() {
            self.workers[w_idx].pather.stop_dead();
            if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                driver.ended = true;
            }
            self.workers[w_idx].cur_driver = None;
            // Release station reservation immediately since sample wasn't loaded yet!
            self.reservations.release_claimed_by(worker_id, old_job.id);
            if old_job.reagent_reserved > 0
                && let Some(reag) = self.reagent.as_mut()
            {
                reag.try_release_reservation(old_job.reagent_reserved)
                    .expect("valid reagent reservation on safe return");
            }
        }

        self.tasks[t_idx].cancel_requested = true;
        self.tasks[t_idx].status = TaskStatus::Cancelling {
            stage: "安全退回手中样品/试剂".to_owned(),
        };

        let has_stranded_upstream = self.stranded_upstream_output(t_idx).is_some();
        if self.workers[w_idx].carried_sample.is_none() && !has_stranded_upstream {
            for smp in &mut self.samples {
                if smp.owner_task == Some(task_id) {
                    smp.owner_task = None;
                }
            }
        }

        let mut toils = Vec::new();
        if let Some(smp_id) = self.workers[w_idx].carried_sample
            && let Some(s_idx) = self.sample_idx(smp_id)
        {
            let home_slot = self.samples[s_idx].home_slot;
            if let Some(sl_idx) = self.slot_idx(home_slot) {
                let home_pos = self.storage_slots[sl_idx].interaction_pos;
                toils.push(Toil {
                    debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
                    complete_mode: ToilCompleteMode::PatherArrival,
                    default_duration: 0,
                    target_station: station_id,
                    target_pos: Some(home_pos),
                    action: ToilAction::None,
                });
                toils.push(Toil {
                    debug_name: TOIL_PLACE_SAMPLE.to_owned(),
                    complete_mode: ToilCompleteMode::Instant,
                    default_duration: 0,
                    target_station: station_id,
                    target_pos: Some(home_pos),
                    action: ToilAction::PlaceSampleHome {
                        sample_id: smp_id,
                        slot_id: home_slot,
                    },
                });
            }
        }
        let carried_reag = self.workers[w_idx].carried_reagent;
        if carried_reag > 0
            && let Some(reag) = &self.reagent
        {
            let r_pos = reag.interaction_pos;
            toils.push(Toil {
                debug_name: TOIL_GOTO_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_RETURN_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::ReturnReagent {
                    amount: carried_reag,
                },
            });
        }

        let job_id = self.ids.alloc_job_id();
        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAFE_RETURN.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: 0,
            start_tick: now,
            sample_id: self.workers[w_idx].carried_sample,
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "cancel_requested".to_owned(),
            message: format!(
                "任务 {task_id} 已请求取消：设备已释放，{worker_id} 正在安全退回携带物料"
            ),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
            self.arbitrate_work(now);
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
        if let Some(task_id) = self.workers[w_idx].cur_job.as_ref().and_then(|j| j.task_id)
            && self
                .tasks
                .iter()
                .any(|t| t.id == task_id && matches!(t.kind, TaskKind::SampleProcess { .. }))
        {
            return self.cancel_task(task_id);
        }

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
        let Some(st_idx) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        let duration = duration_ticks.unwrap_or(self.stations[st_idx].default_check_duration_ticks);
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
        if let Some(proc) = &self.stations[st_idx].autonomous_process {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationRunningAutonomous {
                    station_id,
                    task_id: proc.task_id,
                },
            };
        }
        if let Some(smp_id) = self.stations[st_idx].output_sample {
            return CommandOutcome::Rejected {
                reason: RejectReason::StationOutputOccupied {
                    station_id,
                    sample_id: smp_id,
                },
            };
        }

        let worker_pos = self.workers[w_idx].pos;
        let interaction_pos = self.stations[st_idx].interaction_pos;
        let Some(steps) = self
            .nav
            .find_path(&mut self.path_ws.0, worker_pos, interaction_pos)
        else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnreachableInteractionPos {
                    worker_pos,
                    interaction_pos,
                },
            };
        };

        let now = self.clock.ticks_game;
        let (job_id, expected_end_tick) = self.launch_task_job(
            w_idx,
            station_id,
            None,
            TaskKind::ManualCheck {
                duration_ticks: duration,
            },
            steps,
            now,
        );
        CommandOutcome::Accepted {
            job_id,
            start_tick: now,
            expected_end_tick,
        }
    }

    fn launch_task_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: Option<TaskId>,
        kind: TaskKind,
        steps: Vec<GridPos>,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_name = self.stations[st_idx].name.clone();
        let st_inter = self.stations[st_idx].interaction_pos;

        if let TaskKind::SampleProcess {
            sample_id,
            load_ticks,
            auto_ticks,
            unload_ticks,
            reagent_cost,
            ..
        } = kind
        {
            return self.launch_sample_load_job(
                w_idx,
                station_id,
                task_id.expect("sample process always has task_id"),
                sample_id,
                load_ticks,
                auto_ticks,
                unload_ticks,
                reagent_cost,
                now,
            );
        }

        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let walk_ticks = steps.len() as u64;
        let job_id = self.ids.alloc_job_id();

        let (def_id, work_toil_name, work_ticks, extra_auto) = match kind {
            TaskKind::ManualCheck { duration_ticks } => (
                JobDefId(JOB_DEF_MANUAL_CHECK.to_owned()),
                TOIL_MANUAL_CHECK.to_owned(),
                duration_ticks,
                0,
            ),
            TaskKind::AutonomousSelfCheck {
                setup_ticks,
                auto_ticks,
            } => (
                JobDefId(JOB_DEF_AUTONOMOUS_SETUP.to_owned()),
                TOIL_AUTONOMOUS_SETUP.to_owned(),
                setup_ticks,
                auto_ticks,
            ),
            TaskKind::SampleProcess { .. } => unreachable!(),
        };

        let job = Job {
            id: job_id,
            def_id,
            task_id,
            target_station: station_id,
            walk_ticks,
            duration_ticks: work_ticks,
            start_tick: now,
            sample_id: None,
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: walk_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
            Toil {
                debug_name: work_toil_name,
                complete_mode: ToilCompleteMode::Delay,
                default_duration: work_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
        ];
        let mut driver = JobDriver::start(&job, toils);
        if steps.is_empty() {
            self.workers[w_idx].pather.stop_dead();
            let _ = driver.advance_to_next_toil(now);
        } else {
            self.workers[w_idx].pather.start_path(st_inter, steps);
        }

        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, task_id, now);
        debug_assert!(reserved, "launch_task_job called while station reserved");

        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);

        let expected_end_tick = SimTick(
            now.0
                .saturating_add(walk_ticks)
                .saturating_add(work_ticks)
                .saturating_add(extra_auto),
        );
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        let phase_desc = if extra_auto > 0 {
            format!("启动 {work_ticks} + 自动 {extra_auto}")
        } else {
            format!("检查 {work_ticks}")
        };
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "job_start".to_owned(),
            message: if walk_ticks == 0 {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 就地开始操作 {st_name}（{job_id}, {phase_desc} ticks，预计 t={expected_end_tick} 完成）"
                )
            } else {
                format!(
                    "{task_prefix}{worker_name}({worker_id}) 预约并出发前往 {st_name} 操作位 ({},{})（{job_id}, 步行 {walk_ticks} + {phase_desc} ticks，预计 t={expected_end_tick} 完成）",
                    st_inter.x, st_inter.y
                )
            },
        });
        (job_id, expected_end_tick)
    }

    #[allow(clippy::too_many_arguments)]
    fn launch_sample_load_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        task_id: TaskId,
        sample_id: SampleId,
        load_ticks: u64,
        auto_ticks: u64,
        unload_ticks: u64,
        reagent_cost: u32,
        now: SimTick,
    ) -> (JobId, SimTick) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_inter = self.stations[st_idx].interaction_pos;
        let st_name = self.stations[st_idx].name.clone();
        let (pickup_pos, from_station_out) = self
            .sample_pickup_pos(sample_id)
            .expect("verified sample pickup pos");

        if let Some(s_idx) = self.sample_idx(sample_id) {
            self.samples[s_idx].owner_task = Some(task_id);
        }
        if reagent_cost > 0
            && let Some(reag) = self.reagent.as_mut()
        {
            reag.try_reserve(reagent_cost)
                .expect("verified reservable reagent");
        }

        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, Some(task_id), now);
        debug_assert!(reserved, "launch_sample_load_job called while station busy");

        let mut toils = Vec::new();
        if reagent_cost > 0
            && let Some(reag) = &self.reagent
        {
            let r_pos = reag.interaction_pos;
            toils.push(Toil {
                debug_name: TOIL_GOTO_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_PICKUP_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(r_pos),
                action: ToilAction::PickupReagent {
                    amount: reagent_cost,
                },
            });
        }
        toils.push(Toil {
            debug_name: TOIL_GOTO_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(pickup_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(pickup_pos),
            action: ToilAction::PickupSample {
                sample_id,
                from_station_output: from_station_out,
            },
        });
        toils.push(Toil {
            debug_name: TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station_id,
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_LOAD_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: load_ticks,
            target_station: station_id,
            target_pos: Some(st_inter),
            action: ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                consume_reagent: reagent_cost,
            },
        });

        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAMPLE_LOAD.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: load_ticks,
            start_tick: now,
            sample_id: Some(sample_id),
            reagent_reserved: reagent_cost,
            reagent_cost,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "sample_job_start".to_owned(),
            message: format!(
                "[{task_id}] {worker_name}({worker_id}) 出发取样 {sample_id} -> {st_name}（{job_id}, 上机 {load_ticks}t + 自动 {auto_ticks}t + 卸载 {unload_ticks}t）"
            ),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
        }
        (
            job_id,
            SimTick(now.0.saturating_add(load_ticks).saturating_add(auto_ticks)),
        )
    }

    fn launch_sample_unload_job(
        &mut self,
        w_idx: usize,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        unload_ticks: u64,
        now: SimTick,
    ) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let st_idx = self.station_idx(station_id).expect("valid station");
        let st_inter = self.stations[st_idx].interaction_pos;
        let st_name = self.stations[st_idx].name.clone();
        let s_idx = self.sample_idx(sample_id).expect("valid sample");
        let home_slot = self.samples[s_idx].home_slot;
        let home_pos =
            self.storage_slots[self.slot_idx(home_slot).expect("valid slot")].interaction_pos;

        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, Some(task_id), now);
        debug_assert!(
            reserved,
            "launch_sample_unload_job called while station reserved"
        );

        let toils = vec![
            Toil {
                debug_name: TOIL_GOTO_INTERACTION.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::None,
            },
            Toil {
                debug_name: TOIL_UNLOAD_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Delay,
                default_duration: unload_ticks,
                target_station: station_id,
                target_pos: Some(st_inter),
                action: ToilAction::UnloadSampleFromOutput {
                    sample_id,
                    station_id,
                },
            },
            Toil {
                debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::None,
            },
            Toil {
                debug_name: TOIL_PLACE_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station_id,
                target_pos: Some(home_pos),
                action: ToilAction::PlaceSampleHome {
                    sample_id,
                    slot_id: home_slot,
                },
            },
        ];

        let job = Job {
            id: job_id,
            def_id: JobDefId(JOB_DEF_SAMPLE_UNLOAD_RETURN.to_owned()),
            task_id: Some(task_id),
            target_station: station_id,
            walk_ticks: 0,
            duration_ticks: unload_ticks,
            start_tick: now,
            sample_id: Some(sample_id),
            reagent_reserved: 0,
            reagent_cost: 0,
        };
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        self.logs.push(SimLogEntry {
            tick: now,
            kind: "unload_start".to_owned(),
            message: format!("[{task_id}] {worker_name}({worker_id}) 前往 {st_name} 卸载 {sample_id} 并送回 {home_slot}"),
        });
        if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
        }
    }

    fn execute_toil_action(&mut self, w_idx: usize, action: ToilAction, now: SimTick) -> bool {
        let mut station_freed = false;
        let worker_id = self.workers[w_idx].id;
        match action {
            ToilAction::None => {}
            ToilAction::PickupReagent { amount } => {
                if let Some(reag) = self.reagent.as_mut() {
                    reag.try_pickup_reserved(amount)
                        .expect("valid reagent reservation for pickup");
                }
                if let Some(job) = self.workers[w_idx].cur_job.as_mut() {
                    job.reagent_reserved = job
                        .reagent_reserved
                        .checked_sub(amount)
                        .expect("job reagent_reserved >= pickup amount");
                }
                self.workers[w_idx].carried_reagent = self.workers[w_idx]
                    .carried_reagent
                    .checked_add(amount)
                    .expect("worker carried_reagent overflow");
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "pickup_reagent".to_owned(),
                    message: format!("{worker_id} 已领取 {amount} 份试剂进入随身携行量"),
                });
            }
            ToilAction::ReturnReagent { amount } => {
                self.workers[w_idx].carried_reagent = self.workers[w_idx]
                    .carried_reagent
                    .checked_sub(amount)
                    .expect("worker carried_reagent >= return amount");
                if let Some(reag) = self.reagent.as_mut() {
                    reag.try_return_carried(amount)
                        .expect("valid carried reagent return");
                }
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "return_reagent".to_owned(),
                    message: format!("{worker_id} 已安全退回 {amount} 份未投料试剂至库存"),
                });
            }
            ToilAction::PickupSample {
                sample_id,
                from_station_output,
            } => {
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::CarriedBy { worker_id };
                }
                self.workers[w_idx].carried_sample = Some(sample_id);
                if let Some(src_sid) = from_station_output
                    && let Some(src_idx) = self.station_idx(src_sid)
                    && self.stations[src_idx].output_sample == Some(sample_id)
                {
                    self.stations[src_idx].output_sample = None;
                    station_freed = true;
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "station_output_cleared".to_owned(),
                        message: format!(
                            "{worker_id} 从 {src_sid} 拿取 {sample_id}，{src_sid} 输出位释放"
                        ),
                    });
                }
            }
            ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                consume_reagent,
            } => {
                self.workers[w_idx].carried_sample = None;
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::InsideStation { station_id };
                }
                if consume_reagent > 0 {
                    self.workers[w_idx].carried_reagent = self.workers[w_idx]
                        .carried_reagent
                        .checked_sub(consume_reagent)
                        .expect("worker carried_reagent >= consume_reagent");
                    if let Some(reag) = self.reagent.as_mut() {
                        reag.try_consume_carried(consume_reagent)
                            .expect("valid carried reagent consume");
                    }
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "reagent_consumed".to_owned(),
                        message: format!(
                            "{worker_id} 向 {station_id} 投料消耗 {consume_reagent} 份试剂"
                        ),
                    });
                }
            }
            ToilAction::UnloadSampleFromOutput {
                sample_id,
                station_id,
            } => {
                if let Some(st_idx) = self.station_idx(station_id)
                    && self.stations[st_idx].output_sample == Some(sample_id)
                {
                    self.stations[st_idx].output_sample = None;
                }
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::CarriedBy { worker_id };
                }
                self.workers[w_idx].carried_sample = Some(sample_id);
                // Release station reservation IMMEDIATELY upon picking sample off the station output!
                if let Some(job_id) = self.workers[w_idx].cur_job.as_ref().map(|j| j.id) {
                    self.reservations.release_claimed_by(worker_id, job_id);
                }
                station_freed = true;
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "sample_unloaded".to_owned(),
                    message: format!(
                        "{worker_id} 已从 {station_id} 拿起完成样本 {sample_id}，设备已释放"
                    ),
                });
            }
            ToilAction::PlaceSampleHome { sample_id, slot_id } => {
                self.workers[w_idx].carried_sample = None;
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::StorageSlot { slot_id };
                }
            }
        }
        station_freed
    }

    fn settle_instant_and_zero_walk_toils(
        &mut self,
        w_idx: usize,
        now: SimTick,
    ) -> Option<JobCondition> {
        loop {
            let cur_toil = {
                let Some(driver) = self.workers[w_idx].cur_driver.as_ref() else {
                    return Some(JobCondition::Succeeded);
                };
                driver.cur_toil().cloned()
            };
            let Some(toil) = cur_toil else {
                return Some(JobCondition::Succeeded);
            };
            match toil.complete_mode {
                ToilCompleteMode::Delay => {
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                        driver.toil_started_tick = now;
                    }
                    return None;
                }
                ToilCompleteMode::Instant => {
                    let act = toil.action;
                    let _ = self.execute_toil_action(w_idx, act, now);
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut()
                        && let Some(cond) = driver.advance_to_next_toil(now)
                    {
                        return Some(cond);
                    }
                }
                ToilCompleteMode::PatherArrival => {
                    let dest = toil.target_pos.unwrap_or_else(|| {
                        self.stations[self
                            .station_idx(toil.target_station)
                            .expect("valid station")]
                        .interaction_pos
                    });
                    let pos = self.workers[w_idx].pos;
                    if pos == dest {
                        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut()
                            && let Some(cond) = driver.advance_to_next_toil(now)
                        {
                            return Some(cond);
                        }
                        continue;
                    }
                    let Some(steps) = self.nav.find_path(&mut self.path_ws.0, pos, dest) else {
                        return Some(JobCondition::ErroredPather);
                    };
                    self.workers[w_idx].pather.start_path(dest, steps);
                    return None;
                }
            }
        }
    }

    fn can_claim_sample_task(
        &self,
        worker_pos: GridPos,
        station_id: StationId,
        sample_id: SampleId,
        reagent_cost: u32,
        source_station: Option<StationId>,
    ) -> Result<(), TaskBlockReason> {
        if self.station_is_busy(station_id) {
            if source_station.is_none()
                && let Some(st_idx) = self.station_idx(station_id)
                && let Some(blocking_smp) = self.stations[st_idx].output_sample
            {
                return Err(TaskBlockReason::StationOutputBlocked {
                    station_id,
                    blocking_sample: blocking_smp,
                });
            }
            if source_station.is_some() {
                return Err(TaskBlockReason::DownstreamStationBusy { station_id });
            }
            return Err(TaskBlockReason::StationBusy { station_id });
        }

        let Some(s_idx) = self.sample_idx(sample_id) else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };
        let smp = &self.samples[s_idx];
        if smp.owner_task.is_some() {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        }
        let pickup_pos = match (source_station, smp.location) {
            (Some(src), SampleLocation::StationOutput { station_id: loc_st }) if src == loc_st => {
                self.station_idx(src)
                    .map(|i| self.stations[i].interaction_pos)
            }
            (None, SampleLocation::StorageSlot { slot_id }) => self
                .slot_idx(slot_id)
                .map(|i| self.storage_slots[i].interaction_pos),
            _ => None,
        };
        let Some(pickup_pos) = pickup_pos else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };

        if reagent_cost > 0 {
            let reservable = self.reagent.as_ref().map_or(0, ReagentLedger::reservable);
            if reservable < reagent_cost {
                return Err(TaskBlockReason::MissingReagent {
                    required: reagent_cost,
                    reservable,
                });
            }
        }

        let st_inter =
            self.stations[self.station_idx(station_id).expect("valid station")].interaction_pos;
        let mut cursor = worker_pos;
        if reagent_cost > 0 {
            let Some(reag) = &self.reagent else {
                return Err(TaskBlockReason::Unreachable);
            };
            if !self.nav.can_reach(cursor, reag.interaction_pos) {
                return Err(TaskBlockReason::Unreachable);
            }
            cursor = reag.interaction_pos;
        }
        if !self.nav.can_reach(cursor, pickup_pos) || !self.nav.can_reach(pickup_pos, st_inter) {
            return Err(TaskBlockReason::Unreachable);
        }
        Ok(())
    }

    fn compute_task_blocks(&self) -> Vec<TaskBlockInfo> {
        let mut out = Vec::new();
        let probe_pos = self.workers[0].pos;
        for t in &self.tasks {
            if !matches!(t.status, TaskStatus::Pending) {
                continue;
            }
            match &t.kind {
                TaskKind::SampleProcess {
                    sample_id,
                    reagent_cost,
                    source_station,
                    ..
                } => {
                    let worker_pos = t
                        .assigned_worker
                        .and_then(|wid| self.worker_idx(wid))
                        .map_or(probe_pos, |i| self.workers[i].pos);
                    if let Err(reason) = self.can_claim_sample_task(
                        worker_pos,
                        t.station_id,
                        *sample_id,
                        *reagent_cost,
                        *source_station,
                    ) {
                        out.push(TaskBlockInfo {
                            task_id: t.id,
                            reason,
                        });
                    }
                }
                TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                    if self.station_is_busy(t.station_id) {
                        if let Some(st_idx) = self.station_idx(t.station_id)
                            && let Some(blocking_smp) = self.stations[st_idx].output_sample
                        {
                            out.push(TaskBlockInfo {
                                task_id: t.id,
                                reason: TaskBlockReason::StationOutputBlocked {
                                    station_id: t.station_id,
                                    blocking_sample: blocking_smp,
                                },
                            });
                        } else {
                            out.push(TaskBlockInfo {
                                task_id: t.id,
                                reason: TaskBlockReason::StationBusy {
                                    station_id: t.station_id,
                                },
                            });
                        }
                    }
                }
            }
        }
        out
    }

    fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut granted = self.grant_station_requests(now);
        self.dispatch_awaiting_unloads(now);
        let added = self.refresh_worker_requests(now);
        if added {
            granted.extend(self.grant_station_requests(now));
        }
        granted
    }

    fn dispatch_awaiting_unloads(&mut self, now: SimTick) {
        let candidates: Vec<(usize, TaskId, StationId, SampleId, u64)> = self
            .tasks
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                let TaskKind::SampleProcess {
                    sample_id,
                    unload_ticks,
                    source_station,
                    ..
                } = t.kind
                else {
                    return None;
                };
                if self
                    .workers
                    .iter()
                    .any(|w| w.cur_job.as_ref().and_then(|j| j.task_id) == Some(t.id))
                {
                    return None;
                }
                let unload_st_id = if matches!(t.status, TaskStatus::AwaitingUnload { .. }) {
                    t.station_id
                } else if t.cancel_requested && matches!(t.status, TaskStatus::Cancelling { .. }) {
                    if self
                        .station_idx(t.station_id)
                        .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    {
                        t.station_id
                    } else if let Some(src) = source_station
                        && self
                            .station_idx(src)
                            .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    {
                        src
                    } else {
                        return None;
                    }
                } else {
                    return None;
                };
                if self
                    .station_idx(unload_st_id)
                    .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    && !self.reservations.is_reserved(unload_st_id)
                {
                    Some((idx, t.id, unload_st_id, sample_id, unload_ticks))
                } else {
                    None
                }
            })
            .collect();

        for (t_idx, task_id, st_id, sample_id, unload_ticks) in candidates {
            if self.reservations.is_reserved(st_id) {
                continue;
            }
            let st_inter =
                self.stations[self.station_idx(st_id).expect("valid station")].interaction_pos;
            let Some(s_idx) = self.sample_idx(sample_id) else {
                continue;
            };
            let home_slot = self.samples[s_idx].home_slot;
            let Some(sl_idx) = self.slot_idx(home_slot) else {
                continue;
            };
            let home_pos = self.storage_slots[sl_idx].interaction_pos;
            if !self.nav.can_reach(st_inter, home_pos) {
                continue;
            }
            let candidate_workers: Vec<(bool, WorkerId, usize, GridPos)> = self
                .workers
                .iter()
                .enumerate()
                .filter(|(_, w)| w.cur_job.is_none())
                .filter_map(|(w_idx, w)| {
                    let wait_req = self.wait_queue.iter().find(|r| r.worker_id == w.id);
                    // Allow drafting a waiting worker only when their waited station is blocked/busy
                    // (otherwise grant_station_requests would have already served them).
                    if let Some(req) = wait_req
                        && !self.station_is_busy(req.station_id)
                    {
                        return None;
                    }
                    if !self.nav.can_reach(w.pos, st_inter) {
                        return None;
                    }
                    Some((wait_req.is_some(), w.id, w_idx, w.pos))
                })
                .collect();
            let mut idle_workers: Vec<(bool, u64, WorkerId, usize)> = candidate_workers
                .into_iter()
                .filter_map(|(in_wait, wid, w_idx, wpos)| {
                    self.nav
                        .find_path(&mut self.path_ws.0, wpos, st_inter)
                        .map(|steps| (in_wait, steps.len() as u64, wid, w_idx))
                })
                .collect();
            idle_workers.sort_by_key(|(in_wait, dist, wid, _)| (*in_wait, *dist, *wid));
            let Some((drafted_from_wait, _, w_id, w_idx)) = idle_workers.first().copied() else {
                continue;
            };
            if drafted_from_wait {
                self.wait_queue.retain(|r| r.worker_id != w_id);
            }
            self.launch_sample_unload_job(w_idx, task_id, st_id, sample_id, unload_ticks, now);
            let job_id = self.workers[w_idx]
                .cur_job
                .as_ref()
                .map_or(JobId(0), |j| j.id);
            if !self.tasks[t_idx].cancel_requested && job_id.0 != 0 {
                self.tasks[t_idx].status = TaskStatus::InProgress {
                    worker_id: w_id,
                    job_id,
                    started_tick: now,
                };
            }
        }
    }

    fn grant_station_requests(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut granted = Vec::new();
        let mut idx = 0;

        while idx < self.wait_queue.len() {
            let req = self.wait_queue[idx].clone();
            if self.station_is_busy(req.station_id) {
                idx += 1;
                continue;
            }
            let Some(w_idx) = self.worker_idx(req.worker_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            if self.workers[w_idx].cur_job.is_some() {
                idx += 1;
                continue;
            }
            let Some(t_idx) = self.tasks.iter().position(|t| t.id == req.task_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            if !matches!(self.tasks[t_idx].status, TaskStatus::Pending) {
                self.wait_queue.remove(idx);
                continue;
            }
            if let Some(assigned) = self.tasks[t_idx].assigned_worker
                && assigned != req.worker_id
            {
                self.wait_queue.remove(idx);
                continue;
            }

            let kind = self.tasks[t_idx].kind.clone();
            if let TaskKind::SampleProcess {
                sample_id,
                reagent_cost,
                source_station,
                ..
            } = kind
            {
                if self
                    .can_claim_sample_task(
                        self.workers[w_idx].pos,
                        req.station_id,
                        sample_id,
                        reagent_cost,
                        source_station,
                    )
                    .is_err()
                {
                    self.wait_queue.remove(idx);
                    continue;
                }
                self.wait_queue.remove(idx);
                let (job_id, _) = self.launch_task_job(
                    w_idx,
                    req.station_id,
                    Some(req.task_id),
                    kind,
                    Vec::new(),
                    now,
                );
                self.tasks[t_idx].status = TaskStatus::InProgress {
                    worker_id: req.worker_id,
                    job_id,
                    started_tick: now,
                };
                self.wait_queue.retain(|r| r.task_id != req.task_id);
                granted.push((req.task_id, job_id));
                continue;
            }

            let worker_pos = self.workers[w_idx].pos;
            let st_inter = self.stations[self.station_idx(req.station_id).expect("valid station")]
                .interaction_pos;
            let Some(steps) = self
                .nav
                .find_path(&mut self.path_ws.0, worker_pos, st_inter)
            else {
                self.wait_queue.remove(idx);
                continue;
            };

            self.wait_queue.remove(idx);
            let (job_id, _) =
                self.launch_task_job(w_idx, req.station_id, Some(req.task_id), kind, steps, now);
            self.tasks[t_idx].status = TaskStatus::InProgress {
                worker_id: req.worker_id,
                job_id,
                started_tick: now,
            };
            self.wait_queue.retain(|r| r.task_id != req.task_id);
            granted.push((req.task_id, job_id));
        }
        granted
    }

    fn refresh_worker_requests(&mut self, now: SimTick) -> bool {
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
            let mut candidate: Option<(TaskId, StationId)> = None;
            for t in &self.tasks {
                if !matches!(t.status, TaskStatus::Pending)
                    || !t.auto_claim
                    || targeted_tasks.contains(&t.id)
                    || (t.assigned_worker.is_some() && t.assigned_worker != Some(worker_id))
                {
                    continue;
                }
                match &t.kind {
                    TaskKind::SampleProcess {
                        sample_id,
                        reagent_cost,
                        source_station,
                        ..
                    } => {
                        if self
                            .can_claim_sample_task(
                                worker_pos,
                                t.station_id,
                                *sample_id,
                                *reagent_cost,
                                *source_station,
                            )
                            .is_ok()
                        {
                            candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                    TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                        let Some(st_idx) = self.station_idx(t.station_id) else {
                            continue;
                        };
                        let st_inter = self.stations[st_idx].interaction_pos;
                        if self.nav.can_reach(worker_pos, st_inter) {
                            candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                }
            }
            if let Some((task_id, station_id)) = candidate {
                let req_id = self.ids.alloc_request_id();
                targeted_tasks.insert(task_id);
                self.wait_queue.push(WaitRequest {
                    id: req_id,
                    worker_id,
                    task_id,
                    station_id,
                    submitted_tick: now,
                });
                added = true;
            }
        }
        // Phase 2 (anti-deadlock): if an idle worker is stalled waiting on a busy station
        // while another station is FREE and has an immediately claimable Pending task,
        // release the stalled WaitRequest and switch to the ready task so downstream/parallel
        // stations never starve when all workers are parked in wait_queue.
        let mut stalled_workers: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.cur_job.is_none()
                    && self
                        .wait_queue
                        .iter()
                        .any(|r| r.worker_id == w.id && self.station_is_busy(r.station_id))
            })
            .map(|(idx, w)| (w.id, idx))
            .collect();
        stalled_workers.sort_by_key(|(wid, _)| *wid);

        for (worker_id, w_idx) in stalled_workers {
            let worker_pos = self.workers[w_idx].pos;
            let mut ready_candidate: Option<(TaskId, StationId)> = None;
            for t in &self.tasks {
                if !matches!(t.status, TaskStatus::Pending)
                    || !t.auto_claim
                    || targeted_tasks.contains(&t.id)
                    || (t.assigned_worker.is_some() && t.assigned_worker != Some(worker_id))
                    || self.station_is_busy(t.station_id)
                {
                    continue;
                }
                match &t.kind {
                    TaskKind::SampleProcess {
                        sample_id,
                        reagent_cost,
                        source_station,
                        ..
                    } => {
                        if self
                            .can_claim_sample_task(
                                worker_pos,
                                t.station_id,
                                *sample_id,
                                *reagent_cost,
                                *source_station,
                            )
                            .is_ok()
                        {
                            ready_candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                    TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                        let Some(st_idx) = self.station_idx(t.station_id) else {
                            continue;
                        };
                        let st_inter = self.stations[st_idx].interaction_pos;
                        if self.nav.can_reach(worker_pos, st_inter) {
                            ready_candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                }
            }
            if let Some((task_id, station_id)) = ready_candidate {
                self.wait_queue.retain(|r| r.worker_id != worker_id);
                let req_id = self.ids.alloc_request_id();
                targeted_tasks.insert(task_id);
                self.wait_queue.push(WaitRequest {
                    id: req_id,
                    worker_id,
                    task_id,
                    station_id,
                    submitted_tick: now,
                });
                added = true;
            }
        }
        added
    }

    /// Advances unattended autonomous processes across all stations in deterministic `StationId` order.
    fn tick_autonomous_stations(&mut self, now: SimTick) -> bool {
        let mut freed = false;
        let mut order: Vec<(StationId, usize)> = self
            .stations
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(sid, _)| *sid);

        for (station_id, st_idx) in order {
            let Some(proc) = self.stations[st_idx].autonomous_process.as_mut() else {
                continue;
            };
            if now <= proc.auto_start_tick {
                continue;
            }
            proc.ticks_remaining = proc.ticks_remaining.saturating_sub(1);
            proc.ticks_spent = proc.ticks_spent.saturating_add(1);
            if proc.ticks_remaining > 0 {
                continue;
            }

            let done = self.stations[st_idx]
                .autonomous_process
                .take()
                .expect("autonomous_process checked Some");
            let st_name = self.stations[st_idx].name.clone();

            if let Some(sample_id) = done.sample_id {
                self.stations[st_idx].output_sample = Some(sample_id);
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::StationOutput { station_id };
                }

                let t_idx = self.tasks.iter().position(|t| t.id == done.task_id);
                let followup_opt = t_idx.and_then(|ti| match &self.tasks[ti].kind {
                    TaskKind::SampleProcess { followup, .. } => followup.clone(),
                    _ => None,
                });
                let cancel_req = t_idx.is_some_and(|ti| self.tasks[ti].cancel_requested);

                if !cancel_req && let Some(next_step) = followup_opt {
                    if let Some(ti) = t_idx {
                        self.tasks[ti].status = TaskStatus::Completed {
                            worker_id: done.started_by,
                            job_id: done.setup_job_id,
                            completed_tick: now,
                        };
                    }
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].completed_stations.push(station_id);
                        self.samples[s_idx].owner_task = None;
                    }
                    self.completions.push(CompletionRecord {
                        job_id: done.setup_job_id,
                        task_id: Some(done.task_id),
                        worker_id: done.started_by,
                        station_id,
                        start_tick: done.task_start_tick,
                        completed_tick: now,
                        walk_ticks: done.walk_ticks,
                        duration_ticks: done.setup_ticks,
                        auto_ticks: done.total_auto_ticks,
                    });
                    // Step A completion unlocks exactly one downstream Step B task!
                    let next_task_id = self.ids.alloc_task_id();
                    self.tasks.push(TaskRecord {
                        id: next_task_id,
                        station_id: next_step.station_id,
                        kind: TaskKind::SampleProcess {
                            sample_id,
                            load_ticks: next_step.load_ticks,
                            auto_ticks: next_step.auto_ticks,
                            unload_ticks: next_step.unload_ticks,
                            reagent_cost: next_step.reagent_cost,
                            source_station: Some(station_id),
                            followup: None,
                        },
                        assigned_worker: None,
                        auto_claim: true,
                        status: TaskStatus::Pending,
                        created_tick: now,
                        cancel_requested: false,
                        parent_task_id: Some(done.task_id),
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "step_unlocked".to_owned(),
                        message: format!(
                            "[{task}] {st_name}({station_id}) 工序完成（{sample_id} 滞留输出位），已解锁下游工序 [{next_task_id}] -> {next_st}",
                            task = done.task_id,
                            next_st = next_step.station_id
                        ),
                    });
                    freed = true;
                } else {
                    if let Some(ti) = t_idx {
                        if cancel_req {
                            self.tasks[ti].status = TaskStatus::Cancelling {
                                stage: "等待卸载并归位样品".to_owned(),
                            };
                        } else {
                            self.tasks[ti].status = TaskStatus::AwaitingUnload {
                                station_id,
                                sample_id,
                                ready_tick: now,
                            };
                        }
                    }
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "sample_ready".to_owned(),
                        message: format!(
                            "[{}] {st_name} 运行结束，{sample_id} 停留输出位等待取回（设备保持占位）",
                            done.task_id
                        ),
                    });
                    freed = true;
                }
                continue;
            }

            // Sampleless S6 autonomous process completes and immediately releases station
            if let Some(task) = self.tasks.iter_mut().find(|t| t.id == done.task_id) {
                task.status = TaskStatus::Completed {
                    worker_id: done.started_by,
                    job_id: done.setup_job_id,
                    completed_tick: now,
                };
            }
            self.completions.push(CompletionRecord {
                job_id: done.setup_job_id,
                task_id: Some(done.task_id),
                worker_id: done.started_by,
                station_id,
                start_tick: done.task_start_tick,
                completed_tick: now,
                walk_ticks: done.walk_ticks,
                duration_ticks: done.setup_ticks,
                auto_ticks: done.total_auto_ticks,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "auto_complete".to_owned(),
                message: format!(
                    "[{}] {st_name} 自动运行完成并释放（{}->{} tick）",
                    done.task_id, done.auto_start_tick, now
                ),
            });
            freed = true;
        }
        freed
    }

    /// Executes one deterministic simulation tick:
    /// `ticks_game++` -> `tick_autonomous_stations` -> `worker Pather/Driver` -> `arbitrate_work`.
    pub fn step_tick(&mut self) -> SimTick {
        let now = self.clock.increment_tick();
        let mut state_freed = self.tick_autonomous_stations(now);

        for w_idx in 0..self.workers.len() {
            let arrived = {
                let w = &mut self.workers[w_idx];
                w.pather.pather_tick(&mut w.pos)
            };
            if arrived {
                let pos = self.workers[w_idx].pos;
                let w_name = self.workers[w_idx].name.clone();
                if let Some(st_id) = self.workers[w_idx]
                    .cur_job
                    .as_ref()
                    .map(|j| j.target_station)
                    && let Some(st_idx) = self.station_idx(st_id)
                    && pos == self.stations[st_idx].interaction_pos
                {
                    let st_name = self.stations[st_idx].name.clone();
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "job_arrive".to_owned(),
                        message: format!(
                            "{w_name} 已到达 {st_name} 操作位 ({},{})，开始操作",
                            pos.x, pos.y
                        ),
                    });
                }
                let arrival_cond = self.workers[w_idx]
                    .cur_driver
                    .as_mut()
                    .and_then(|d| d.notify_pather_arrived(now));
                if let Some(cond) = arrival_cond {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                    continue;
                }
                if let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now) {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                }
                continue;
            }

            let driver_out = self.workers[w_idx]
                .cur_driver
                .as_mut()
                .and_then(|d| d.driver_tick(now));
            if let Some((maybe_action, end_condition)) = driver_out {
                if let Some(act) = maybe_action
                    && self.execute_toil_action(w_idx, act, now)
                {
                    state_freed = true;
                }
                if let Some(cond) = end_condition {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                } else if maybe_action.is_some()
                    && let Some(cond) = self.settle_instant_and_zero_walk_toils(w_idx, now)
                {
                    self.cleanup_current_job(w_idx, cond, now);
                    state_freed = true;
                }
            }
        }

        if state_freed {
            self.arbitrate_work(now);
        }
        debug_assert_eq!(self.validate_invariants(), Ok(()));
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

    /// Unified termination and cleanup path.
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
            // S10/S8/S9 safe-return completion after cancel request
            if job.def_id.0 == JOB_DEF_SAFE_RETURN {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                {
                    if let Some((src_sid, sample_id)) = self.stranded_upstream_output(t_idx) {
                        if let Some(s_idx) = self.sample_idx(sample_id) {
                            self.samples[s_idx].owner_task = Some(task_id);
                        }
                        self.tasks[t_idx].status = TaskStatus::Cancelling {
                            stage: "安全卸载上游滞留样品并归位".to_owned(),
                        };
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "cancel_requested".to_owned(),
                            message: format!(
                                "[{task_id}] {worker_name}({worker_id}) 已退回试剂，继续卸载 {src_sid} 上的 {sample_id}"
                            ),
                        });
                        return;
                    }
                    if let Some(smp_id) = job.sample_id
                        && let Some(s_idx) = self.sample_idx(smp_id)
                    {
                        self.samples[s_idx].owner_task = None;
                    } else {
                        for smp in &mut self.samples {
                            if smp.owner_task == Some(task_id) {
                                smp.owner_task = None;
                            }
                        }
                    }
                    self.tasks[t_idx].status = TaskStatus::Cancelled {
                        cancelled_tick: now,
                    };
                    self.cancellations.push(CancellationRecord {
                        task_id: Some(task_id),
                        job_id: Some(job.id),
                        worker_id: Some(worker_id),
                        station_id: job.target_station,
                        cancelled_tick: now,
                        was_moving: false,
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "job_cancelled".to_owned(),
                        message: format!(
                            "[{task_id}] {worker_name}({worker_id}) 已安全退回携带物料并终结任务"
                        ),
                    });
                }
                return;
            }

            // S8/S9/S10 unload-and-return finished
            if job.def_id.0 == JOB_DEF_SAMPLE_UNLOAD_RETURN {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                {
                    if let Some(smp_id) = job.sample_id
                        && let Some(s_idx) = self.sample_idx(smp_id)
                    {
                        self.samples[s_idx].owner_task = None;
                        if !self.tasks[t_idx].cancel_requested {
                            self.samples[s_idx]
                                .completed_stations
                                .push(job.target_station);
                        }
                    }
                    if self.tasks[t_idx].cancel_requested {
                        self.tasks[t_idx].status = TaskStatus::Cancelled {
                            cancelled_tick: now,
                        };
                        self.cancellations.push(CancellationRecord {
                            task_id: Some(task_id),
                            job_id: Some(job.id),
                            worker_id: Some(worker_id),
                            station_id: job.target_station,
                            cancelled_tick: now,
                            was_moving: false,
                        });
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "job_cancelled".to_owned(),
                            message: format!("[{task_id}] {worker_name}({worker_id}) 已完成样品归位收尾并取消任务"),
                        });
                    } else {
                        let (auto_ticks, setup_ticks) = match self.tasks[t_idx].kind {
                            TaskKind::SampleProcess {
                                load_ticks,
                                auto_ticks,
                                ..
                            } => (auto_ticks, load_ticks),
                            _ => (0, job.duration_ticks),
                        };
                        let started = self.tasks[t_idx].created_tick;
                        self.tasks[t_idx].status = TaskStatus::Completed {
                            worker_id,
                            job_id: job.id,
                            completed_tick: now,
                        };
                        self.completions.push(CompletionRecord {
                            job_id: job.id,
                            task_id: Some(task_id),
                            worker_id,
                            station_id: job.target_station,
                            start_tick: started,
                            completed_tick: now,
                            walk_ticks: 0,
                            duration_ticks: setup_ticks,
                            auto_ticks,
                        });
                        self.logs.push(SimLogEntry {
                            tick: now,
                            kind: "sample_complete".to_owned(),
                            message: format!(
                                "[{task_id}] {worker_name}({worker_id}) 已将样本送回样本架，任务完成（t={now}）"
                            ),
                        });
                    }
                }
                return;
            }

            // S8/S9/S10 physical sample load finished -> start unattended autonomous process
            if job.def_id.0 == JOB_DEF_SAMPLE_LOAD {
                if let Some(task_id) = job.task_id
                    && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                    && let TaskKind::SampleProcess {
                        sample_id,
                        load_ticks,
                        auto_ticks,
                        ..
                    } = self.tasks[t_idx].kind
                {
                    if !self.tasks[t_idx].cancel_requested {
                        self.tasks[t_idx].status = TaskStatus::AutonomousRunning {
                            started_by: worker_id,
                            setup_job_id: job.id,
                            auto_started_tick: now,
                        };
                    }
                    let st_idx = self
                        .station_idx(job.target_station)
                        .expect("valid target station");
                    let st_name = self.stations[st_idx].name.clone();
                    self.stations[st_idx].autonomous_process = Some(AutonomousProcess {
                        task_id,
                        started_by: worker_id,
                        setup_job_id: job.id,
                        task_start_tick: job.start_tick,
                        auto_start_tick: now,
                        walk_ticks: job.walk_ticks,
                        setup_ticks: load_ticks,
                        ticks_spent: 0,
                        ticks_remaining: auto_ticks,
                        total_auto_ticks: auto_ticks,
                        sample_id: Some(sample_id),
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "auto_start".to_owned(),
                        message: format!(
                            "[{task_id}] {worker_name}({worker_id}) 将 {sample_id} 装入 {st_name} 并释放空闲，设备独立推进 {auto_ticks}t"
                        ),
                    });
                }
                return;
            }

            // S6 sampleless autonomous setup finished -> start autonomous run
            if job.def_id.0 == JOB_DEF_AUTONOMOUS_SETUP
                && let Some(task_id) = job.task_id
                && let Some(t_idx) = self.tasks.iter().position(|t| t.id == task_id)
                && let TaskKind::AutonomousSelfCheck {
                    setup_ticks,
                    auto_ticks,
                } = self.tasks[t_idx].kind
            {
                let st_idx = self
                    .station_idx(job.target_station)
                    .expect("valid target station");
                let st_name = self.stations[st_idx].name.clone();
                self.tasks[t_idx].status = TaskStatus::AutonomousRunning {
                    started_by: worker_id,
                    setup_job_id: job.id,
                    auto_started_tick: now,
                };
                self.stations[st_idx].autonomous_process = Some(AutonomousProcess {
                    task_id,
                    started_by: worker_id,
                    setup_job_id: job.id,
                    task_start_tick: job.start_tick,
                    auto_start_tick: now,
                    walk_ticks: job.walk_ticks,
                    setup_ticks,
                    ticks_spent: 0,
                    ticks_remaining: auto_ticks,
                    total_auto_ticks: auto_ticks,
                    sample_id: None,
                });
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "auto_start".to_owned(),
                    message: format!(
                        "[{task_id}] {worker_name}({worker_id}) 已完成启动并释放；{st_name} 进入独立自动运行（{auto_ticks} ticks，预计 t={} 完工）",
                        SimTick(now.0.saturating_add(auto_ticks))
                    ),
                });
                return;
            }

            // Standard manual check finished
            if let Some(task_id) = job.task_id
                && let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id)
            {
                task.status = TaskStatus::Completed {
                    worker_id,
                    job_id: job.id,
                    completed_tick: now,
                };
            }
            let st_name = self.stations
                [self.station_idx(job.target_station).expect("valid station")]
            .name
            .clone();
            self.completions.push(CompletionRecord {
                job_id: job.id,
                task_id: job.task_id,
                worker_id,
                station_id: job.target_station,
                start_tick: job.start_tick,
                completed_tick: now,
                walk_ticks: job.walk_ticks,
                duration_ticks: job.duration_ticks,
                auto_ticks: 0,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "job_complete".to_owned(),
                message: format!(
                    "{worker_name}({worker_id}) 完成检查 {st_name}（{}, {}->{} tick），人员与设备已释放",
                    job.id, job.start_tick, now
                ),
            });
        } else {
            // Interrupted before pickup (clean immediate abort)
            if job.reagent_reserved > 0
                && let Some(reag) = self.reagent.as_mut()
            {
                reag.try_release_reservation(job.reagent_reserved)
                    .expect("valid reagent reservation on job abort");
            }
            if let Some(smp_id) = job.sample_id
                && let Some(s_idx) = self.sample_idx(smp_id)
                && self.samples[s_idx].owner_task == job.task_id
            {
                self.samples[s_idx].owner_task = None;
            }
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
            carried_sample: w.carried_sample,
            carried_reagent: w.carried_reagent,
        }
    }

    fn project_station(&self, st: &StationState) -> StationView {
        let occupied_by = self
            .reservations
            .reserved_by(st.id)
            .map(|r| StationOccupancy {
                worker_id: r.claimant,
                job_id: r.job_id,
            });
        let autonomous = st.autonomous_process.clone();
        let is_busy = occupied_by.is_some() || autonomous.is_some() || st.output_sample.is_some();
        StationView {
            id: st.id,
            name: st.name.clone(),
            footprint_pos: st.footprint_pos,
            interaction_pos: st.interaction_pos,
            default_check_duration_ticks: st.default_check_duration_ticks,
            default_auto_setup_ticks: st.default_auto_setup_ticks,
            default_auto_run_ticks: st.default_auto_run_ticks,
            occupied_by,
            autonomous,
            output_sample: st.output_sample,
            is_busy,
        }
    }

    /// Pure read-only view for UI, CLI, and WASM inspection (zero mutation).
    #[must_use]
    pub fn view(&self) -> WorldView {
        let worker_views: Vec<WorkerView> = self.workers.iter().map(Self::project_worker).collect();
        let primary_worker = worker_views[0].clone();
        let station_views: Vec<StationView> = self
            .stations
            .iter()
            .map(|s| self.project_station(s))
            .collect();
        let primary_station = station_views[0].clone();

        let storage_slots: Vec<StorageSlotView> = self
            .storage_slots
            .iter()
            .map(|slot| {
                let occupant = self
                    .samples
                    .iter()
                    .find(|smp| smp.location == SampleLocation::StorageSlot { slot_id: slot.id })
                    .map(|smp| smp.id);
                StorageSlotView {
                    id: slot.id,
                    name: slot.name.clone(),
                    pos: slot.pos,
                    interaction_pos: slot.interaction_pos,
                    occupant,
                }
            })
            .collect();

        let samples: Vec<SampleView> = self
            .samples
            .iter()
            .map(|smp| SampleView {
                id: smp.id,
                name: smp.name.clone(),
                home_slot: smp.home_slot,
                location: smp.location,
                owner_task: smp.owner_task,
                completed_stations: smp.completed_stations.clone(),
            })
            .collect();

        let reagent = self.reagent.as_ref().map(|r| ReagentLedgerView {
            name: r.name.clone(),
            stock_pos: r.stock_pos,
            interaction_pos: r.interaction_pos,
            total_received: r.total_received,
            in_stock: r.in_stock,
            reserved_in_stock: r.reserved_in_stock,
            reservable: r.reservable(),
            carried_unconsumed: r.carried_unconsumed,
            total_consumed: r.total_consumed,
        });

        let task_blocks = self.compute_task_blocks();

        WorldView {
            scenario_id: self.scenario_id.clone(),
            scenario_title: self.scenario_title.clone(),
            room: self.room,
            obstacles: self.obstacles.clone(),
            now_tick: self.clock.ticks_game,
            paused: self.clock.paused,
            worker: primary_worker,
            workers: worker_views,
            station: primary_station,
            stations: station_views,
            storage_slots,
            samples,
            reagent,
            tasks: self.tasks.clone(),
            task_blocks,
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

    #[must_use]
    pub fn command_log(&self) -> &[RecordedCommand] {
        &self.command_log
    }

    /// Validates all structural, uniqueness, conservation, and relational invariants before admitting a loaded snapshot.
    pub fn validate_invariants(&self) -> Result<(), String> {
        if self.room.width < 3 || self.room.height < 3 {
            return Err("room dimensions must be at least 3x3".to_owned());
        }
        if self.clock.ticks_game.0 > MAX_SAFE_SIM_TICK {
            return Err("simulation tick exceeds MAX_SAFE_SIM_TICK".to_owned());
        }
        if self.workers.is_empty() {
            return Err("world must contain at least one worker".to_owned());
        }
        if self.stations.is_empty() {
            return Err("world must contain at least one station".to_owned());
        }
        let mut seen_stations = HashSet::new();
        let mut footprints = HashSet::new();
        for st in &self.stations {
            if !seen_stations.insert(st.id) {
                return Err(format!("duplicate station id {}", st.id));
            }
            if !self.room.contains(st.footprint_pos) || !self.room.contains(st.interaction_pos) {
                return Err(format!("station {} coordinates out of room bounds", st.id));
            }
            if st.footprint_pos == st.interaction_pos {
                return Err(format!(
                    "station {} footprint and interaction spot overlap",
                    st.id
                ));
            }
            if let Some(proc) = &st.autonomous_process
                && proc.setup_job_id.0 >= self.ids.next_job_id
            {
                return Err(format!(
                    "autonomous setup job {} exceeds next_job_id {}",
                    proc.setup_job_id, self.ids.next_job_id
                ));
            }
            footprints.insert(st.footprint_pos);
        }
        let blocked: HashSet<GridPos> = self.blocked_cells().into_iter().collect();
        let mut seen_workers = HashSet::new();
        for w in &self.workers {
            if !seen_workers.insert(w.id) {
                return Err(format!("duplicate worker id {}", w.id));
            }
            if !self.room.contains(w.pos) {
                return Err(format!("worker {} out of room bounds", w.id));
            }
            if footprints.contains(&w.pos) || self.obstacles.contains(&w.pos) {
                return Err(format!("worker {} stands on impassable cell", w.id));
            }
            if w.cur_job.is_some() != w.cur_driver.is_some() {
                return Err(format!("worker {} job/driver state mismatch", w.id));
            }
            if w.pather.moving == w.pather.remaining_steps.is_empty() {
                return Err(format!(
                    "worker {} pather moving={} inconsistent with remaining_steps len={}",
                    w.id,
                    w.pather.moving,
                    w.pather.remaining_steps.len()
                ));
            }
            if w.pather.moving {
                if w.pather.destination != w.pather.remaining_steps.back().copied() {
                    return Err(format!(
                        "worker {} pather destination {:?} mismatches final step {:?}",
                        w.id,
                        w.pather.destination,
                        w.pather.remaining_steps.back().copied()
                    ));
                }
            } else if w.pather.destination.is_some() {
                return Err(format!(
                    "worker {} idle pather still holds destination {:?}",
                    w.id, w.pather.destination
                ));
            }
            let mut prev_pos = w.pos;
            for step in &w.pather.remaining_steps {
                if !self.room.contains(*step) || blocked.contains(step) {
                    return Err(format!(
                        "worker {} pather step ({},{}) out of bounds or blocked",
                        w.id, step.x, step.y
                    ));
                }
                let manhattan = (step.x - prev_pos.x).abs() + (step.y - prev_pos.y).abs();
                if manhattan != 1 {
                    return Err(format!(
                        "worker {} pather discontinuity from ({},{}) to ({},{})",
                        w.id, prev_pos.x, prev_pos.y, step.x, step.y
                    ));
                }
                prev_pos = *step;
            }
            if let Some(job) = &w.cur_job {
                if job.id.0 >= self.ids.next_job_id {
                    return Err(format!(
                        "worker {} active job {} exceeds next_job_id {}",
                        w.id, job.id, self.ids.next_job_id
                    ));
                }
                if !seen_stations.contains(&job.target_station) {
                    return Err(format!(
                        "worker {} job {} targets unknown station {}",
                        w.id, job.id, job.target_station
                    ));
                }
                let needs_reservation = match job.def_id.0.as_str() {
                    JOB_DEF_SAFE_RETURN => false,
                    JOB_DEF_SAMPLE_UNLOAD_RETURN => w.carried_sample.is_none(),
                    _ => true,
                };
                if needs_reservation {
                    let Some(res) = self.reservations.reserved_by(job.target_station) else {
                        return Err(format!(
                            "worker {} job {} missing reservation on station {}",
                            w.id, job.id, job.target_station
                        ));
                    };
                    if res.claimant != w.id || res.job_id != job.id {
                        return Err(format!(
                            "worker {} job {} reservation mismatch on station {}",
                            w.id, job.id, job.target_station
                        ));
                    }
                }
            }
        }
        let mut seen_reserved_stations = HashSet::new();
        for res in self.reservations.all() {
            if !seen_stations.contains(&res.station_id) {
                return Err(format!(
                    "reservation references unknown station {}",
                    res.station_id
                ));
            }
            if !seen_reserved_stations.insert(res.station_id) {
                return Err(format!(
                    "duplicate reservation for capacity-1 station {}",
                    res.station_id
                ));
            }
            if res.job_id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "reservation job {} exceeds next_job_id {}",
                    res.job_id, self.ids.next_job_id
                ));
            }
            let Some(wi) = self.worker_idx(res.claimant) else {
                return Err(format!(
                    "reservation references unknown worker {}",
                    res.claimant
                ));
            };
            let Some(job) = &self.workers[wi].cur_job else {
                return Err(format!(
                    "orphan reservation on station {} for idle worker {}",
                    res.station_id, res.claimant
                ));
            };
            if job.id != res.job_id || job.target_station != res.station_id {
                return Err(format!(
                    "reservation on station {} ({}, {}) mismatches worker active job ({}, {})",
                    res.station_id, res.claimant, res.job_id, job.target_station, job.id
                ));
            }
            if let Some(tid) = res.task_id {
                let Some(t) = self.tasks.iter().find(|t| t.id == tid) else {
                    return Err(format!("reservation references unknown task {tid}"));
                };
                if matches!(
                    t.status,
                    TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                ) {
                    return Err(format!("reservation references terminal task {tid}"));
                }
            }
        }
        let mut seen_slots = HashSet::new();
        for slot in &self.storage_slots {
            if !seen_slots.insert(slot.id) {
                return Err(format!("duplicate storage slot id {}", slot.id));
            }
            if !self.room.contains(slot.pos) || !self.room.contains(slot.interaction_pos) {
                return Err(format!("storage slot {} out of room bounds", slot.id));
            }
        }
        let mut seen_tasks = HashSet::new();
        for t in &self.tasks {
            if !seen_tasks.insert(t.id) {
                return Err(format!("duplicate task id {}", t.id));
            }
            if t.id.0 >= self.ids.next_task_id {
                return Err(format!(
                    "task {} exceeds next_task_id {}",
                    t.id, self.ids.next_task_id
                ));
            }
            if !seen_stations.contains(&t.station_id) {
                return Err(format!(
                    "task {} references unknown station {}",
                    t.id, t.station_id
                ));
            }
            match &t.status {
                TaskStatus::InProgress {
                    worker_id, job_id, ..
                } => {
                    let Some(wi) = self.worker_idx(*worker_id) else {
                        return Err(format!(
                            "task {} in progress by unknown worker {}",
                            t.id, worker_id
                        ));
                    };
                    if self.workers[wi].cur_job.as_ref().map(|j| j.id) != Some(*job_id) {
                        return Err(format!(
                            "task {} in progress job {} not active on worker {}",
                            t.id, job_id, worker_id
                        ));
                    }
                }
                TaskStatus::AutonomousRunning { .. } => {
                    let Some(si) = self.station_idx(t.station_id) else {
                        return Err(format!("task {} unknown station {}", t.id, t.station_id));
                    };
                    if self.stations[si]
                        .autonomous_process
                        .as_ref()
                        .map(|p| p.task_id)
                        != Some(t.id)
                    {
                        return Err(format!(
                            "task {} AutonomousRunning without matching station {} process",
                            t.id, t.station_id
                        ));
                    }
                }
                TaskStatus::AwaitingUnload {
                    station_id,
                    sample_id,
                    ..
                } => {
                    let Some(si) = self.station_idx(*station_id) else {
                        return Err(format!(
                            "task {} awaiting unload on unknown station {}",
                            t.id, station_id
                        ));
                    };
                    if self.stations[si].output_sample != Some(*sample_id) {
                        return Err(format!(
                            "task {} awaiting unload sample {} missing from station {} output",
                            t.id, sample_id, station_id
                        ));
                    }
                }
                _ => {}
            }
        }
        let mut seen_requests = HashSet::new();
        for req in &self.wait_queue {
            if !seen_requests.insert(req.id) {
                return Err(format!("duplicate wait request id {}", req.id));
            }
            if req.id.0 >= self.ids.next_request_id {
                return Err(format!(
                    "wait request {} exceeds next_request_id {}",
                    req.id, self.ids.next_request_id
                ));
            }
            if !seen_workers.contains(&req.worker_id) {
                return Err(format!(
                    "wait request {} references unknown worker {}",
                    req.id, req.worker_id
                ));
            }
            if !seen_stations.contains(&req.station_id) {
                return Err(format!(
                    "wait request {} references unknown station {}",
                    req.id, req.station_id
                ));
            }
            if !seen_tasks.contains(&req.task_id) {
                return Err(format!(
                    "wait request {} references unknown task {}",
                    req.id, req.task_id
                ));
            }
        }
        let mut seen_samples = HashSet::new();
        let mut slot_occupants: HashMap<StorageSlotId, SampleId> = HashMap::new();
        for smp in &self.samples {
            if !seen_samples.insert(smp.id) {
                return Err(format!("duplicate sample id {}", smp.id));
            }
            if !seen_slots.contains(&smp.home_slot) {
                return Err(format!(
                    "sample {} references unknown home slot {}",
                    smp.id, smp.home_slot
                ));
            }
            if let Some(tid) = smp.owner_task {
                let Some(t) = self.tasks.iter().find(|t| t.id == tid) else {
                    return Err(format!(
                        "sample {} owner_task {} does not exist",
                        smp.id, tid
                    ));
                };
                if matches!(
                    t.status,
                    TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                ) {
                    return Err(format!(
                        "sample {} owner_task {} is already terminal",
                        smp.id, tid
                    ));
                }
            }
            match smp.location {
                SampleLocation::StorageSlot { slot_id } => {
                    if !seen_slots.contains(&slot_id) {
                        return Err(format!("sample {} in unknown slot {}", smp.id, slot_id));
                    }
                    if let Some(prev) = slot_occupants.insert(slot_id, smp.id) {
                        return Err(format!(
                            "storage slot {} doubly occupied by {} and {}",
                            slot_id, prev, smp.id
                        ));
                    }
                }
                SampleLocation::CarriedBy { worker_id } => {
                    let Some(wi) = self.worker_idx(worker_id) else {
                        return Err(format!(
                            "sample {} carried by unknown worker {}",
                            smp.id, worker_id
                        ));
                    };
                    if self.workers[wi].carried_sample != Some(smp.id) {
                        return Err(format!(
                            "sample {} carry mismatch with worker {}",
                            smp.id, worker_id
                        ));
                    }
                }
                SampleLocation::InsideStation { station_id } => {
                    let Some(si) = self.station_idx(station_id) else {
                        return Err(format!(
                            "sample {} inside unknown station {}",
                            smp.id, station_id
                        ));
                    };
                    if self.stations[si]
                        .autonomous_process
                        .as_ref()
                        .and_then(|p| p.sample_id)
                        != Some(smp.id)
                    {
                        return Err(format!(
                            "sample {} InsideStation({}) without matching autonomous process",
                            smp.id, station_id
                        ));
                    }
                }
                SampleLocation::StationOutput { station_id } => {
                    let Some(si) = self.station_idx(station_id) else {
                        return Err(format!(
                            "sample {} in unknown station output {}",
                            smp.id, station_id
                        ));
                    };
                    if self.stations[si].output_sample != Some(smp.id) {
                        return Err(format!(
                            "sample {} output mismatch with station {}",
                            smp.id, station_id
                        ));
                    }
                }
            }
        }
        for w in &self.workers {
            if let Some(sid) = w.carried_sample {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!("worker {} carries unknown sample {}", w.id, sid));
                };
                if self.samples[si].location != (SampleLocation::CarriedBy { worker_id: w.id }) {
                    return Err(format!(
                        "worker {} carried_sample {} disagrees with sample location {:?}",
                        w.id, sid, self.samples[si].location
                    ));
                }
            }
        }
        for st in &self.stations {
            if let Some(proc) = &st.autonomous_process
                && let Some(sid) = proc.sample_id
            {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!(
                        "station {} autonomous process references unknown sample {}",
                        st.id, sid
                    ));
                };
                if self.samples[si].location
                    != (SampleLocation::InsideStation { station_id: st.id })
                {
                    return Err(format!(
                        "station {} internal sample {} disagrees with sample location {:?}",
                        st.id, sid, self.samples[si].location
                    ));
                }
            }
            if let Some(sid) = st.output_sample {
                let Some(si) = self.sample_idx(sid) else {
                    return Err(format!(
                        "station {} output references unknown sample {}",
                        st.id, sid
                    ));
                };
                if self.samples[si].location
                    != (SampleLocation::StationOutput { station_id: st.id })
                {
                    return Err(format!(
                        "station {} output_sample {} disagrees with sample location {:?}",
                        st.id, sid, self.samples[si].location
                    ));
                }
            }
        }
        for rec in &self.completions {
            if rec.job_id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "completion job {} exceeds next_job_id {}",
                    rec.job_id, self.ids.next_job_id
                ));
            }
        }
        for rec in &self.cancellations {
            if let Some(jid) = rec.job_id
                && jid.0 >= self.ids.next_job_id
            {
                return Err(format!(
                    "cancellation job {} exceeds next_job_id {}",
                    jid, self.ids.next_job_id
                ));
            }
        }
        if let Some(reag) = &self.reagent {
            reag.check_conservation()?;
            let total_worker_reagent = self
                .workers
                .iter()
                .try_fold(0u32, |acc, w| acc.checked_add(w.carried_reagent))
                .ok_or_else(|| "worker carried reagent sum overflow".to_owned())?;
            if total_worker_reagent != reag.carried_unconsumed {
                return Err(format!(
                    "worker carried reagent sum {} != ledger carried_unconsumed {}",
                    total_worker_reagent, reag.carried_unconsumed
                ));
            }
        }
        Ok(())
    }

    /// Captures a versioned mid-run snapshot (`Verse.GameDataSaveLoader.SaveGame` analog).
    #[must_use]
    pub fn save_snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            schema_version: SNAPSHOT_SCHEMA_V1.to_owned(),
            world: self.clone(),
        }
    }

    pub fn save_snapshot_json(&self) -> Result<String, SnapshotError> {
        serde_json::to_string_pretty(&self.save_snapshot())
            .map_err(|e| SnapshotError::Parse(e.to_string()))
    }

    /// Validates schema version and world invariants before returning a restored [`World`].
    pub fn load_snapshot(mut snapshot: WorldSnapshot) -> Result<Self, SnapshotError> {
        if snapshot.schema_version != SNAPSHOT_SCHEMA_V1 {
            return Err(SnapshotError::UnsupportedSchema {
                found: snapshot.schema_version,
                expected: SNAPSHOT_SCHEMA_V1,
            });
        }
        snapshot.world.clock.real_time_accum_secs = 0.0;
        snapshot
            .world
            .validate_invariants()
            .map_err(SnapshotError::InvalidState)?;
        snapshot.world.rebuild_nav_grid();
        Ok(snapshot.world)
    }

    pub fn load_snapshot_json(json: &str) -> Result<Self, SnapshotError> {
        let snapshot: WorldSnapshot =
            serde_json::from_str(json).map_err(|e| SnapshotError::Parse(e.to_string()))?;
        Self::load_snapshot(snapshot)
    }

    /// Atomically replaces `self` only if the snapshot parses, matches schema, and passes invariant checks.
    pub fn try_replace_from_snapshot_json(&mut self, json: &str) -> Result<(), SnapshotError> {
        let restored = Self::load_snapshot_json(json)?;
        *self = restored;
        Ok(())
    }

    /// Deterministically replays a scenario + ordered command log up to `target_tick`.
    pub fn replay(
        scenario: ScenarioDef,
        commands: &[RecordedCommand],
        target_tick: SimTick,
    ) -> Result<Self, ReplayError> {
        let mut world = Self::new(scenario).map_err(ReplayError::Scenario)?;
        let mut last_seq = 0u64;
        for entry in commands {
            if entry.seq <= last_seq || entry.tick < world.now_tick() {
                return Err(ReplayError::UnorderedCommand {
                    seq: entry.seq,
                    command_tick: entry.tick,
                    current_tick: world.now_tick(),
                });
            }
            last_seq = entry.seq;
            world.advance_to(entry.tick).map_err(ReplayError::Sim)?;
            let _ = world.apply_command(entry.command.clone());
        }
        if target_tick > world.now_tick() {
            world.advance_to(target_tick).map_err(ReplayError::Sim)?;
        }
        Ok(world)
    }
}
