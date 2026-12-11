mod colonist_bar;
mod dock_bar;
mod drawer_materials;
mod drawer_misc;
mod drawer_schedule;
mod drawer_tasks;
mod inspect_pane;
pub(crate) use inspect_pane::format_skills_cn;
mod management_work;
pub(crate) use management_work::management_work;
mod physical_controls;
mod physical_status;
mod presets;
mod task_dag;
mod time_controls;
mod top_bar;
mod widgets;

pub use presets::ScenarioPreset;
pub(crate) use top_bar::developer_presets;

use self::colonist_bar::render_colonist_bar;
use self::dock_bar::render_dock_bar;
pub(crate) use self::drawer_materials::render_materials_drawer;
use self::drawer_misc::render_dispatch_drawer;
pub(crate) use self::drawer_misc::render_logs_drawer;
pub(crate) use self::drawer_schedule::render_schedule_drawer;
pub(crate) use self::drawer_tasks::render_tasks_drawer;
use self::inspect_pane::render_inspect_pane_body;
use self::time_controls::render_time_controls;
use self::top_bar::{render_pause_outline, render_top_bars};
use self::widgets::track_rect;
use crate::theme::{
    AMBER_BRIGHT, SLATE_BORDER_LIGHT, SLATE_HEADER, SLATE_PANEL_TRANSLUCENT, TEXT_MUTED,
    TEXT_PRIMARY,
};
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Margin, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    DispatchPolicy, GridPos, ReagentId, RoomId, SampleId, SopId, StationId, TaskId, WorkerId,
    WorldIntervention, WorldView,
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

impl MainDrawer {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Tasks => "任务流程 / 工序与阻塞诊断",
            Self::Schedule => "班次排班与中央调度策略",
            Self::Materials => "试剂台账与物理样本追踪",
            Self::Logs => "完工记录与运行事件日志",
            Self::Dispatch => "手动插单与调试工具",
        }
    }
}

#[derive(Clone, Debug)]
pub enum HudAction {
    OpenFacilityMap,
    SelectTarget(SelectedTarget),
    FocusWorker(WorkerId),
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
    QuickSaveSnapshot,
    QuickLoadSnapshot,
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
    QuitApp,
}

pub struct HudOutput {
    pub actions: Vec<HudAction>,
    pub pointer_over_hud: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn render_rimworld_hud(
    ctx: &egui::Context,
    view: &WorldView,
    visuals: &VisualStateTracker,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    selected: SelectedTarget,
    open_drawer: &mut Option<MainDrawer>,
    tasks_ui: &mut TasksUiState,
    speed_multiplier: u32,
    hover_cell: Option<GridPos>,
    now_secs: f64,
    subtick_alpha: f32,
    zoom: f32,
    has_snapshot: bool,
) -> HudOutput {
    let mut actions = Vec::new();
    let screen = ctx.screen_rect();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let mut pointer_over_hud = false;

    render_pause_outline(ctx, screen, view.paused);
    render_top_bars(
        ctx,
        screen,
        pointer,
        view,
        visuals,
        preset,
        demo_script_enabled,
        has_snapshot,
        now_secs,
        &mut actions,
        &mut pointer_over_hud,
    );
    render_colonist_bar(
        ctx,
        screen,
        pointer,
        view,
        selected,
        now_secs,
        &mut actions,
        &mut pointer_over_hud,
    );

    let pane_w = if screen.width() < 1180.0_f32 {
        356.0_f32
    } else {
        396.0_f32
    };
    render_left_cluster(
        ctx,
        screen,
        pointer,
        pane_w,
        view,
        preset,
        demo_script_enabled,
        selected,
        open_drawer,
        tasks_ui,
        subtick_alpha,
        &mut actions,
        &mut pointer_over_hud,
    );
    render_dock_bar(
        ctx,
        screen,
        pointer,
        view,
        pane_w,
        open_drawer,
        &mut pointer_over_hud,
    );
    render_time_controls(
        ctx,
        screen,
        pointer,
        view,
        speed_multiplier,
        hover_cell,
        zoom,
        &mut actions,
        &mut pointer_over_hud,
    );

    HudOutput {
        actions,
        pointer_over_hud,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_left_cluster(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    pane_w: f32,
    view: &WorldView,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    selected: SelectedTarget,
    open_drawer: &mut Option<MainDrawer>,
    tasks_ui: &mut TasksUiState,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let left_area = egui::Area::new(egui::Id::new("hud_inspect_pane"))
        .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(12.0_f32, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_width(pane_w);
            if let Some(drawer) = *open_drawer {
                render_drawer_panel(
                    ui,
                    screen,
                    pane_w,
                    view,
                    preset,
                    demo_script_enabled,
                    selected,
                    open_drawer,
                    tasks_ui,
                    drawer,
                    actions,
                );
                ui.add_space(6.0_f32);
            }
            egui::Frame::none()
                .fill(SLATE_PANEL_TRANSLUCENT)
                .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
                .rounding(Rounding::same(3.0))
                .inner_margin(Margin::same(10.0_f32))
                .show(ui, |ui| {
                    ui.set_width(pane_w - 22.0_f32);
                    ui.set_height(180.0_f32);
                    egui::ScrollArea::vertical()
                        .id_salt("inspect_pane_scroll")
                        .show(ui, |ui| {
                            render_inspect_pane_body(ui, view, selected, subtick_alpha, actions);
                        });
                });
        });
    track_rect(screen, pointer, left_area.response.rect, pointer_over_hud);
}

#[allow(clippy::too_many_arguments)]
fn render_drawer_panel(
    ui: &mut egui::Ui,
    screen: Rect,
    pane_w: f32,
    view: &WorldView,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    selected: SelectedTarget,
    open_drawer: &mut Option<MainDrawer>,
    tasks_ui: &mut TasksUiState,
    drawer: MainDrawer,
    actions: &mut Vec<HudAction>,
) {
    egui::Frame::none()
        .fill(SLATE_PANEL_TRANSLUCENT)
        .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
        .rounding(Rounding::same(3.0))
        .inner_margin(Margin::same(8.0_f32))
        .show(ui, |ui| {
            ui.set_width(pane_w - 18.0_f32);
            let drawer_h = if screen.height() >= 820.0_f32 {
                306.0_f32
            } else {
                204.0_f32
            };
            ui.set_height(drawer_h);
            egui::Frame::none()
                .fill(SLATE_HEADER)
                .rounding(Rounding::same(2.0))
                .inner_margin(Margin::symmetric(8.0_f32, 4.0_f32))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(drawer.title())
                                .strong()
                                .size(12.0)
                                .color(AMBER_BRIGHT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(
                                    egui::RichText::new("收起").size(10.5).color(TEXT_PRIMARY),
                                )
                                .on_hover_text("收起抽屉面板 [Esc]")
                                .clicked()
                            {
                                *open_drawer = None;
                            }
                            ui.label(
                                egui::RichText::new("Esc")
                                    .monospace()
                                    .size(9.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                });
            ui.add_space(4.0_f32);
            match drawer {
                MainDrawer::Tasks => {
                    render_tasks_drawer(ui, view, Some(selected), tasks_ui, actions)
                }
                MainDrawer::Schedule => render_schedule_drawer(ui, view, actions),
                MainDrawer::Materials => render_materials_drawer(ui, view, actions),
                MainDrawer::Logs => render_logs_drawer(ui, view),
                MainDrawer::Dispatch => {
                    render_dispatch_drawer(
                        ui,
                        view,
                        preset,
                        demo_script_enabled,
                        selected,
                        actions,
                    );
                }
            }
        });
}
