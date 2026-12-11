use crate::art;
use crate::camera::{CameraProjection, MapCamera};
use crate::hud::TasksUiState;
use crate::theme::SLATE_BG;
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Painter, Rect, Sense};
use sim_core::{GridPos, WorldView};

pub(super) enum CanvasViewport {
    Simulation { viewport: Rect, over_hud: bool },
    Editor,
}

pub(super) struct WorldCanvas<'a> {
    pub view: &'a WorldView,
    pub visuals: &'a VisualStateTracker,
    pub selected: Option<SelectedTarget>,
    pub tasks: &'a TasksUiState,
    pub now: f64,
    pub subtick: f32,
}

pub(super) struct MapClick {
    pub cell: GridPos,
    pub pos: egui::Pos2,
    pub targets: Vec<super::SelectedTarget>,
    pub secondary: bool,
    pub boxed: Option<Vec<sim_core::WorkerId>>,
    pub shift: bool,
}

impl WorldCanvas<'_> {
    pub fn show(
        &self,
        ctx: &egui::Context,
        camera: &mut MapCamera,
        space: CanvasViewport,
        overlay: impl FnOnce(&Painter, &CameraProjection, GridPos),
    ) -> Option<MapClick> {
        self.show_with_input(ctx, camera, space, None, false, overlay)
    }

    pub fn show_with_input(
        &self,
        ctx: &egui::Context,
        camera: &mut MapCamera,
        space: CanvasViewport,
        drag_start: Option<egui::Pos2>,
        keyboard_blocked: bool,
        overlay: impl FnOnce(&Painter, &CameraProjection, GridPos),
    ) -> Option<MapClick> {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SLATE_BG))
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let response = ui.allocate_rect(rect, Sense::click_and_drag());
                let (viewport, blocked, primary_drag) = match space {
                    CanvasViewport::Simulation { viewport, over_hud } => {
                        camera.fit_if_needed(viewport, self.view.room);
                        (viewport, over_hud, camera.pan_tool)
                    }
                    CanvasViewport::Editor => (
                        rect,
                        !response.contains_pointer() && !response.dragged(),
                        true,
                    ),
                };
                let dt = ctx.input(|i| i.stable_dt.min(0.25));
                if !keyboard_blocked
                    && camera.update_in(ctx, viewport, self.view.room, blocked, primary_drag, dt)
                {
                    ctx.request_repaint();
                }
                let proj = camera.projection_in(viewport, self.view.room);
                let pointer = response.hover_pos().filter(|_| !blocked);
                let hover = pointer.and_then(|p| proj.screen_to_grid(p));
                let painter = ui.painter_at(rect);
                art::draw_world(
                    &painter,
                    self.view,
                    self.visuals,
                    &proj,
                    hover,
                    self.selected,
                    self.tasks,
                    self.now,
                    self.subtick,
                );
                if let Some(cell) = hover {
                    overlay(&painter, &proj, cell);
                }
                if blocked {
                    return None;
                }
                let select_box =
                    matches!(space, CanvasViewport::Simulation { .. }) && !primary_drag;
                let dragging = select_box
                    && (response.dragged_by(egui::PointerButton::Primary)
                        || response.drag_stopped_by(egui::PointerButton::Primary));
                let pos = response.interact_pointer_pos()?;
                let mut boxed = None;
                if dragging && let Some(origin) = drag_start {
                    let rect = Rect::from_two_pos(origin, pos);
                    painter.rect_stroke(rect, 0.0, (1.5, crate::theme::INFO_BLUE));
                    if response.drag_stopped_by(egui::PointerButton::Primary) {
                        boxed = Some(
                            self.view
                                .workers
                                .iter()
                                .filter(|w| {
                                    rect.contains(art::worker_screen_center(
                                        self.view,
                                        self.visuals,
                                        &proj,
                                        w,
                                    ))
                                })
                                .map(|w| w.id)
                                .collect(),
                        );
                    }
                }
                let secondary = matches!(space, CanvasViewport::Simulation { .. })
                    && response.secondary_clicked();
                if !response.clicked() && !secondary && boxed.is_none() {
                    return None;
                }
                let cell = proj
                    .screen_to_grid(pos)
                    .or_else(|| boxed.as_ref().map(|_| GridPos { x: 0, y: 0 }))?;
                Some(MapClick {
                    cell,
                    pos,
                    targets: art::hit_test::map_targets(self.view, self.visuals, &proj, pos, cell),
                    secondary,
                    boxed,
                    shift: ctx.input(|i| i.modifiers.shift),
                })
            })
            .inner
    }
}
