use super::*;
use sim_core::{Command, ScenarioDef};

impl Session {
    pub(super) fn build(
        preset: ScenarioPreset,
        scenario: ScenarioDef,
        name: String,
        now: f64,
    ) -> Result<Self, String> {
        let mut world =
            physical_demo::assemble(preset, scenario.clone()).map_err(|e| e.to_string())?;
        world.set_paused(true);
        let mut visuals = VisualStateTracker::default();
        visuals.reset_from_view(&world.view(), now, false);
        Ok(Self {
            preset,
            scenario,
            world,
            name,
            demo_script_enabled: false,
            speed_multiplier: 1,
            selected: None,
            open_drawer: None,
            tasks_ui: TasksUiState::default(),
            camera: MapCamera::default(),
            visuals,
            last_time_secs: None,
            saved_snapshot_json: None,
        })
    }

    pub(super) fn advance(&mut self, now: f64, blocked: bool) -> f32 {
        if blocked || self.world.is_paused() {
            self.last_time_secs = None;
            return 0.0;
        }
        let dt = self
            .last_time_secs
            .replace(now)
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.25));
        let preset = self.preset;
        let scripted = self.demo_script_enabled;
        self.world
            .advance_real_time_with(dt, self.speed_multiplier, |world| {
                if scripted {
                    physical_demo::before_tick(preset, world);
                }
            });
        dt as f32
    }
    pub(super) fn dispatch_world_action(
        &mut self,
        view: &WorldView,
        act: HudAction,
        now_secs: f64,
    ) {
        match act {
            HudAction::SelectTarget(target) => {
                if self.selected != Some(target) {
                    self.selected = Some(target);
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
                if let Some(station) = view.stations.iter().find(|s| s.id == sid) {
                    self.camera.focus_grid_pos(station.footprint_pos, view.room);
                }
            }
            HudAction::SetDispatchPolicy(policy) => {
                self.run_command(Command::SetDispatchPolicy { policy }, now_secs);
            }
            HudAction::EnqueueManualCheck => self.enqueue_station_check(false, now_secs),
            HudAction::EnqueueAutonomousCheck => self.enqueue_station_check(true, now_secs),
            HudAction::EnqueueSampleProcess => self.enqueue_sample_process(view, now_secs),
            HudAction::EnqueueRoomSanitize(room_id) => {
                self.run_command(
                    Command::EnqueueRoomSanitize {
                        room_id,
                        duration_ticks: None,
                        assigned_worker: None,
                    },
                    now_secs,
                );
            }
            HudAction::SubmitNextBatchOrder(sop_id) => {
                self.submit_next_batch_order(view, sop_id, now_secs);
            }
            HudAction::RestockReagent => {
                self.run_command(Command::RestockReagent { amount: 1 }, now_secs);
            }
            HudAction::RestockTypedReagent(reagent_id) => {
                self.run_command(
                    Command::RestockTypedReagent {
                        reagent_id,
                        amount: 1,
                    },
                    now_secs,
                );
            }
            HudAction::QuickSaveSnapshot => self.quick_save_snapshot(view, now_secs),

            HudAction::CancelMostRelevant => self.cancel_most_relevant(view, now_secs),
            HudAction::CancelTask(tid) => {
                self.run_command(Command::CancelTask { task_id: tid }, now_secs);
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
            }
            HudAction::StepOne => {
                self.world.set_paused(true);
                self.step_demo(1);
            }
            HudAction::StepFive => {
                self.world.set_paused(true);
                self.step_demo(5);
            }
            HudAction::ResetCamera => self.camera.fit_next_frame(),
            HudAction::QuickLoadSnapshot
            | HudAction::SelectPreset(_)
            | HudAction::OpenFacilityMap
            | HudAction::ResetWorld
            | HudAction::QuitApp => unreachable!("session navigation belongs to the shell"),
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
                self.run_command(Command::SubmitAction { action }, now_secs);
            }
            HudAction::ApplyIntervention(intervention) => {
                self.run_command(Command::ApplyIntervention { intervention }, now_secs);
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
                    now_secs,
                );
            }
            _ => {}
        }
    }
}
