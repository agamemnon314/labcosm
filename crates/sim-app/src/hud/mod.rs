mod drawer_materials;
mod drawer_misc;
mod drawer_schedule;
mod drawer_tasks;
mod management_work;
mod physical_controls;
mod presets;
mod task_dag;
mod widgets;

pub(crate) use drawer_materials::render_materials_drawer;
pub(crate) use drawer_misc::render_logs_drawer;
pub(crate) use drawer_schedule::render_schedule_drawer;
pub(crate) use drawer_tasks::render_tasks_drawer;
pub(crate) use management_work::management_work;
pub use presets::ScenarioPreset;
pub(crate) use presets::developer_presets;

use crate::app::selection::SelectedTarget;
use sim_core::{
    DispatchPolicy, ReagentId, RoomId, SampleId, SopId, StationId, TaskId, WorldIntervention,
};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum TasksViewMode {
    #[default]
    Dag,
    List,
}

#[derive(Clone, Debug, Default)]
pub struct TasksUiState {
    pub mode: TasksViewMode,
    pub selected_task: Option<TaskId>,
    pub hovered_task: Option<TaskId>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MainDrawer {
    Tasks,
    Schedule,
    Materials,
    Logs,
    Dispatch,
}

#[derive(Clone, Debug)]
pub enum HudAction {
    SelectTarget(SelectedTarget),
    FocusStation(StationId),
    SelectPreset(ScenarioPreset),
    SetDispatchPolicy(DispatchPolicy),
    EnqueueManualCheck,
    EnqueueAutonomousCheck,
    EnqueueSampleProcess(StationId, SampleId, Option<StationId>),
    EnqueueRoomSanitize(RoomId),
    SubmitNextBatchOrder(SopId, Vec<SampleId>),
    RestockReagent,
    RestockTypedReagent(ReagentId),
    CancelTask(TaskId),
    TogglePause,
    ToggleDemoScript,
    ApplyIntervention(WorldIntervention),
    SetSpeed(u32),
    StepOne,
    StepFive,
    MaintenanceFixture,
    ResetWorld,
    ResetCamera,
}
