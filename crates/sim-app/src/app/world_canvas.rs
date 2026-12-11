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
    pub target: Option<SelectedTarget>,
}

impl WorldCanvas<'_> {
    pub fn show(
        &self,
        ctx: &egui::Context,
        camera: &mut MapCamera,
        space: CanvasViewport,
        overlay: impl FnOnce(&Painter, &CameraProjection, GridPos),
    ) -> Option<MapClick> {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SLATE_BG))
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                let sense = match space {
                    CanvasViewport::Editor => Sense::click_and_drag(),
                    CanvasViewport::Simulation { .. } => Sense::click_and_drag(),
                };
                let response = ui.allocate_rect(rect, sense);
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
                if camera.update_in(ctx, viewport, self.view.room, blocked, primary_drag, dt) {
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
                if blocked || !response.clicked() {
                    return None;
                }
                let pos = response.interact_pointer_pos()?;
                Some(MapClick {
                    cell: proj.screen_to_grid(pos)?,
                    target: art::hit_test_entity(self.view, self.visuals, &proj, pos),
                })
            })
            .inner
    }
}
