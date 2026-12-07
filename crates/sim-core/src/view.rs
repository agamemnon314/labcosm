use crate::agent::{AgentScorecard, LegalActionSpace};
use crate::dispatch::{WorkDirective, WorkSelectionMode};
use crate::hash::StateHash;
use crate::ids::{
    AssignmentId, MaterialId, OperationId, OrderId, RecipeId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkerId,
};
use crate::jobs::{OperationKind, OrderPriority, WorkRequestKind};
use crate::policy::StandingPolicySet;
use crate::scenario::{StationAvailability, StationKind, TimeAssignment, WorkCategory};
use crate::spatial::{GridPos, MapDef, WorkerMotion};
use crate::tasks::TaskView;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingKind {
    MissingMaterial,
    NoActiveStation,
    StationCapacityBusy,
    StationOutputBlocked,
    StationDirty,
    StationFaulted,
    NoAvailableWorker,
    CleaningToolBusy,
    ToolReservationsPaused,
    WorkerPaused,
}

impl WaitingKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::MissingMaterial => "耗材库存不足",
            Self::NoActiveStation => "无启用目标设备",
            Self::StationCapacityBusy => "目标设备占用中",
            Self::StationOutputBlocked => "输出槽被产物占满",
            Self::StationDirty => "设备待清洁",
            Self::StationFaulted => "设备故障待修",
            Self::NoAvailableWorker => "暂无空闲且匹配偏好人员",
            Self::CleaningToolBusy => "共享清洁工具被占用",
            Self::ToolReservationsPaused => "清洁工具暂停接受预约",
            Self::WorkerPaused => "人员已停领新任务",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingReason {
    pub kind: WaitingKind,
    pub label_zh: String,
    pub subject_id: String,
    pub resource_id: String,
    pub blocking_ids: Vec<String>,
    pub since_ms: SimTime,
    pub detail_zh: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventKind {
    WorldInitialized,
    RawSampleReceived,
    OrderCreated,
    MaterialRestocked,
    MaterialIssued,
    MaterialConsumed,
    SamplePickedUp,
    SamplePlaced,
    AssignmentStarted,
    JobEnded,
    OperationStarted,
    OperationCompleted,
    OperationPausedByFault,
    OperationResumed,
    StationDirty,
    CleaningStarted,
    ToolCheckedOut,
    ToolReturned,
    StationCleaned,
    OrderCompleted,
    PriorityChanged,
    WorkerStatusChanged,
    WorkerPreferenceChanged,
    StationAvailabilityChanged,
    ToolAcceptingChanged,
    FaultInjected,
    StationRepaired,
    CommandRejected,
    MapEdited,
    StationBuilt,
    StationDemolished,
    WorkerScheduleChanged,
    WorkerPunchedIn,
    WorkerPunchedOut,
    WorkerPersonalActivity,
    WorkerNudged,
    PolicyAutoAction,
    StandingPolicyUpdated,
    GodModeChanged,
    WorkerSpawned,
    WorkerRemoved,
    ScheduledIncidentTriggered,
    WorkSelectionChanged,
    WorkerDirectiveChanged,
    WorkerReturnRequested,
}

impl AuditEventKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::WorldInitialized => "世界初始化",
            Self::RawSampleReceived => "接收原始样品",
            Self::OrderCreated => "创建实验订单",
            Self::MaterialRestocked => "补充物料库存",
            Self::MaterialIssued => "领出耗材",
            Self::MaterialConsumed => "消耗耗材",
            Self::SamplePickedUp => "取走样品",
            Self::SamplePlaced => "放置样品",
            Self::AssignmentStarted => "领取任务",
            Self::JobEnded => "任务结束",
            Self::OperationStarted => "开始作业",
            Self::OperationCompleted => "完成作业",
            Self::OperationPausedByFault => "故障暂停作业",
            Self::OperationResumed => "恢复作业",
            Self::StationDirty => "设备待清洁",
            Self::CleaningStarted => "开始清洁",
            Self::ToolCheckedOut => "借出清洁工具",
            Self::ToolReturned => "归还清洁工具",
            Self::StationCleaned => "清洁完成",
            Self::OrderCompleted => "订单完成",
            Self::PriorityChanged => "调整优先级",
            Self::WorkerStatusChanged => "切换人员接单状态",
            Self::WorkerPreferenceChanged => "调整人员偏好",
            Self::StationAvailabilityChanged => "切换设备启用状态",
            Self::ToolAcceptingChanged => "切换工具预约状态",
            Self::FaultInjected => "注入设备故障",
            Self::StationRepaired => "修复设备故障",
            Self::CommandRejected => "命令被拒绝",
            Self::MapEdited => "园区基建改造",
            Self::StationBuilt => "新建摆放设备",
            Self::StationDemolished => "拆除设备",
            Self::WorkerScheduleChanged => "调整排班日程",
            Self::WorkerPunchedIn => "考勤打卡上班",
            Self::WorkerPunchedOut => "考勤打卡下班",
            Self::WorkerPersonalActivity => "生活与摸鱼动态",
            Self::WorkerNudged => "督促摸鱼返岗",
            Self::PolicyAutoAction => "常驻策略自动执行",
            Self::StandingPolicyUpdated => "更新运营策略",
            Self::GodModeChanged => "切换导演上帝模式",
            Self::WorkerSpawned => "新增研究员",
            Self::WorkerRemoved => "移除研究员",
            Self::ScheduledIncidentTriggered => "预定事件触发",
            Self::WorkSelectionChanged => "调整选工方式",
            Self::WorkerDirectiveChanged => "调整工作指派",
            Self::WorkerReturnRequested => "请求人员返岗",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub seq: u64,
    pub time_ms: SimTime,
    pub kind: AuditEventKind,
    pub label_zh: String,
    pub actor: String,
    pub related_ids: Vec<String>,
    pub source_ref: String,
    pub detail_zh: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationMetricsView {
    pub reserved_ms: u64,
    pub manual_work_ms: u64,
    pub auto_run_ms: u64,
    pub output_blocked_ms: u64,
    pub dirty_wait_ms: u64,
    pub cleaning_ms: u64,
    pub faulted_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    pub id: StationId,
    pub name_zh: String,
    pub kind: StationKind,
    pub kind_zh: String,
    pub footprint: Vec<GridPos>,
    pub entry_pos: GridPos,
    pub availability: StationAvailability,
    pub availability_zh: String,
    pub cleanliness_kind: String,
    pub cleanliness_zh: String,
    pub slot_kind: String,
    pub slot_zh: String,
    pub sample_id: Option<SampleId>,
    pub reserved_by: Option<String>,
    pub operation_id: Option<OperationId>,
    pub operation_kind: Option<OperationKind>,
    pub operation_total_ms: Option<u64>,
    pub operation_remaining_ms: Option<u64>,
    pub faulted: bool,
    pub fault_reason_zh: Option<String>,
    pub fault_repair_remaining_ms: Option<u64>,
    pub archived_count: usize,
    pub archive_capacity: Option<u32>,
    pub metrics: StationMetricsView,
    pub facility_capacity: Option<u8>,
    pub facility_occupants: Vec<WorkerId>,
    pub room_id: Option<String>,
    pub work_speed_permille: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerNeedsView {
    pub food: u16,
    pub rest: u16,
    pub joy: u16,
    pub bladder: u16,
    pub food_delta: i8,
    pub rest_delta: i8,
    pub joy_delta: i8,
    pub bladder_delta: i8,
    pub punch_in_count: u32,
    pub punch_out_count: u32,
    pub slack_count: u32,
    pub personal_break_ms: u64,
    pub overtime_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarView {
    pub day_index: u32,
    pub hour_of_day: u8,
    pub minute_of_hour: u8,
    pub phase_of_day: String,
    pub ambient_light_permille: u16,
    pub ms_per_game_hour: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerMetricsView {
    pub idle_ms: u64,
    pub walking_ms: u64,
    pub manual_work_ms: u64,
    pub cleaning_ms: u64,
    pub waiting_fault_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerView {
    pub id: WorkerId,
    pub name_zh: String,
    pub pos: GridPos,
    pub motion: Option<WorkerMotion>,
    pub active: bool,
    pub preferences: BTreeMap<WorkCategory, u8>,
    pub assignment_id: Option<AssignmentId>,
    pub assignment_kind: Option<WorkRequestKind>,
    pub step_zh: Option<String>,
    pub carried_sample: Option<SampleId>,
    pub carried_materials: BTreeMap<MaterialId, u64>,
    pub carried_tool: Option<ToolId>,
    pub metrics: WorkerMetricsView,
    pub step_kind: Option<String>,
    pub target_station_id: Option<StationId>,
    pub step_progress_permille: Option<u16>,
    pub attendance: Option<String>,
    pub is_slacking: bool,
    pub needs: Option<WorkerNeedsView>,
    pub schedule: Option<Vec<TimeAssignment>>,
    pub current_time_assignment: Option<TimeAssignment>,
    pub shift_label_zh: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleView {
    pub id: SampleId,
    pub order_id: OrderId,
    pub order_code: String,
    pub location_kind: String,
    pub location_zh: String,
    pub holder_id: String,
    pub current_stage_index: usize,
    pub current_stage_zh: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderView {
    pub id: OrderId,
    pub order_code: String,
    pub recipe_id: RecipeId,
    pub recipe_name_zh: String,
    pub sample_id: SampleId,
    pub priority: OrderPriority,
    pub priority_zh: String,
    pub created_at_ms: SimTime,
    pub current_stage_index: usize,
    pub total_stages: usize,
    pub current_stage_zh: String,
    pub completed: bool,
    pub completed_at_ms: Option<SimTime>,
    pub blocked: bool,
    pub waiting_reasons: Vec<WaitingReason>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialView {
    pub material_id: MaterialId,
    pub name_zh: String,
    pub unit_zh: String,
    pub total_received: u64,
    pub shelf_available_total: u64,
    pub shelf_reserved: u64,
    pub shelf_reservable: u64,
    pub issued_unconsumed: u64,
    pub consumed: u64,
    pub scrapped: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolView {
    pub id: ToolId,
    pub name_zh: String,
    pub dock_station_id: StationId,
    pub accepting_reservations: bool,
    pub state_kind: String,
    pub state_zh: String,
    pub holder_worker_id: Option<WorkerId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationView {
    pub token: ReservationTokenId,
    pub owner_kind: String,
    pub owner_id: String,
    pub worker_id: Option<WorkerId>,
    pub target_kind: String,
    pub target_id: String,
    pub qty: u64,
    pub created_at_ms: SimTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldSummaryView {
    pub total_orders: usize,
    pub completed_orders: usize,
    pub in_progress_orders: usize,
    pub blocked_orders: usize,
    pub all_orders_completed: bool,
    pub lab_settled_and_clean: bool,
    pub has_pending_effective_events: bool,
    pub next_effective_event_ms: Option<SimTime>,
    pub completed_order_durations_ms: Vec<u64>,
    pub avg_completed_order_duration_ms: Option<u64>,
    pub events_processed_total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldView {
    pub scenario_id: String,
    pub scenario_name_zh: String,
    pub scenario_hash: StateHash,
    pub state_hash: StateHash,
    pub now_ms: SimTime,
    pub map: MapDef,
    pub stations: Vec<StationView>,
    pub workers: Vec<WorkerView>,
    pub samples: Vec<SampleView>,
    pub orders: Vec<OrderView>,
    pub materials: Vec<MaterialView>,
    pub tools: Vec<ToolView>,
    pub reservations: Vec<ReservationView>,
    pub waiting_reasons: Vec<WaitingReason>,
    pub recent_events: Vec<AuditEvent>,
    pub summary: WorldSummaryView,
    pub calendar: Option<CalendarView>,
    pub god_mode: bool,
    pub god_mode_tainted: bool,
    pub standing_policies: StandingPolicySet,
    pub pending_deliveries: BTreeMap<MaterialId, u8>,
    pub scorecard: AgentScorecard,
    pub affordances: LegalActionSpace,
    #[serde(default)]
    pub work_selection_mode: WorkSelectionMode,
    #[serde(default)]
    pub worker_work_modes: BTreeMap<WorkerId, WorkSelectionMode>,
    #[serde(default)]
    pub tasks: Vec<TaskView>,
    #[serde(default)]
    pub work_directives: BTreeMap<WorkerId, WorkDirective>,
    #[serde(default)]
    pub work_queues: BTreeMap<WorkerId, Vec<WorkDirective>>,
    #[serde(default)]
    pub pending_job_interruptions: BTreeMap<WorkerId, crate::jobs::JobCondition>,
    #[serde(default)]
    pub worker_decisions: BTreeMap<WorkerId, crate::think_tree::DecisionTrace>,
    #[serde(default)]
    pub return_to_work_until: BTreeMap<WorkerId, SimTime>,
}
