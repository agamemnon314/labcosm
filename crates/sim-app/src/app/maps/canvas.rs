use super::{MapEditor, Tool};
use crate::app::world_canvas::{CanvasViewport, WorldCanvas};
use crate::hud::TasksUiState;
use crate::theme::{AMBER_BRIGHT, TEXT_MUTED};
use crate::tween::SelectedTarget;
use eframe::egui::{self, Align2, FontId, Stroke, vec2};
use sim_core::FootprintSize;

impl MapEditor {
    pub(super) fn canvas(&mut self, ctx: &egui::Context) {
        let footprint = match self.tool {
            Tool::Place => Some(self.kind.profile().recommended_footprint),
            Tool::Move => self
                .view
                .stations
                .iter()
                .find(|s| Some(s.id) == self.selected)
                .map(|s| s.footprint_size)
                .or_else(|| self.furniture_at(self.cell).map(|f| f.size)),
            Tool::Furnish | Tool::Wall | Tool::Door | Tool::Erase => Some(FootprintSize::default()),
            Tool::Inspect => None,
        };
        let canvas = WorldCanvas {
            view: &self.view,
            visuals: &self.visuals,
            selected: self.selected.map(SelectedTarget::Station),
            tasks: &TasksUiState::default(),
            now: ctx.input(|i| i.time),
            subtick: 0.0,
        };
        let click = canvas.show(
            ctx,
            &mut self.camera,
            CanvasViewport::Editor,
            |p, proj, cell| {
                if let Some(size) = footprint {
                    p.rect_stroke(
                        proj.footprint_rect(cell, size),
                        0.0,
                        Stroke::new(2.0_f32, AMBER_BRIGHT),
                    );
                }
                p.text(
                    p.clip_rect().left_bottom() + vec2(10.0, -8.0),
                    Align2::LEFT_BOTTOM,
                    format!("X {:02}   Y {:02}", cell.x, cell.y),
                    FontId::monospace(11.0),
                    TEXT_MUTED,
                );
            },
        );
        if let Some(click) = click {
            let result = self.click(click.cell);
            self.message(result.map(|_| ""));
        }
    }
}
