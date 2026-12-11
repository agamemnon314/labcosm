use super::{MapEditor, Tool, layout};
use crate::app::input::InputRouter;
use crate::app::world_canvas::{CanvasViewport, WorldCanvas};
use crate::hud::TasksUiState;
use crate::theme::{DANGER_RED, OK_GREEN, TEXT_MUTED};
use crate::tween::SelectedTarget;
use eframe::egui::{self, Align2, FontId, Stroke, vec2};
use sim_core::{EquipmentArchetype, FootprintSize, FurnitureKind, GridPos};

type CursorKey = (GridPos, Tool, EquipmentArchetype, FurnitureKind);

pub(super) struct PreviewHint {
    key: CursorKey,
    answer: Result<&'static str, String>,
}

impl MapEditor {
    fn hint_at(&self, cell: GridPos) -> Result<&'static str, String> {
        match self.proposal(cell)? {
            None => Ok("选择移动对象"),
            Some(plan) if plan == self.plan => Ok("此格无需更改"),
            Some(plan) => layout::preview(&plan).map(|_| "左键确认"),
        }
    }

    pub(super) fn draw_backdrop(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(screen, 0., crate::theme::SLATE_BG);
        let viewport = self.viewport.unwrap_or(screen);
        let proj = self.camera.projection_in(viewport, self.view.room);
        crate::art::draw_world(
            &p.with_clip_rect(viewport),
            &self.view,
            &self.visuals,
            &proj,
            None,
            self.selected.map(SelectedTarget::Station),
            &TasksUiState::default(),
            0.,
            0.,
        );
        p.rect_filled(screen, 0., egui::Color32::from_black_alpha(176));
    }

    fn tool_size(&self) -> Option<FootprintSize> {
        match self.tool {
            Tool::Place => Some(self.kind.profile().recommended_footprint),
            Tool::Move => self
                .view
                .stations
                .iter()
                .find(|s| Some(s.id) == self.selected)
                .map(|s| s.footprint_size)
                .or_else(|| self.furniture_at(self.cell).map(|f| f.size))
                .or(Some(FootprintSize::ONE)),
            Tool::Furnish | Tool::Wall | Tool::Door | Tool::Erase => Some(FootprintSize::ONE),
            Tool::Inspect | Tool::Pan => None,
        }
    }

    pub(super) fn canvas(&mut self, ctx: &egui::Context) {
        let viewport = ctx.available_rect();
        self.viewport = Some(viewport);
        let blocked = crate::app::shell_world::shield_dropdown(ctx)
            || ctx.input(|i| {
                i.pointer.hover_pos().is_some_and(|p| !viewport.contains(p))
                    || i.pointer
                        .press_origin()
                        .is_some_and(|p| !viewport.contains(p))
            });
        if InputRouter::key(ctx, egui::Key::H) {
            self.tool = if self.tool == Tool::Pan {
                Tool::Inspect
            } else {
                Tool::Pan
            };
            self.camera.cancel_drag();
        }
        let mut camera = std::mem::take(&mut self.camera);
        camera.pan_tool = self.tool == Tool::Pan;
        let space = if camera.pan_tool && !blocked {
            CanvasViewport::Editor
        } else {
            CanvasViewport::Simulation {
                viewport,
                over_hud: blocked,
            }
        };
        let footprint = self.tool_size();
        let mut hint = self.hint.take();
        let canvas = WorldCanvas {
            view: &self.view,
            visuals: &self.visuals,
            selected: self.selected.map(SelectedTarget::Station),
            tasks: &TasksUiState::default(),
            now: ctx.input(|i| i.time),
            subtick: 0.0,
        };
        let click = canvas.show(ctx, &mut camera, space, |p, proj, cell| {
            let mut caption = format!("X {:02}   Y {:02}", cell.x, cell.y);
            let mut color = TEXT_MUTED;
            if let Some(size) = footprint {
                let key = (cell, self.tool, self.kind, self.furniture_kind);
                if hint.as_ref().is_none_or(|h| h.key != key) {
                    hint = Some(PreviewHint {
                        key,
                        answer: self.hint_at(cell),
                    });
                }
                if let Some(cached) = &hint {
                    let result = match &cached.answer {
                        Ok(label) => {
                            color = OK_GREEN;
                            *label
                        }
                        Err(reason) => {
                            color = DANGER_RED;
                            reason.as_str()
                        }
                    };
                    caption = format!("{caption}   {result}");
                    p.rect_stroke(
                        proj.footprint_rect(cell, size),
                        0.,
                        Stroke::new(2.0_f32, color),
                    );
                }
            }
            let galley = p.layout(
                caption,
                FontId::proportional(14.),
                color,
                (viewport.width() - 26.).max(36.),
            );
            let bounds = Align2::LEFT_BOTTOM
                .anchor_size(p.clip_rect().left_bottom() + vec2(10., -8.), galley.size());
            p.rect_filled(bounds.expand(4.), 3., crate::theme::SLATE_BG);
            p.galley(bounds.min, galley, color);
        });
        self.camera = camera;
        self.hint = hint;
        if let Some(click) = click {
            if click.secondary {
                self.cancel_tool();
            } else {
                let result = self.click(click.cell);
                self.message(result.map(|_| ""));
            }
        }
    }
}
