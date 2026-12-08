#[cfg(not(target_arch = "wasm32"))]
mod smoke;

use crate::art;
use crate::camera::{CameraProjection, MapCamera};
use crate::hud::{self, HudAction, MainDrawer, ScenarioPreset};
use crate::theme::{self, SLATE_BG};
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Key, Sense};
use sim_core::{Command, CommandOutcome, FollowupStep, SimTick, TaskStatus, World, WorldView};

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub struct PdLabApp {
    preset: ScenarioPreset,
    scenario: sim_core::ScenarioDef,
    world: World,
    speed_multiplier: u32,
    selected: SelectedTarget,
    open_drawer: Option<MainDrawer>,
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
        let preset = ScenarioPreset::S12CoopShift;
        let scenario = preset.load_scenario();
        let primary_sid = scenario.station.id;
        let world = World::new(scenario.clone()).expect("valid default scenario");
        let view = world.view();
        let now = cc.egui_ctx.input(|i| i.time);
        let mut visuals = VisualStateTracker::default();
        visuals.reset_from_view(&view, now, false);
        Self {
            preset,
            scenario,
            world,
            speed_multiplier: 1,
            selected: SelectedTarget::Station(primary_sid),
            open_drawer: Some(MainDrawer::Tasks),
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
        let world = World::new(scenario.clone()).expect("valid built-in preset scenario");
        let primary_sid = scenario.station.id;
        self.preset = preset;
        self.scenario = scenario;
        self.world = world;
        self.selected = SelectedTarget::Station(primary_sid);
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

    fn run_command(&mut self, cmd: Command, unpause_on_accept: bool, now_secs: f64) {
        let toast = match self.world.apply_command(cmd) {
            CommandOutcome::Accepted {
                job_id,
                start_tick,
                expected_end_tick,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                (
                    format!(
                        "已启动作业 {job_id}（t={start_tick} 开始，预计 t={expected_end_tick} 完成）"
                    ),
                    false,
                )
            }
            CommandOutcome::TaskEnqueued {
                task_id,
                started_job_id,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                let msg = match started_job_id {
                    Some(jid) => format!("已新增待办 {task_id} 并立即开跑 {jid}"),
                    None => format!("已新增待办 {task_id}（排队等待设备/人员空闲）"),
                };
                (msg, false)
            }
            CommandOutcome::RequestSubmitted {
                request_id,
                granted_job_id,
            } => (
                match granted_job_id {
                    Some(jid) => format!("申请 {request_id} 已核准并启动 {jid}"),
                    None => format!("申请 {request_id} 已进入等待队列"),
                },
                false,
            ),
            CommandOutcome::WaitRequestCancelled { request_id } => {
                (format!("已撤销等待请求 {request_id}"), false)
            }
            CommandOutcome::Cancelled {
                task_id,
                job_id,
                cancelled_tick,
            } => {
                let target = task_id
                    .map(|t| t.to_string())
                    .or_else(|| job_id.map(|j| j.to_string()))
                    .unwrap_or_else(|| "任务".to_owned());
                (
                    format!("已于 t={cancelled_tick} 取消 {target} 并统一清场释放"),
                    false,
                )
            }
            CommandOutcome::CancelRequested {
                task_id,
                current_tick,
            } => (
                format!("已于 t={current_tick} 标记 {task_id} 安全撤回/归位（不可中止）"),
                false,
            ),
            CommandOutcome::ReagentRestocked {
                amount,
                in_stock,
                reservable,
            } => (
                format!("已补给试剂 +{amount}（库存 {in_stock} / 可预约 {reservable}）"),
                false,
            ),
            CommandOutcome::TaskGraphEnqueued {
                task_ids,
                started_jobs,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                (
                    format!(
                        "已提交任务图（{} 个节点，立即启动 {} 个作业）",
                        task_ids.len(),
                        started_jobs.len()
                    ),
                    false,
                )
            }
            CommandOutcome::DispatchPolicyUpdated { policy } => {
                (format!("已切换中央调度策略：{policy:?}"), false)
            }
            CommandOutcome::Rejected { reason } => (format!("命令被拒绝：{reason}"), true),
        };
        self.visuals.push_toast(toast.0, toast.1, now_secs, false);
    }

    fn cancel_most_relevant(&mut self, view: &WorldView, now_secs: f64) {
        if let Some(t) = view.tasks.iter().find(|t| {
            !t.cancel_requested
                && matches!(
                    t.status,
                    TaskStatus::InProgress { .. }
                        | TaskStatus::AutonomousRunning { .. }
                        | TaskStatus::HoldingForEndGate { .. }
                        | TaskStatus::AwaitingUnload { .. }
                )
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false, now_secs);
            return;
        }
        if let Some(t) = view.tasks.iter().find(|t| {
            !t.cancel_requested
                && matches!(t.status, TaskStatus::Pending | TaskStatus::Suspended { .. })
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false, now_secs);
            return;
        }
        if let Some(jid) = view.workers.iter().find_map(|w| w.active_job_id) {
            self.run_command(Command::CancelJob { job_id: jid }, false, now_secs);
            return;
        }
        self.visuals.push_toast(
            "当前无进行中或待办中的可取消任务".to_owned(),
            true,
            now_secs,
            false,
        );
    }

    fn reset_world(&mut self, now_secs: f64) {
        self.world = World::new(self.scenario.clone()).expect("valid scenario");
        let view = self.world.view();
        self.visuals.reset_from_view(&view, now_secs, false);
        self.visuals.push_toast(
            "场景已重置到 t=0 初始状态（已暂停）".to_owned(),
            false,
            now_secs,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_map_canvas(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        proj: &CameraProjection,
        hover_cell: Option<sim_core::GridPos>,
        pointer_over_hud: bool,
        now_secs: f64,
        subtick_alpha: f32,
    ) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SLATE_BG))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(avail, Sense::click());
                let painter = ui.painter_at(avail);
                painter.rect_filled(avail, 0.0, SLATE_BG);

                art::draw_world(
                    &painter,
                    view,
                    &self.visuals,
                    proj,
                    hover_cell,
                    self.selected,
                    now_secs,
                    subtick_alpha,
                );

                if resp.clicked()
                    && !pointer_over_hud
                    && let Some(cp) = resp.interact_pointer_pos()
                    && let Some(target) = art::hit_test_entity(view, &self.visuals, proj, cp)
                    && self.selected != target
                {
                    self.selected = target;
                    self.visuals.notify_selected(now_secs);
                }
            });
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
            HudAction::SetDispatchPolicy(policy) => {
                self.run_command(Command::SetDispatchPolicy { policy }, false, now_secs);
            }
            HudAction::EnqueueManualCheck => self.enqueue_station_check(view, false, now_secs),
            HudAction::EnqueueAutonomousCheck => self.enqueue_station_check(view, true, now_secs),
            HudAction::EnqueueSampleProcess => self.enqueue_sample_process(view, now_secs),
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
            HudAction::SetSpeed(mult) => {
                self.speed_multiplier = mult;
                self.world.set_paused(false);
            }
            HudAction::StepOne => {
                self.world.set_paused(true);
                self.world.step_tick();
            }
            HudAction::StepFive => {
                self.world.set_paused(true);
                let target = SimTick(view.now_tick.0.saturating_add(5));
                let _ = self.world.advance_to(target);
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

    fn enqueue_station_check(&mut self, view: &WorldView, autonomous: bool, now_secs: f64) {
        let station_id = match self.selected {
            SelectedTarget::Station(sid) => sid,
            SelectedTarget::Worker(_) => view.station.id,
        };
        let cmd = if autonomous {
            Command::EnqueueAutonomousSelfCheck {
                station_id,
                setup_ticks: None,
                auto_ticks: None,
                assigned_worker: None,
            }
        } else {
            Command::EnqueueManualCheck {
                station_id,
                duration_ticks: None,
            }
        };
        self.run_command(cmd, true, now_secs);
    }

    fn enqueue_sample_process(&mut self, view: &WorldView, now_secs: f64) {
        let chosen = view
            .samples
            .iter()
            .find(|s| s.owner_task.is_none())
            .or_else(|| view.samples.first());
        let Some(smp) = chosen else {
            self.visuals
                .push_toast("当前场景未配置物理样本".to_owned(), true, now_secs, false);
            return;
        };
        let st1 = &view.station;
        let followup = view.stations.get(1).map(|st2| FollowupStep {
            station_id: st2.id,
            load_ticks: st2.default_auto_setup_ticks,
            auto_ticks: st2.default_auto_run_ticks,
            unload_ticks: 1,
            reagent_cost: 0,
        });
        let reagent_cost = u32::from(view.reagent.is_some());
        self.run_command(
            Command::EnqueueSampleProcess {
                station_id: st1.id,
                sample_id: smp.id,
                assigned_worker: None,
                load_ticks: Some(st1.default_auto_setup_ticks),
                auto_ticks: Some(st1.default_auto_run_ticks),
                unload_ticks: Some(1),
                reagent_cost,
                followup,
            },
            true,
            now_secs,
        );
    }

    fn quick_save_snapshot(&mut self, view: &WorldView, now_secs: f64) {
        match self.world.save_snapshot_json() {
            Ok(snap_json) => {
                self.saved_snapshot_json = Some(snap_json);
                self.visuals.push_toast(
                    format!("已保存世界状态快照 (t={})", view.now_tick.0),
                    false,
                    now_secs,
                    false,
                );
            }
            Err(e) => {
                self.visuals
                    .push_toast(format!("保存快照失败：{e}"), true, now_secs, false);
            }
        }
    }

    fn quick_load_snapshot(&mut self, now_secs: f64) {
        let Some(snap_json) = &self.saved_snapshot_json else {
            return;
        };
        match self.world.try_replace_from_snapshot_json(snap_json) {
            Ok(()) => {
                let restored = self.world.view();
                self.visuals.reset_from_view(&restored, now_secs, false);
                self.visuals.push_toast(
                    format!("已从快照恢复至 t={}", restored.now_tick.0),
                    false,
                    now_secs,
                    false,
                );
            }
            Err(e) => {
                self.visuals.push_toast(
                    format!("快照校验失败（原世界不受影响）：{e}"),
                    true,
                    now_secs,
                    false,
                );
            }
        }
    }
}

impl eframe::App for PdLabApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now_secs = ctx.input(|i| i.time);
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
            self.world.advance_real_time(dt_secs, self.speed_multiplier);
        }
        #[cfg(not(target_arch = "wasm32"))]
        smoke::tick_smoke_capture(self, ctx);

        let view = self.world.view();
        let subtick_alpha = self.world.subtick_progress();
        self.visuals
            .step_visuals(&view, subtick_alpha, now_secs, dt_secs as f32);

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
            self.selected,
            &mut self.open_drawer,
            self.speed_multiplier,
            hover_cell_raw,
            now_secs,
            subtick_alpha,
            self.camera.zoom,
            self.saved_snapshot_json.is_some(),
        );

        let hover_cell = if hud_out.pointer_over_hud {
            None
        } else {
            hover_cell_raw
        };
        let camera_animating = self.camera.update(
            ctx,
            screen_rect,
            view.room,
            self.open_drawer.is_some(),
            hud_out.pointer_over_hud,
            dt_secs as f32,
        );
        let proj = self
            .camera
            .projection(screen_rect, view.room, self.open_drawer.is_some());
        self.render_map_canvas(
            ctx,
            &view,
            &proj,
            hover_cell,
            hud_out.pointer_over_hud,
            now_secs,
            subtick_alpha,
        );
        self.dispatch_hud_actions(ctx, &view, hud_out.actions, now_secs);

        if camera_animating || self.visuals.is_animating(&view, now_secs) {
            ctx.request_repaint();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
