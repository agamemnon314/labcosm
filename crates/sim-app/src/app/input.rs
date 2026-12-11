use super::*;
use eframe::egui::{Key, Modifiers};

#[derive(Default)]
pub(crate) struct InputRouter {
    pressed_on_hud: bool,
}

impl InputRouter {
    pub(super) fn clear(&mut self) {
        self.pressed_on_hud = false;
    }

    pub(super) fn blocks_map(&mut self, ctx: &egui::Context, over_hud: bool) -> bool {
        let (pressed, down, released) = ctx.input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.any_down(),
                i.pointer.any_released(),
            )
        });
        if pressed {
            self.pressed_on_hud = over_hud;
        }
        let blocked = over_hud || self.pressed_on_hud;
        if released || !down {
            self.clear();
        }
        blocked
    }

    pub(crate) fn key(ctx: &egui::Context, key: Key) -> bool {
        !ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open())
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
    }
}

impl PdLabApp {
    pub(super) fn consume_escape(&mut self, ctx: &egui::Context) -> bool {
        if self.page == Page::Editor
            && !self
                .editor
                .as_ref()
                .is_some_and(maps::MapEditor::has_overlay)
        {
            return false;
        }
        if !InputRouter::key(ctx, Key::Escape) {
            return false;
        }
        match self.page {
            Page::World => {
                let Some(s) = &mut self.active else {
                    return false;
                };
                if s.interaction.panel.take().is_some() || s.interaction.moving.take().is_some() {
                    return true;
                }
                if s.camera.pan_tool {
                    s.camera.pan_tool = false;
                    s.camera.cancel_drag();
                } else if s.open_drawer.take().is_none() {
                    if s.selected.take().is_none() {
                        s.last_time_secs = None;
                        self.page = Page::Menu;
                    }
                    s.interaction.clear();
                }
            }
            Page::Editor => {
                if !self
                    .editor
                    .as_mut()
                    .is_some_and(maps::MapEditor::cancel_overlay)
                {
                    return false;
                }
            }
            Page::Main => return false,
            _ => self.cancel(),
        }
        self.input.clear();
        true
    }
}
