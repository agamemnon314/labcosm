use crate::ids::{
    AssignmentId, MaterialId, OperationId, OrderId, RecipeId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
use crate::scenario::WorkCategory;
use crate::spatial::GridPos;
use crate::time::SimTime;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderPriority {
    Low,
    Normal,
    High,
    Urgent,
}

impl OrderPriority {
    pub fn urgency_rank(self) -> u8 {
        match self {
            Self::Urgent => 0,
            Self::High => 1,
            Self::Normal => 2,
            Self::Low => 3,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Urgent => "紧急",
            Self::High => "高",
            Self::Normal => "普通",
            Self::Low => "低",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OrderStatus {
    Active,
    Completed { completed_at_ms: SimTime },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentOrder {
    pub id: OrderId,
    pub order_code: String,
    pub recipe_id: RecipeId,
    pub sample_id: SampleId,
    pub priority: OrderPriority,
    pub created_at_ms: SimTime,
    pub current_stage_index: usize,
    pub status: OrderStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkRequestKind {
    AdvanceSampleStage {
        order_id: OrderId,
        sample_id: SampleId,
        stage_index: usize,
        category: WorkCategory,
        target_station_id: StationId,
    },
    CleanStation {
        station_id: StationId,
        tool_id: ToolId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkRequest {
    pub id: WorkRequestId,
    pub kind: WorkRequestKind,
    pub created_at_ms: SimTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssignmentStep {
    /// Walk to storage to pick up required consumables.
    WalkToStorageForMaterials {
        storage_id: StationId,
        goal: GridPos,
    },
    /// Walk to sample's current station to pick it up.
    WalkToSampleSource {
        source_station_id: StationId,
        goal: GridPos,
    },
    /// Walk to target processing/archive station entry.
    WalkToTargetStation { goal: GridPos },
    /// Arrived at target station, waiting for fault repair before starting manual work.
    WaitStationRepairForSetup { station_id: StationId },
    /// Currently performing manual work (`Operation` active).
    PerformingManualStage { operation_id: OperationId },
    /// Clean flow: walk to tool dock to check out tool.
    WalkToToolDockForCheckout { dock_id: StationId, goal: GridPos },
    /// Clean flow: walk with tool to dirty station.
    WalkToDirtyStation { goal: GridPos },
    /// Clean flow: arrived at dirty station, waiting for fault repair before cleaning.
    WaitStationRepairForClean { station_id: StationId },
    /// Clean flow: currently performing cleaning (`Operation` active).
    PerformingClean { operation_id: OperationId },
    /// Clean flow: walk back to tool dock to return shared tool.
    WalkToToolDockForReturn { dock_id: StationId, goal: GridPos },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub id: AssignmentId,
    pub work_request_id: WorkRequestId,
    pub worker_id: WorkerId,
    pub kind: WorkRequestKind,
    pub step: AssignmentStep,
    pub started_at_ms: SimTime,
    /// Reservation tokens owned directly by this Assignment.
    pub worker_token: ReservationTokenId,
    pub sample_token: Option<ReservationTokenId>,
    pub material_tokens: BTreeMap<MaterialId, (ReservationTokenId, u64)>,
    pub station_token: Option<ReservationTokenId>,
    pub tool_token: Option<ReservationTokenId>,
    /// Consumables already picked from storage and carried by worker (`issued_unconsumed`).
    pub carried_materials: BTreeMap<MaterialId, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    ManualStage,
    AutoStage,
    Cleaning,
}

impl OperationKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::ManualStage => "人工上机",
            Self::AutoStage => "无人值守自动运行",
            Self::Cleaning => "设备清洁",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: OperationId,
    pub kind: OperationKind,
    pub station_id: StationId,
    pub worker_id: Option<WorkerId>,
    pub assignment_id: Option<AssignmentId>,
    pub order_id: Option<OrderId>,
    pub sample_id: Option<SampleId>,
    pub stage_index: Option<usize>,
    pub tool_id: Option<ToolId>,
    pub station_token: ReservationTokenId,
    pub generation: u64,
    pub total_duration_ms: u64,
    pub remaining_ms: u64,
    pub segment_started_at_ms: SimTime,
    pub paused_by_fault: bool,
}
