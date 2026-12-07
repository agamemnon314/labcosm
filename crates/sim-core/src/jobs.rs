use crate::ids::{
    AssignmentId, MaterialId, OperationId, OrderId, RecipeId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
use crate::scenario::WorkCategory;
use crate::spatial::GridPos;
use crate::think_tree::PersonalActivityKind;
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
    Personal {
        activity: PersonalActivityKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_station_id: Option<StationId>,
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
    /// Derived view only; an ended driver is removed before the next observation.
    Finished,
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
    /// Personal/attendance/needs flow: walk to facility or wander tile.
    WalkToPersonalFacility {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        station_id: Option<StationId>,
        goal: GridPos,
    },
    /// Personal/attendance/needs flow: occupying facility or wandering.
    PerformingPersonal {
        operation_id: OperationId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        station_id: Option<StationId>,
        activity: PersonalActivityKind,
    },
    /// Clock-out exit walk to campus gate.
    WalkToGateToExit { gate_id: StationId, goal: GridPos },
}

impl AssignmentStep {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::WalkToStorageForMaterials { .. } => "walk_to_storage",
            Self::WalkToSampleSource { .. } => "walk_to_sample_source",
            Self::WalkToTargetStation { .. } => "walk_to_target_station",
            Self::WaitStationRepairForSetup { .. } => "wait_station_repair_setup",
            Self::PerformingManualStage { .. } => "performing_manual_stage",
            Self::WalkToToolDockForCheckout { .. } => "walk_to_tool_dock_checkout",
            Self::WalkToDirtyStation { .. } => "walk_to_dirty_station",
            Self::WaitStationRepairForClean { .. } => "wait_station_repair_clean",
            Self::PerformingClean { .. } => "performing_clean",
            Self::WalkToToolDockForReturn { .. } => "walk_to_tool_dock_return",
            Self::WalkToPersonalFacility { .. } => "walk_to_personal_facility",
            Self::PerformingPersonal { activity, .. } => match activity {
                PersonalActivityKind::PunchIn => "performing_punch_in",
                PersonalActivityKind::PunchOut => "performing_punch_out",
                PersonalActivityKind::EatMeal => "performing_eat",
                PersonalActivityKind::UseRestroom => "performing_restroom",
                PersonalActivityKind::RestCoffee => "performing_rest_coffee",
                PersonalActivityKind::SlackPhone
                | PersonalActivityKind::SlackCoffeeChat
                | PersonalActivityKind::SlackWander => "performing_slack",
                PersonalActivityKind::IdleWander => "performing_wander",
            },
            Self::WalkToGateToExit { .. } => "walk_to_gate_exit",
        }
    }

    pub fn target_station_id(&self, kind: &WorkRequestKind) -> Option<StationId> {
        match self {
            Self::Finished => None,
            Self::WalkToStorageForMaterials { storage_id, .. } => Some(storage_id.clone()),
            Self::WalkToSampleSource {
                source_station_id, ..
            } => Some(source_station_id.clone()),
            Self::WalkToTargetStation { .. } | Self::PerformingManualStage { .. } => match kind {
                WorkRequestKind::AdvanceSampleStage {
                    target_station_id, ..
                } => Some(target_station_id.clone()),
                _ => None,
            },
            Self::WaitStationRepairForSetup { station_id }
            | Self::WaitStationRepairForClean { station_id } => Some(station_id.clone()),
            Self::WalkToToolDockForCheckout { dock_id, .. }
            | Self::WalkToToolDockForReturn { dock_id, .. } => Some(dock_id.clone()),
            Self::WalkToDirtyStation { .. } | Self::PerformingClean { .. } => match kind {
                WorkRequestKind::CleanStation { station_id, .. } => Some(station_id.clone()),
                _ => None,
            },
            Self::WalkToPersonalFacility { station_id, .. }
            | Self::PerformingPersonal { station_id, .. } => station_id.clone(),
            Self::WalkToGateToExit { gate_id, .. } => Some(gate_id.clone()),
        }
    }
}

/// Why a job ended. These are lifecycle outcomes, not new work-selection policies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobCondition {
    Succeeded,
    Incompletable,
    InterruptForced,
    InterruptOptional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptOutcome {
    NoJob,
    Interrupted,
    /// The worker must finish the physical commitment before switching jobs.
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MovePurpose {
    Storage { station_id: StationId },
    Sample { station_id: StationId },
    Stage,
    ToolCheckout { dock_id: StationId },
    Cleaning,
    ToolReturn { dock_id: StationId },
    Personal { station_id: Option<StationId> },
    Exit { gate_id: StationId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationWork {
    Setup,
    Cleaning,
}

/// Serializable actions rather than closures. A driver composes the same movement,
/// condition, pickup and asynchronous-operation actions into domain workflows.
/// Only `cursor` advances; operations complete by signalling the waiting action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Toil {
    Move {
        goal: GridPos,
        purpose: MovePurpose,
    },
    IssueMaterials {
        storage_id: StationId,
    },
    PickUpSample {
        source_station_id: StationId,
    },
    WaitForStation {
        station_id: StationId,
        work: StationWork,
    },
    ManualStage,
    TakeTool {
        dock_id: StationId,
    },
    CleanStation,
    ReturnTool {
        dock_id: StationId,
    },
    UseFacility {
        station_id: Option<StationId>,
        activity: PersonalActivityKind,
    },
    ExitCampus {
        gate_id: StationId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobDriver {
    pub toils: Vec<Toil>,
    pub cursor: usize,
    /// The active asynchronous action; operation generations own stale-event checks.
    pub waiting_operation: Option<OperationId>,
}

impl JobDriver {
    pub fn new(toils: Vec<Toil>) -> Self {
        Self {
            toils,
            cursor: 0,
            waiting_operation: None,
        }
    }

    pub fn current(&self) -> Option<&Toil> {
        self.toils.get(self.cursor)
    }

    pub fn advance_stage(
        storage: Option<(StationId, GridPos)>,
        source: (StationId, GridPos),
        target: (StationId, GridPos),
    ) -> Self {
        let mut toils = Vec::new();
        if let Some((storage_id, goal)) = storage {
            toils.push(Toil::Move {
                goal,
                purpose: MovePurpose::Storage {
                    station_id: storage_id.clone(),
                },
            });
            toils.push(Toil::IssueMaterials { storage_id });
        }
        toils.extend([
            Toil::Move {
                goal: source.1,
                purpose: MovePurpose::Sample {
                    station_id: source.0.clone(),
                },
            },
            Toil::PickUpSample {
                source_station_id: source.0,
            },
            Toil::Move {
                goal: target.1,
                purpose: MovePurpose::Stage,
            },
            Toil::WaitForStation {
                station_id: target.0,
                work: StationWork::Setup,
            },
            Toil::ManualStage,
        ]);
        Self::new(toils)
    }

    pub fn clean(dock: (StationId, GridPos), station: (StationId, GridPos)) -> Self {
        Self::new(vec![
            Toil::Move {
                goal: dock.1,
                purpose: MovePurpose::ToolCheckout {
                    dock_id: dock.0.clone(),
                },
            },
            Toil::TakeTool {
                dock_id: dock.0.clone(),
            },
            Toil::Move {
                goal: station.1,
                purpose: MovePurpose::Cleaning,
            },
            Toil::WaitForStation {
                station_id: station.0,
                work: StationWork::Cleaning,
            },
            Toil::CleanStation,
            Toil::Move {
                goal: dock.1,
                purpose: MovePurpose::ToolReturn {
                    dock_id: dock.0.clone(),
                },
            },
            Toil::ReturnTool { dock_id: dock.0 },
        ])
    }

    pub fn personal(
        activity: PersonalActivityKind,
        station_id: Option<StationId>,
        goal: GridPos,
        exit: Option<(StationId, GridPos)>,
    ) -> Self {
        let mut toils = vec![
            Toil::Move {
                goal,
                purpose: MovePurpose::Personal {
                    station_id: station_id.clone(),
                },
            },
            Toil::UseFacility {
                station_id,
                activity,
            },
        ];
        if let Some((gate_id, goal)) = exit {
            toils.push(Toil::Move {
                goal,
                purpose: MovePurpose::Exit {
                    gate_id: gate_id.clone(),
                },
            });
            toils.push(Toil::ExitCampus { gate_id });
        }
        Self::new(toils)
    }

    fn last_goal(&self) -> GridPos {
        self.toils[..self.cursor.min(self.toils.len())]
            .iter()
            .rev()
            .find_map(|t| {
                if let Toil::Move { goal, .. } = t {
                    Some(*goal)
                } else {
                    None
                }
            })
            .unwrap_or(GridPos::new(0, 0))
    }

    pub fn step(&self) -> AssignmentStep {
        match self.current() {
            None => AssignmentStep::Finished,
            Some(Toil::Move { goal, purpose }) => match purpose {
                MovePurpose::Storage { station_id } => AssignmentStep::WalkToStorageForMaterials {
                    storage_id: station_id.clone(),
                    goal: *goal,
                },
                MovePurpose::Sample { station_id } => AssignmentStep::WalkToSampleSource {
                    source_station_id: station_id.clone(),
                    goal: *goal,
                },
                MovePurpose::Stage => AssignmentStep::WalkToTargetStation { goal: *goal },
                MovePurpose::ToolCheckout { dock_id } => {
                    AssignmentStep::WalkToToolDockForCheckout {
                        dock_id: dock_id.clone(),
                        goal: *goal,
                    }
                }
                MovePurpose::Cleaning => AssignmentStep::WalkToDirtyStation { goal: *goal },
                MovePurpose::ToolReturn { dock_id } => AssignmentStep::WalkToToolDockForReturn {
                    dock_id: dock_id.clone(),
                    goal: *goal,
                },
                MovePurpose::Personal { station_id } => AssignmentStep::WalkToPersonalFacility {
                    station_id: station_id.clone(),
                    goal: *goal,
                },
                MovePurpose::Exit { gate_id } => AssignmentStep::WalkToGateToExit {
                    gate_id: gate_id.clone(),
                    goal: *goal,
                },
            },
            Some(Toil::WaitForStation { station_id, work }) => match work {
                StationWork::Setup => AssignmentStep::WaitStationRepairForSetup {
                    station_id: station_id.clone(),
                },
                StationWork::Cleaning => AssignmentStep::WaitStationRepairForClean {
                    station_id: station_id.clone(),
                },
            },
            Some(Toil::ManualStage) => self.waiting_operation.map_or(
                AssignmentStep::WalkToTargetStation {
                    goal: self.last_goal(),
                },
                |operation_id| AssignmentStep::PerformingManualStage { operation_id },
            ),
            Some(Toil::CleanStation) => self.waiting_operation.map_or(
                AssignmentStep::WalkToDirtyStation {
                    goal: self.last_goal(),
                },
                |operation_id| AssignmentStep::PerformingClean { operation_id },
            ),
            Some(Toil::UseFacility {
                station_id,
                activity,
            }) => self.waiting_operation.map_or(
                AssignmentStep::WalkToPersonalFacility {
                    station_id: station_id.clone(),
                    goal: self.last_goal(),
                },
                |operation_id| AssignmentStep::PerformingPersonal {
                    operation_id,
                    station_id: station_id.clone(),
                    activity: *activity,
                },
            ),
            Some(Toil::IssueMaterials { storage_id }) => {
                AssignmentStep::WalkToStorageForMaterials {
                    storage_id: storage_id.clone(),
                    goal: self.last_goal(),
                }
            }
            Some(Toil::PickUpSample { source_station_id }) => AssignmentStep::WalkToSampleSource {
                source_station_id: source_station_id.clone(),
                goal: self.last_goal(),
            },
            Some(Toil::TakeTool { dock_id }) => AssignmentStep::WalkToToolDockForCheckout {
                dock_id: dock_id.clone(),
                goal: self.last_goal(),
            },
            Some(Toil::ReturnTool { dock_id }) => AssignmentStep::WalkToToolDockForReturn {
                dock_id: dock_id.clone(),
                goal: self.last_goal(),
            },
            Some(Toil::ExitCampus { gate_id }) => AssignmentStep::WalkToGateToExit {
                gate_id: gate_id.clone(),
                goal: self.last_goal(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub id: AssignmentId,
    pub work_request_id: WorkRequestId,
    pub worker_id: WorkerId,
    pub kind: WorkRequestKind,
    /// The persisted program and cursor are the sole execution state.
    pub driver: JobDriver,
    pub started_at_ms: SimTime,
    /// Reservation tokens owned directly by this Assignment.
    pub worker_token: ReservationTokenId,
    pub sample_token: Option<ReservationTokenId>,
    pub material_tokens: BTreeMap<MaterialId, (ReservationTokenId, u64)>,
    pub station_token: Option<ReservationTokenId>,
    pub tool_token: Option<ReservationTokenId>,
    /// Facility capacity is reserved during both travel and use.
    pub facility_token: Option<ReservationTokenId>,
    /// Consumables already picked from storage and carried by worker (`issued_unconsumed`).
    pub carried_materials: BTreeMap<MaterialId, u64>,
}

impl Assignment {
    pub fn step(&self) -> AssignmentStep {
        self.driver.step()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    ManualStage,
    AutoStage,
    Cleaning,
    Personal,
}

impl OperationKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::ManualStage => "人工上机",
            Self::AutoStage => "无人值守自动运行",
            Self::Cleaning => "设备清洁",
            Self::Personal => "个人生活/考勤",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: OperationId,
    pub kind: OperationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station_id: Option<StationId>,
    pub worker_id: Option<WorkerId>,
    pub assignment_id: Option<AssignmentId>,
    pub order_id: Option<OrderId>,
    pub sample_id: Option<SampleId>,
    pub stage_index: Option<usize>,
    pub tool_id: Option<ToolId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station_token: Option<ReservationTokenId>,
    pub generation: u64,
    pub total_duration_ms: u64,
    pub remaining_ms: u64,
    pub segment_started_at_ms: SimTime,
    pub paused_by_fault: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_activity: Option<PersonalActivityKind>,
}
