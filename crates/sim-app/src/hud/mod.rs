mod colonist_bar;
mod gizmo_bar;
mod inspect_pane;
mod itab;
mod presets;
mod task_graph_ui;
mod time_controls;
mod top_bar;
mod widgets;

pub use presets::ScenarioPreset;

use self::colonist_bar::render_colonist_bar;
use self::gizmo_bar::render_gizmo_bar;
use self::inspect_pane::render_inspect_pane_body;
use self::itab::render_itab_contents;
use self::time_controls::render_time_controls;
use self::top_bar::{render_pause_outline, render_top_bars};
use self::widgets::track_rect;
use crate::theme::{
    AMBER_BRIGHT, SLATE_BORDER, SLATE_BORDER_LIGHT, SLATE_HEADER, SLATE_PANEL_TRANSLUCENT,
    TEXT_PRIMARY,
};
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Color32, Margin, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{GridPos, StationId, TaskId, TaskStatus, WorkerId, WorldView};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InspectTab {
    Bills,
    History,
    Logs,
}

#[derive(Clone, Debug)]
pub enum HudAction {
    SelectTarget(SelectedTarget),
    FocusWorker(WorkerId),
    FocusStation(StationId),
    SelectPreset(ScenarioPreset),
    EnqueueManualCheck,
    EnqueueAutonomousCheck,
    EnqueueSampleProcess,
    RestockReagent,
    QuickSaveSnapshot,
    QuickLoadSnapshot,
    CancelMostRelevant,
    CancelTask(TaskId),
    TogglePause,
    SetSpeed(u32),
    StepOne,
    StepFive,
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
    selected: SelectedTarget,
    open_tab: &mut Option<InspectTab>,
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
        336.0_f32
    } else {
        382.0_f32
    };
    render_inspect_area(
        ctx,
        screen,
        pointer,
        pane_w,
        view,
        selected,
        open_tab,
        subtick_alpha,
        &mut actions,
        &mut pointer_over_hud,
    );
    render_gizmo_bar(
        ctx,
        screen,
        pointer,
        view,
        pane_w,
        has_snapshot,
        &mut actions,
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
fn render_inspect_area(
    ctx: &egui::Context,
    screen: Rect,
    pointer: Option<Pos2>,
    pane_w: f32,
    view: &WorldView,
    selected: SelectedTarget,
    open_tab: &mut Option<InspectTab>,
    subtick_alpha: f32,
    actions: &mut Vec<HudAction>,
    pointer_over_hud: &mut bool,
) {
    let inspect_area = egui::Area::new(egui::Id::new("hud_inspect_pane"))
        .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(12.0_f32, -12.0_f32))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_width(pane_w);
            if let Some(tab) = *open_tab {
                egui::Frame::none()
                    .fill(SLATE_PANEL_TRANSLUCENT)
                    .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
                    .rounding(Rounding::same(2.0))
                    .inner_margin(Margin::same(8.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(pane_w - 18.0_f32);
                        let drawer_h = if screen.height() >= 820.0_f32 {
                            238.0_f32
                        } else {
                            188.0_f32
                        };
                        ui.set_height(drawer_h);
                        render_itab_contents(ui, tab, view, actions);
                    });
            }

            render_itab_strip(ui, view, open_tab);

            egui::Frame::none()
                .fill(SLATE_PANEL_TRANSLUCENT)
                .stroke(Stroke::new(1.0_f32, SLATE_BORDER_LIGHT))
                .rounding(Rounding::same(2.0))
                .inner_margin(Margin::same(10.0_f32))
                .show(ui, |ui| {
                    ui.set_width(pane_w - 22.0_f32);
                    ui.set_height(142.0_f32);
                    render_inspect_pane_body(ui, view, selected, subtick_alpha, actions);
                });
        });
    track_rect(
        screen,
        pointer,
        inspect_area.response.rect,
        pointer_over_hud,
    );
}

fn render_itab_strip(ui: &mut egui::Ui, view: &WorldView, open_tab: &mut Option<InspectTab>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0_f32;
        let active_bills = view
            .tasks
            .iter()
            .filter(|t| {
                !matches!(
                    t.status,
                    TaskStatus::Completed { .. }
                        | TaskStatus::Cancelled { .. }
                        | TaskStatus::Expired { .. }
                        | TaskStatus::Skipped
                )
            })
            .count();
        let tabs = [
            (InspectTab::Bills, format!("任务单 ({active_bills})")),
            (
                InspectTab::History,
                format!(
                    "记录 ({})",
                    view.completions.len() + view.cancellations.len()
                ),
            ),
            (InspectTab::Logs, format!("日志 ({})", view.logs.len())),
        ];
        for (tab_kind, label) in tabs {
            let is_open = *open_tab == Some(tab_kind);
            let resp = ui.add_sized(
                Vec2::new(96.0_f32, 26.0_f32),
                egui::Button::new(egui::RichText::new(label).size(11.0).color(if is_open {
                    AMBER_BRIGHT
                } else {
                    TEXT_PRIMARY
                }))
                .fill(if is_open {
                    SLATE_HEADER
                } else {
                    Color32::from_rgb(20, 25, 32)
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if is_open { AMBER_BRIGHT } else { SLATE_BORDER },
                ))
                .rounding(Rounding {
                    nw: 2.0,
                    ne: 2.0,
                    sw: 0.0,
                    se: 0.0,
                }),
            );
            if resp.clicked() {
                *open_tab = if is_open { None } else { Some(tab_kind) };
            }
        }
    });
}
