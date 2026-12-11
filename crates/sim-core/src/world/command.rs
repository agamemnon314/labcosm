use crate::PhysicalAction;
use crate::ids::{
    BatchOrderId, JobId, ReagentId, RequestId, RoomId, SampleId, SopId, StationId, TaskId, WorkerId,
};
use crate::job::DispatchPolicy;
use crate::material::FollowupStep;
use crate::scenario::GridPos;
use crate::station::StationOccupancy;
use crate::task::{BatchOrderDef, TaskGraphDef};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::fmt;

/// External environment or administrator perturbations without an embodied operator (`S20.6`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorldIntervention {
    FaultStation {
        station_id: StationId,
    },
    SetStationSupply {
        station_id: StationId,
        available: bool,
    },
    RestockReagent {
        amount: u32,
    },
    RestockTypedReagent {
        reagent_id: ReagentId,
        amount: u32,
    },
    CancelJob {
        job_id: JobId,
    },
}

/// External commands accepted by [`crate::World::apply_command`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    WorkerControl {
        worker_id: WorkerId,
        request: super::WorkerControl,
    },
    LoadSelection {
        station_id: StationId,
        worker_id: WorkerId,
        version: u32,
        samples: Vec<SampleId>,
    },
    SubmitAction {
        action: super::PhysicalAction,
    },
    ApplyIntervention {
        intervention: WorldIntervention,
    },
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
    RestockTypedReagent {
        reagent_id: ReagentId,
        amount: u32,
    },
    EnqueueTaskGraph {
        graph: TaskGraphDef,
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
    SetDispatchPolicy {
        policy: DispatchPolicy,
    },
    EnqueueRoomSanitize {
        room_id: RoomId,
        duration_ticks: Option<u64>,
        #[serde(default)]
        assigned_worker: Option<WorkerId>,
    },
    SubmitBatchOrder {
        order: BatchOrderDef,
    },
}

/// Structured rejection reasons (world state remains completely untouched on rejection).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RejectReason {
    ActionBlocked {
        reason: super::ActionBlock,
    },
    UnknownWorker {
        worker_id: WorkerId,
    },
    UnknownStation {
        station_id: StationId,
    },
    UnknownSample {
        sample_id: SampleId,
    },
    UnknownRoom {
        room_id: RoomId,
    },
    UnknownSop {
        sop_id: SopId,
    },
    DuplicateBatchOrder {
        order_id: BatchOrderId,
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
    UnknownReagent {
        reagent_id: ReagentId,
    },
    InvalidTaskGraph {
        reason: String,
    },
    StationReservationRequired {
        task_id: TaskId,
    },
    WorkerOffShift {
        worker_id: WorkerId,
        next_on_duty_tick: Option<SimTick>,
    },
    WorkerFatigued {
        worker_id: WorkerId,
        fatigue_permille: u16,
        resume_threshold_permille: u16,
    },
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ActionBlocked { reason } => write!(f, "动作受阻 {reason:?}"),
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
            Self::UnknownReagent { reagent_id } => write!(f, "不存在试剂品类 {reagent_id}"),
            Self::InvalidTaskGraph { reason } => {
                write!(f, "任务图校验失败：{reason}")
            }
            Self::StationReservationRequired { task_id } => {
                write!(f, "任务 {task_id} 未绑定工位，无需工位预约申请")
            }
            Self::WorkerOffShift {
                worker_id,
                next_on_duty_tick,
            } => match next_on_duty_tick {
                Some(t) => write!(f, "人员 {worker_id} 当前休班，下一班次开始于 t={t}"),
                None => write!(f, "人员 {worker_id} 当前休班且无后续排班"),
            },
            Self::WorkerFatigued {
                worker_id,
                fatigue_permille,
                resume_threshold_permille,
            } => write!(
                f,
                "人员 {worker_id} 正在休整恢复疲劳（当前 {fatigue_permille}‰ > 恢复阈值 {resume_threshold_permille}‰）"
            ),
            Self::UnknownRoom { room_id } => write!(f, "不存在房间分区 {room_id}"),
            Self::UnknownSop { sop_id } => write!(f, "不存在标准工艺模板 {sop_id}"),
            Self::DuplicateBatchOrder { order_id } => {
                write!(f, "批次订单 {order_id} 已存在，不能重复投产")
            }
        }
    }
}

/// Result of [`crate::World::apply_command`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CommandOutcome {
    StopAtSafePoint {
        job_id: JobId,
    },
    RestDestinationSet {
        worker_id: WorkerId,
    },
    EquipmentUpdated {
        station_id: StationId,
    },
    SupervisionTransferred {
        process_id: crate::ProcessId,
        worker_id: WorkerId,
    },
    ProcessStarted {
        process_id: crate::ProcessId,
    },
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
    TaskGraphEnqueued {
        task_ids: Vec<TaskId>,
        started_jobs: Vec<(TaskId, JobId)>,
    },
    DispatchPolicyUpdated {
        policy: DispatchPolicy,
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

use super::{RecordedCommand, World};

impl World {
    /// Applies an external command atomically at `now_tick()`.
    /// Rejected commands never mutate world state or append to the command log.
    pub fn apply_command(&mut self, cmd: Command) -> CommandOutcome {
        let now = self.clock.ticks_game;
        if !self.has_workflow() && !cmd.physical_only_allowed() {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked {
                    reason: super::ActionBlock::WorkflowBlocked,
                },
            };
        }
        if self.has_workflow()
            && let Command::SubmitAction { action } = &cmd
            && self.check_action(action).is_ok()
            && let PhysicalAction::UnloadChamber {
                sample_id,
                station_id,
                ..
            }
            | PhysicalAction::TakeFromRun {
                sample_id,
                station_id,
                ..
            } = *action
        {
            self.reserve_manual_unload(sample_id, station_id);
        }
        let outcome = self.dispatch_command(cmd.clone());
        if !matches!(outcome, CommandOutcome::Rejected { .. }) {
            let empty = super::physical_step::PhysicalStepOutcome::default();
            self.sync_workflow_events(&empty, now);
            let paused = self.workflow_tick_sets().0;
            self.refresh_groups(&paused);
            self.refresh_airlocks();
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

    fn dispatch_command(&mut self, cmd: Command) -> CommandOutcome {
        match cmd {
            Command::WorkerControl { worker_id, request } => {
                self.control_worker(worker_id, request)
            }
            Command::LoadSelection {
                station_id,
                worker_id,
                version,
                samples,
            } => self.submit_selection(station_id, worker_id, version, samples),
            Command::SubmitAction { action } => self.submit_action(action),
            Command::ApplyIntervention { intervention } => {
                self.apply_world_intervention(intervention)
            }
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
            Command::RestockReagent { amount } => {
                self.apply_world_intervention(WorldIntervention::RestockReagent { amount })
            }
            Command::RestockTypedReagent { reagent_id, amount } => {
                self.apply_world_intervention(WorldIntervention::RestockTypedReagent {
                    reagent_id,
                    amount,
                })
            }
            Command::EnqueueTaskGraph { graph } => self.enqueue_task_graph(graph),
            Command::RequestTask { worker_id, task_id } => self.request_task(worker_id, task_id),
            Command::CancelWaitRequest { request_id } => self.cancel_wait_request(request_id),
            Command::CancelTask { task_id } => self.cancel_task(task_id),
            Command::CancelJob { job_id } => {
                self.apply_world_intervention(WorldIntervention::CancelJob { job_id })
            }
            Command::SetDispatchPolicy { policy } => self.set_dispatch_policy(policy),
            Command::EnqueueRoomSanitize {
                room_id,
                duration_ticks,
                assigned_worker,
            } => self.enqueue_room_sanitize(room_id, duration_ticks, assigned_worker),
            Command::SubmitBatchOrder { order } => self.submit_batch_order(order),
        }
    }
}

impl Command {
    fn physical_only_allowed(&self) -> bool {
        matches!(
            self,
            Command::WorkerControl { .. }
                | Command::LoadSelection { .. }
                | Command::SubmitAction { .. }
                | Command::ApplyIntervention { .. }
                | Command::StartManualCheck { .. }
                | Command::RestockReagent { .. }
                | Command::RestockTypedReagent { .. }
                | Command::CancelJob { .. }
        )
    }
}
