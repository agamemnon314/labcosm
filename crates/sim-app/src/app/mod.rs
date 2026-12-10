#[cfg(not(target_arch = "wasm32"))]
mod smoke;

mod commands;
pub(crate) mod maps;
mod physical_demo;
mod world_canvas;

use self::world_canvas::{CanvasViewport, WorldCanvas};
use crate::camera::MapCamera;
use crate::hud::{self, HudAction, MainDrawer, ScenarioPreset, TasksUiState};
use crate::theme;
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Key};
use sim_core::{Command, World, WorldView};

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub struct PdLabApp {
    map_editor: Option<maps::MapEditor>,
    showing_map: bool,
    preset: ScenarioPreset,
    demo_script_enabled: bool,
    scenario: sim_core::ScenarioDef,
    world: World,
    speed_multiplier: u32,
    selected: SelectedTarget,
    open_drawer: Option<MainDrawer>,
    tasks_ui: TasksUiState,
    camera: MapCamera,
    visuals: VisualStateTracker,
    last_time_secs: Option<f64>,
    saved_snapshot_json: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    smoke: Option<smoke::SmokeRunner>,
}

impl PdLabApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        smoke_dir: Option<PathBuf>,
        smoke_preset: Option<String>,
        font_bytes: Option<Vec<u8>>,
    ) -> Self {
        let mut app = Self::new_common(cc, font_bytes);
        if let Some(dir) = smoke_dir {
            let now = cc.egui_ctx.input(|i| i.time);
            smoke::configure_smoke_mode(&mut app, dir, smoke_preset, now);
        }
        app
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_web(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        Self::new_common(cc, font_bytes)
    }

    fn new_common(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        let preset = ScenarioPreset::S16GowningFatigue;
        let scenario = preset.load_scenario();
        let primary_sid = scenario.station.id;
        let world = World::new(scenario.clone()).expect("valid default scenario");
        let view = world.view();
        let now = cc.egui_ctx.input(|i| i.time);
        let mut visuals = VisualStateTracker::default();
        visuals.reset_from_view(&view, now, false);
        Self {
            map_editor: None,
            showing_map: false,
            preset,
            demo_script_enabled: true,
            scenario,
            world,
            speed_multiplier: 1,
            selected: SelectedTarget::Station(primary_sid),
            open_drawer: Some(MainDrawer::Tasks),
            tasks_ui: TasksUiState::default(),
            camera: MapCamera::default(),
            visuals,
            last_time_secs: None,
            saved_snapshot_json: None,
            #[cfg(not(target_arch = "wasm32"))]
            smoke: None,
        }
    }

    fn select_preset(&mut self, preset: ScenarioPreset, now_secs: f64) {
        let scenario = preset.load_scenario();
        let world = physical_demo::assemble(preset, scenario.clone())
            .expect("valid built-in preset scenario");
        self.install_scenario(preset, scenario, world, now_secs);
    }

    fn install_scenario(
        &mut self,
        preset: ScenarioPreset,
        scenario: sim_core::ScenarioDef,
        world: World,
        now_secs: f64,
    ) {
        let primary_sid = scenario.station.id;
        self.preset = preset;
        self.scenario = scenario;
        self.world = world;
        self.selected = SelectedTarget::Station(primary_sid);
        self.tasks_ui.selected_task = None;
        self.tasks_ui.hovered_task = None;
        self.camera.reset_instant();
        let view = self.world.view();
        self.visuals.toasts.clear();
        self.visuals.reset_from_view(&view, now_secs, false);
        self.visuals.push_toast(
            format!("已载入预设：{}", self.scenario.title),
            false,
            now_secs,
            false,
        );
    }

    fn dispatch_hud_actions(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        actions: Vec<HudAction>,
        now_secs: f64,
    ) {
        for act in actions {
            self.dispatch_single_hud_action(ctx, view, act, now_secs);
        }
    }

    fn dispatch_single_hud_action(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        act: HudAction,
        now_secs: f64,
    ) {
        match act {
            HudAction::SelectTarget(target) => {
                if self.selected != target {
                    self.selected = target;
                    self.visuals.notify_selected(now_secs);
                }
            }
            HudAction::FocusWorker(wid) => {
                if let Some(pv) = self.visuals.pawn(wid) {
                    self.camera.focus_world_pos(pv.tweened_pos, view.room);
                } else if let Some(w) = view.workers.iter().find(|w| w.id == wid) {
                    self.camera.focus_grid_pos(w.pos, view.room);
                }
            }
            HudAction::FocusStation(sid) => {
                let pos = view
                    .stations
                    .iter()
                    .find(|s| s.id == sid)
                    .map_or(view.station.footprint_pos, |s| s.footprint_pos);
                self.camera.focus_grid_pos(pos, view.room);
            }
            HudAction::SelectPreset(p) => self.select_preset(p, now_secs),
            HudAction::OpenFacilityMap => {
                self.map_editor.get_or_insert_with(maps::MapEditor::open);
                self.showing_map = true;
            }
            HudAction::SetDispatchPolicy(policy) => {
                self.run_command(Command::SetDispatchPolicy { policy }, false, now_secs);
            }
            HudAction::EnqueueManualCheck => self.enqueue_station_check(view, false, now_secs),
            HudAction::EnqueueAutonomousCheck => self.enqueue_station_check(view, true, now_secs),
            HudAction::EnqueueSampleProcess => self.enqueue_sample_process(view, now_secs),
            HudAction::EnqueueRoomSanitize(room_id) => {
                self.run_command(
                    Command::EnqueueRoomSanitize {
                        room_id,
                        duration_ticks: None,
                        assigned_worker: None,
                    },
                    true,
                    now_secs,
                );
            }
            HudAction::SubmitNextBatchOrder(sop_id) => {
                self.submit_next_batch_order(view, sop_id, now_secs);
            }
            HudAction::RestockReagent => {
                self.run_command(Command::RestockReagent { amount: 1 }, true, now_secs);
            }
            HudAction::RestockTypedReagent(reagent_id) => {
                self.run_command(
                    Command::RestockTypedReagent {
                        reagent_id,
                        amount: 1,
                    },
                    true,
                    now_secs,
                );
            }
            HudAction::QuickSaveSnapshot => self.quick_save_snapshot(view, now_secs),
            HudAction::QuickLoadSnapshot => self.quick_load_snapshot(now_secs),
            HudAction::CancelMostRelevant => self.cancel_most_relevant(view, now_secs),
            HudAction::CancelTask(tid) => {
                self.run_command(Command::CancelTask { task_id: tid }, false, now_secs);
            }
            HudAction::TogglePause => {
                let next = !self.world.is_paused();
                self.world.set_paused(next);
            }
            HudAction::ToggleDemoScript
            | HudAction::SubmitPhysicalAction(_)
            | HudAction::ApplyIntervention(_)
            | HudAction::LoadSelection { .. } => self.dispatch_physical_hud_action(act, now_secs),
            HudAction::SetSpeed(mult) => {
                self.speed_multiplier = mult;
                self.world.set_paused(false);
            }
            HudAction::StepOne => {
                self.world.set_paused(true);
                self.step_demo(1);
            }
            HudAction::StepFive => {
                self.world.set_paused(true);
                self.step_demo(5);
            }
            HudAction::ResetWorld => self.reset_world(now_secs),
            HudAction::ResetCamera => self.camera.reset(),
            HudAction::QuitApp => {
                let _ = ctx;
                #[cfg(not(target_arch = "wasm32"))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn dispatch_physical_hud_action(&mut self, act: HudAction, now_secs: f64) {
        match act {
            HudAction::ToggleDemoScript => {
                self.demo_script_enabled = !self.demo_script_enabled;
                self.visuals.push_toast(
                    if self.demo_script_enabled {
                        "已开启自动演示脚本".to_owned()
                    } else {
                        "已切换至手动物理操作模式".to_owned()
                    },
                    false,
                    now_secs,
                    false,
                );
            }
            HudAction::SubmitPhysicalAction(action) => {
                self.run_command(Command::SubmitAction { action }, false, now_secs);
            }
            HudAction::ApplyIntervention(intervention) => {
                self.run_command(Command::ApplyIntervention { intervention }, false, now_secs);
            }
            HudAction::LoadSelection {
                station_id,
                worker_id,
                version,
                samples,
            } => {
                self.run_command(
                    Command::LoadSelection {
                        station_id,
                        worker_id,
                        version,
                        samples,
                    },
                    false,
                    now_secs,
                );
            }
            _ => {}
        }
    }

    fn tick_map_editor(&mut self, ctx: &egui::Context, now_secs: f64) {
        self.last_time_secs = Some(now_secs);
        #[cfg(not(target_arch = "wasm32"))]
        smoke::tick_smoke_capture(self, ctx);
        let editor = self.map_editor.as_mut().expect("open map editor");
        match editor.show(ctx, &self.scenario) {
            maps::MapAction::Back => self.showing_map = false,
            maps::MapAction::Run => {
                let scenario = editor.scenario().clone();
                match World::new(scenario.clone()) {
                    Ok(world) => {
                        self.install_scenario(
                            ScenarioPreset::FacilityMap,
                            scenario,
                            world,
                            now_secs,
                        );
                        self.saved_snapshot_json = None;
                        self.open_drawer = None;
                        self.showing_map = false;
                    }
                    Err(e) => editor.run_error(e.to_string()),
                }
            }
            maps::MapAction::Stay => {}
        }
    }
}

impl eframe::App for PdLabApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now_secs = ctx.input(|i| i.time);
        if self.showing_map {
            self.tick_map_editor(ctx, now_secs);
            return;
        }
        let dt_secs = match self.last_time_secs {
            Some(prev) => (now_secs - prev).clamp(0.0, 0.25),
            None => 0.016,
        };
        self.last_time_secs = Some(now_secs);

        if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Space)) {
            let next_paused = !self.world.is_paused();
            self.world.set_paused(next_paused);
        }
        if !self.world.is_paused() {
            let preset = self.preset;
            let run_script = self.demo_script_enabled;
            self.world
                .advance_real_time_with(dt_secs, self.speed_multiplier, |w| {
                    if run_script {
                        physical_demo::before_tick(preset, w);
                    }
                });
        }
        #[cfg(not(target_arch = "wasm32"))]
        smoke::tick_smoke_capture(self, ctx);

        let view = self.world.view();
        let subtick_alpha = self.world.subtick_progress();
        self.visuals
            .step_visuals(&view, subtick_alpha, now_secs, dt_secs as f32);
        self.tasks_ui.hovered_task = None;

        let screen_rect = ctx.screen_rect();
        let proj_pre = self
            .camera
            .projection(screen_rect, view.room, self.open_drawer.is_some());
        let hover_cell_raw = ctx
            .input(|i| i.pointer.hover_pos())
            .and_then(|p| proj_pre.screen_to_grid(p));

        let hud_out = hud::render_rimworld_hud(
            ctx,
            &view,
            &self.visuals,
            self.preset,
            self.demo_script_enabled,
            self.selected,
            &mut self.open_drawer,
            &mut self.tasks_ui,
            self.speed_multiplier,
            hover_cell_raw,
            now_secs,
            subtick_alpha,
            self.camera.zoom,
            self.saved_snapshot_json.is_some(),
        );

        let canvas = WorldCanvas {
            view: &view,
            visuals: &self.visuals,
            selected: Some(self.selected),
            tasks: &self.tasks_ui,
            now: now_secs,
            subtick: subtick_alpha,
        };
        let space = CanvasViewport::Simulation {
            viewport: MapCamera::safe_viewport_rect(screen_rect, self.open_drawer.is_some()),
            over_hud: hud_out.pointer_over_hud,
        };
        if let Some(target) = canvas
            .show(ctx, &mut self.camera, space, |_, _, _| {})
            .and_then(|click| click.target)
            && self.selected != target
        {
            self.selected = target;
            self.visuals.notify_selected(now_secs);
        }
        self.dispatch_hud_actions(ctx, &view, hud_out.actions, now_secs);

        if self.visuals.is_animating(&view, now_secs) {
            ctx.request_repaint();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
