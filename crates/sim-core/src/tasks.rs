//! Read-only task identities and task-board views, independent of selection policy.
//!
//! Tasks are facts derived from the world. Creating a view never allocates a work
//! request or a reservation; those are created only when a worker commits.
use crate::ids::{OrderId, StationId, WorkerId};
use crate::jobs::OrderPriority;
use crate::scenario::WorkCategory;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskId {
    AdvanceOrder {
        order_id: OrderId,
        stage_index: usize,
    },
    /// A station's next cleaning cycle. Completed cleaning work requests are
    /// retained, so their count supplies a stable generation without new state.
    CleanStation { station_id: StationId, cycle: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Available,
    Blocked,
    Claimed,
    Running,
}

impl TaskStatus {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Available => "可领取",
            Self::Blocked => "等待条件",
            Self::Claimed => "已领取",
            Self::Running => "执行中",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskBlockingReason {
    MissingMaterial,
    NoActiveStation,
    StationBusy,
    StationDirty,
    StationFaulted,
    SampleUnavailable,
    CleaningToolUnavailable,
    NoAvailableWorker,
    Unreachable,
    AwaitingDirectiveWorker,
}

impl TaskBlockingReason {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::MissingMaterial => "耗材不足",
            Self::NoActiveStation => "没有启用的匹配设备",
            Self::StationBusy => "设备已占用或预约",
            Self::StationDirty => "设备等待清洁",
            Self::StationFaulted => "设备故障",
            Self::SampleUnavailable => "样品尚不可领取",
            Self::CleaningToolUnavailable => "清洁工具不可用",
            Self::NoAvailableWorker => "没有空闲且可工作的匹配人员",
            Self::Unreachable => "人员到任务地点的路线不通",
            Self::AwaitingDirectiveWorker => "等待指定人员就绪",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    pub id: TaskId,
    pub label_zh: String,
    pub category: WorkCategory,
    pub priority: Option<OrderPriority>,
    pub status: TaskStatus,
    /// Matching stations, including temporarily blocked stations.
    pub station_ids: Vec<StationId>,
    /// Stations whose physical capacity is currently available.
    pub available_station_ids: Vec<StationId>,
    pub claimed_by: Option<WorkerId>,
    /// A pending managerial instruction holds only task intent, no resources.
    pub directed_to: Option<WorkerId>,
    pub blocking_reasons: Vec<TaskBlockingReason>,
}
