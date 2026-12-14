mod campaign;
mod command_provider;
#[cfg(test)]
mod command_tests;
mod commands;
pub(crate) mod input;
pub(crate) mod maps;
mod operations;
mod physical_demo;
mod roster;
#[cfg(test)]
mod roster_tests;
mod save;
mod save_io;
#[cfg(not(target_arch = "wasm32"))]
mod save_native;
#[cfg(test)]
mod save_tests;
mod save_transaction;
#[cfg(target_arch = "wasm32")]
mod save_web;
pub(crate) mod selection;
mod session;
#[cfg(test)]
mod session_tests;
mod shell;
mod shell_devtools;
mod shell_event_text;
mod shell_inspect;
mod shell_management;
#[cfg(test)]
mod shell_notice_tests;
mod shell_notices;
#[cfg(test)]
mod shell_observation_tests;
mod shell_records;
mod shell_saves;
mod shell_world;
#[cfg(not(target_arch = "wasm32"))]
mod smoke;
mod targeting;
mod tour;
mod world_canvas;

use crate::camera::MapCamera;
use crate::hud::{self, HudAction, MainDrawer, ScenarioPreset, TasksUiState};
use crate::theme;
use crate::tween::VisualStateTracker;
use eframe::egui;
use selection::SelectedTarget;
use sim_core::{World, WorldView};

struct Session {
    roster: roster::Roster,
    portraits: crate::art::Portraits,
    preset: ScenarioPreset,
    scenario: sim_core::ScenarioDef,
    world: World,
    name: String,
    demo_script_enabled: bool,
    speed_multiplier: u32,
    selected: Option<SelectedTarget>,
    interaction: targeting::Interaction,
    open_drawer: Option<MainDrawer>,
    dev_filter: String,
    tasks_ui: TasksUiState,
    camera: MapCamera,
    visuals: VisualStateTracker,
    last_time_secs: Option<f64>,
    save: save::SavePoint,
    notices: shell_notices::Notices,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Main,
    New,
    World,
    Menu,
    Editor,
    Confirm,
    Saves,
}

enum Destination {
    Install {
        candidate: Box<Session>,
        developer: bool,
    },
    Main,
    #[cfg(not(target_arch = "wasm32"))]
    Quit,
}

pub struct PdLabApp {
    desk: Option<operations::Desk>,
    tour: Option<tour::Spectator>,
    campaign: Option<campaign::Viewer>,
    active: Option<Session>,
    generation: u64,
    page: Page,
    pending: Option<Destination>,
    cancel_page: Page,
    editor: Option<maps::MapEditor>,
    world_name: String,
    chosen: Option<ScenarioPreset>,
    error: Option<String>,
    developer: bool,
    hidden: bool,
    observation: shell_management::Observation,
    saves: save_transaction::Saves,
    input: input::InputRouter,
    #[cfg(not(target_arch = "wasm32"))]
    smoke: Option<smoke::SmokeRunner>,
    #[cfg(not(target_arch = "wasm32"))]
    capture: Option<smoke::FrameCapture>,
}

impl Default for PdLabApp {
    fn default() -> Self {
        Self {
            desk: None,
            tour: None,
            campaign: None,
            active: None,
            generation: 0,
            page: Page::Main,
            pending: None,
            cancel_page: Page::Main,
            editor: None,
            world_name: String::new(),
            chosen: None,
            error: None,
            developer: false,
            hidden: false,
            observation: Default::default(),
            saves: Default::default(),
            input: input::InputRouter::default(),
            #[cfg(not(target_arch = "wasm32"))]
            smoke: None,
            #[cfg(not(target_arch = "wasm32"))]
            capture: None,
        }
    }
}

impl PdLabApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        smoke_dir: Option<std::path::PathBuf>,
        smoke_preset: Option<String>,
        font_bytes: Option<Vec<u8>>,
    ) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        let mut app = Self {
            capture: std::env::var_os("LABCOSM_CAPTURE_DIR").map(smoke::FrameCapture::new),
            ..Self::default()
        };
        if let Some(dir) = smoke_dir {
            smoke::configure_smoke_mode(&mut app, dir, smoke_preset, cc.egui_ctx.input(|i| i.time));
        }
        app
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_web(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        Self::default()
    }

    fn clear_world_input(ctx: &egui::Context) {
        ctx.stop_dragging();
        ctx.memory_mut(|memory| {
            memory.close_popup();
            if let Some(focus) = memory.focused() {
                memory.surrender_focus(focus);
            }
            memory.data.clear();
        });
    }

    fn replace_session(&mut self, mut session: Session) {
        session.notices = shell_notices::Notices::bound(self.generation + 1, &session.world.view());
        self.saves.previous = None;
        self.saves.before_confirm = None;
        self.observation = Default::default();
        self.saves.notice.clear();
        self.saves.choice = None;
        self.active = Some(session);
        self.generation += 1;
        self.page = Page::World;
        self.pending = None;
        self.developer = false;
        self.input = input::InputRouter::default();
        self.error = None;
    }

    pub(crate) fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.input.clear();
        if let Some(s) = &mut self.active {
            s.last_time_secs = None;
        }
    }
}

impl eframe::App for PdLabApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        if self.campaign.is_some() {
            #[cfg(not(target_arch = "wasm32"))]
            smoke::tick_smoke_capture(self, ctx);
            let hidden = self.hidden || ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            if self.campaign.as_mut().unwrap().show(ctx, now, hidden) {
                self.campaign = None;
                Self::clear_world_input(ctx);
                ctx.request_repaint();
            }
            return;
        }
        if self.tour.is_some() {
            #[cfg(not(target_arch = "wasm32"))]
            smoke::tick_smoke_capture(self, ctx);
            let hidden = self.hidden || ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            if self.tour.as_mut().unwrap().show(ctx, now, hidden) {
                self.tour = None;
                Self::clear_world_input(ctx);
                ctx.request_repaint();
            }
            return;
        }
        if self.desk.is_some() {
            #[cfg(not(target_arch = "wasm32"))]
            smoke::tick_smoke_capture(self, ctx);
            if self.desk.as_mut().unwrap().show(ctx, now) {
                self.desk = None;
                Self::clear_world_input(ctx);
                ctx.request_repaint();
            }
            return;
        }
        let generation = self.generation;
        self.poll_saves(ctx, now);
        if self.page == Page::Confirm && self.active.as_ref().is_some_and(|s| !s.is_dirty()) {
            self.discard(ctx);
        }
        if generation != self.generation {
            Self::clear_world_input(ctx);
            ctx.request_repaint();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
            if minimized != self.hidden {
                self.set_hidden(minimized);
            }
            if let Some(capture) = &mut self.capture {
                capture.poll(ctx);
            }
            smoke::tick_smoke_capture(self, ctx);
            if ctx.input(|i| i.viewport().close_requested())
                && (self.active.is_some()
                    || self.editor.as_ref().is_some_and(maps::MapEditor::is_dirty))
                && self.smoke.is_none()
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.pending.is_none() {
                    if let Some(editor) = &mut self.editor
                        && editor.is_dirty()
                    {
                        editor.request_quit();
                        self.page = Page::Editor;
                    } else {
                        self.request(Destination::Quit);
                    }
                    ctx.request_repaint();
                }
            }
        }
        if !ctx.input(|i| i.focused) {
            self.input.clear();
            if let Some(s) = &mut self.active {
                s.camera.cancel_drag();
                s.interaction.panel = None;
                s.interaction.box_origin = None;
                ctx.stop_dragging();
            }
        }
        let original = self.page;
        let generation = self.generation;
        if self.page == Page::World
            && self.observation.open
            && self
                .active
                .as_ref()
                .is_some_and(|s| s.interaction.panel.is_none() && s.interaction.moving.is_none())
            && input::InputRouter::key(ctx, egui::Key::Escape)
        {
            self.observation.open = false;
            ctx.request_repaint();
            return;
        }
        if self.consume_escape(ctx) {
            ctx.request_repaint();
            return;
        }
        if let Some(s) = &mut self.active {
            let dt = s.advance(now, self.page != Page::World || self.hidden);
            if self.page == Page::World {
                let view = s.world.view();
                let subtick = s.world.subtick_progress();
                s.visuals.step_visuals(&view, subtick, now, dt);
                s.tasks_ui.hovered_task = None;
                if !s.world.is_paused() || s.visuals.is_animating(&view, now) {
                    ctx.request_repaint();
                }
            }
        }
        match original {
            Page::World => self.show_world(ctx, now),
            Page::Editor => self.show_editor(ctx, now),
            _ => self.show_menu(ctx, now),
        }
        if generation != self.generation {
            Self::clear_world_input(ctx);
        }
        if self.page != original {
            self.input.clear();
            if let Some(s) = &mut self.active {
                s.camera.cancel_drag();
                s.interaction.clear();
            }
            ctx.request_repaint();
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
