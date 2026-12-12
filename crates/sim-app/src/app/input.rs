use super::*;
use eframe::egui::{Event, Key};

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
        if ctx.wants_keyboard_input() || ctx.memory(|m| m.any_popup_open()) {
            return false;
        }
        ctx.input_mut(|input| {
            // egui's consume_key accepts extra Alt and Shift modifiers.
            // A system shortcut such as Alt+Space must keep its own key event.
            let before = input.events.len();
            input.events.retain(|event| {
                !matches!(event, Event::Key { key: pressed, pressed: true, modifiers, .. }
                    if *pressed == key && modifiers.is_none())
            });
            input.events.len() != before
        })
    }
}

impl PdLabApp {
    pub(super) fn consume_escape(&mut self, ctx: &egui::Context) -> bool {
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
                } else if s.roster.close() {
                    return true;
                } else if s.open_drawer.take().is_none() {
                    if s.selected.take().is_none() {
                        s.last_time_secs = None;
                        self.page = Page::Menu;
                    }
                    s.interaction.clear();
                }
            }
            Page::Editor => {
                let Some(editor) = &mut self.editor else {
                    return false;
                };
                if !editor.cancel_overlay()
                    && !editor.cancel_tool()
                    && editor.request_back() == maps::MapAction::Back
                {
                    self.cancel();
                }
            }
            Page::Main => return false,
            _ => self.cancel(),
        }
        self.input.clear();
        true
    }
}
