use crate::art;
use crate::camera::MapCamera;
use crate::hud::{self, HudAction, InspectTab, ScenarioPreset};
use crate::theme::{self, SLATE_BG};
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::{self, Key, Sense};
use sim_core::{Command, CommandOutcome, FollowupStep, SimTick, TaskStatus, World, WorldView};

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
struct SmokeRunner {
    out_dir: PathBuf,
    file_name: String,
    frames: u32,
    requested: bool,
    saved: bool,
}

pub struct PdLabApp {
    preset: ScenarioPreset,
    scenario: sim_core::ScenarioDef,
    world: World,
    speed_multiplier: u32,
    selected: SelectedTarget,
    open_tab: Option<InspectTab>,
    camera: MapCamera,
    visuals: VisualStateTracker,
    last_time_secs: Option<f64>,
    saved_snapshot_json: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    smoke: Option<SmokeRunner>,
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
            let mode = smoke_preset.as_deref().unwrap_or("s10");
            let file_name = match mode {
                "s10_maze" => {
                    app.select_preset(ScenarioPreset::S10ComplexDetour, now);
                    let _ = app.world.advance_to(SimTick(18));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Worker(sim_core::WorkerId(1));
                    app.open_tab = None;
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "S10.2 多区迷宫绕障（36×22 · t=18：4名研究员跨区绕障与O(1)连通判别）"
                            .to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s10_maze_native_exe.png".to_owned()
                }
                "s10" => {
                    app.select_preset(ScenarioPreset::S10Backpressure, now);
                    let _ = app.world.advance_to(SimTick(9));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Station(sim_core::StationId(1));
                    app.open_tab = Some(InspectTab::Bills);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "S10 下游背压阻塞（t=9：B 台占用阻塞 SMP1 输出，A 台待机槽被占位阻塞 SMP2）"
                            .to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s10_native_exe.png".to_owned()
                }
                "s9" => {
                    app.select_preset(ScenarioPreset::S9Reagent, now);
                    let _ = app.world.advance_to(SimTick(40));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Station(sim_core::StationId(1));
                    app.open_tab = Some(InspectTab::Bills);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "S9 有限试剂（t=40：已耗尽 2 份完成 2 单，第 3 单因缺料 MissingReagent 阻塞）"
                            .to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s9_native_exe.png".to_owned()
                }
                "s8" => {
                    app.select_preset(ScenarioPreset::S8Sample, now);
                    let _ = app.world.advance_to(SimTick(9));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Station(sim_core::StationId(1));
                    app.open_tab = Some(InspectTab::Bills);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "S8 物理样本流转（t=9：SMP1 加工完毕停在设备输出位等待卸载归位）"
                            .to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s8_native_exe.png".to_owned()
                }
                "s5" => {
                    app.select_preset(ScenarioPreset::S5Contention, now);
                    let _ = app.world.advance_to(SimTick(1));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Station(app.scenario.station.id);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "双人争抢测试（t=1：W1 沿规划路径前往操作位，W2 排队等候设备）".to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s5_native_exe.png".to_owned()
                }
                "s2" => {
                    app.select_preset(ScenarioPreset::S2Detour, now);
                    let _ = app.world.apply_command(Command::EnqueueManualCheck {
                        station_id: app.scenario.station.id,
                        duration_ticks: None,
                    });
                    let _ = app.world.advance_to(SimTick(2));
                    app.world.set_paused(true);
                    app.selected = SelectedTarget::Worker(app.scenario.worker.id);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "绕障寻路测试（t=2：人员绕过洁净隔断墙体前往设备操作位）".to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s2_native_exe.png".to_owned()
                }
                _ => {
                    app.select_preset(ScenarioPreset::S6Autonomous, now);
                    let _ = app.world.apply_command(Command::EnqueueManualCheck {
                        station_id: app.scenario.station.id,
                        duration_ticks: None,
                    });
                    let _ = app.world.advance_to(SimTick(5));
                    app.world.set_paused(true);
                    app.visuals.toasts.clear();
                    app.visuals.push_toast(
                        "人机分离运行中（t=5：W1 已释放空闲，设备独立自动推进 3/6，T2 待办排队中）"
                            .to_owned(),
                        false,
                        now,
                        true,
                    );
                    "s6_native_exe.png".to_owned()
                }
            };
            let view = app.world.view();
            app.visuals.reset_from_view(&view, now, true);
            app.smoke = Some(SmokeRunner {
                out_dir: dir,
                file_name,
                frames: 0,
                requested: false,
                saved: false,
            });
        }
        app
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_web(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        Self::new_common(cc, font_bytes)
    }

    fn new_common(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        let preset = ScenarioPreset::S10Backpressure;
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
            open_tab: Some(InspectTab::Bills),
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
        match self.world.apply_command(cmd) {
            CommandOutcome::Accepted {
                job_id,
                start_tick,
                expected_end_tick,
            } => {
                if unpause_on_accept {
                    self.world.set_paused(false);
                }
                self.visuals.push_toast(
                    format!("已启动作业 {job_id}（t={start_tick} 开始，预计 t={expected_end_tick} 完成）"),
                    false,
                    now_secs,
                    false,
                );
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
                self.visuals.push_toast(msg, false, now_secs, false);
            }
            CommandOutcome::RequestSubmitted {
                request_id,
                granted_job_id,
            } => {
                let msg = match granted_job_id {
                    Some(jid) => format!("申请 {request_id} 已核准并启动 {jid}"),
                    None => format!("申请 {request_id} 已进入等待队列"),
                };
                self.visuals.push_toast(msg, false, now_secs, false);
            }
            CommandOutcome::WaitRequestCancelled { request_id } => {
                self.visuals.push_toast(
                    format!("已撤销等待请求 {request_id}"),
                    false,
                    now_secs,
                    false,
                );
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
                self.visuals.push_toast(
                    format!("已于 t={cancelled_tick} 取消 {target} 并统一清场释放"),
                    false,
                    now_secs,
                    false,
                );
            }
            CommandOutcome::CancelRequested {
                task_id,
                current_tick,
            } => {
                self.visuals.push_toast(
                    format!("已于 t={current_tick} 标记 {task_id} 安全撤回/归位（不可中止）"),
                    false,
                    now_secs,
                    false,
                );
            }
            CommandOutcome::ReagentRestocked {
                amount,
                in_stock,
                reservable,
            } => {
                self.visuals.push_toast(
                    format!("已补给试剂 +{amount}（库存 {in_stock} / 可预约 {reservable}）"),
                    false,
                    now_secs,
                    false,
                );
            }
            CommandOutcome::Rejected { reason } => {
                self.visuals
                    .push_toast(format!("命令被拒绝：{reason}"), true, now_secs, false);
            }
        }
    }

    fn cancel_most_relevant(&mut self, view: &WorldView, now_secs: f64) {
        if let Some(t) = view.tasks.iter().find(|t| {
            !t.cancel_requested
                && matches!(
                    t.status,
                    TaskStatus::InProgress { .. }
                        | TaskStatus::AutonomousRunning { .. }
                        | TaskStatus::AwaitingUnload { .. }
                )
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false, now_secs);
            return;
        }
        if let Some(t) = view
            .tasks
            .iter()
            .find(|t| matches!(t.status, TaskStatus::Pending))
        {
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
        if let Some(smoke) = self.smoke.as_mut() {
            smoke.frames += 1;
            if smoke.frames >= 5 && !smoke.requested {
                smoke.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            let image = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = image
                && !smoke.saved
            {
                let out_path = smoke.out_dir.join(&smoke.file_name);
                if save_png(&out_path, &img).is_ok() {
                    smoke.saved = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
        }

        let view = self.world.view();
        let subtick_alpha = self.world.subtick_progress();
        self.visuals
            .step_visuals(&view, subtick_alpha, now_secs, dt_secs as f32);

        let screen_rect = ctx.screen_rect();
        let drawer_open = self.open_tab.is_some();
        let proj = self.camera.projection(screen_rect, view.room, drawer_open);
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        let hover_cell_raw = pointer_pos.and_then(|p| proj.screen_to_grid(p));

        let hud_out = hud::render_rimworld_hud(
            ctx,
            &view,
            &self.visuals,
            self.preset,
            self.selected,
            &mut self.open_tab,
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
            self.open_tab.is_some(),
            hud_out.pointer_over_hud,
            dt_secs as f32,
        );
        let proj = self
            .camera
            .projection(screen_rect, view.room, self.open_tab.is_some());

        // Full-bleed map canvas underneath floating RimWorld HUD layers
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SLATE_BG))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(avail, Sense::click());
                let painter = ui.painter_at(avail);
                painter.rect_filled(avail, 0.0, SLATE_BG);

                art::draw_world(
                    &painter,
                    &view,
                    &self.visuals,
                    &proj,
                    hover_cell,
                    self.selected,
                    now_secs,
                    subtick_alpha,
                );

                if resp.clicked()
                    && !hud_out.pointer_over_hud
                    && let Some(cp) = resp.interact_pointer_pos()
                    && let Some(target) = art::hit_test_entity(&view, &self.visuals, &proj, cp)
                    && self.selected != target
                {
                    self.selected = target;
                    self.visuals.notify_selected(now_secs);
                }
            });

        // Process HUD actions cleanly after map & HUD pass
        for act in hud_out.actions {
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
                    if let Some(st) = view.stations.iter().find(|s| s.id == sid) {
                        self.camera.focus_grid_pos(st.footprint_pos, view.room);
                    } else {
                        self.camera
                            .focus_grid_pos(view.station.footprint_pos, view.room);
                    }
                }
                HudAction::SelectPreset(p) => {
                    self.select_preset(p, now_secs);
                }
                HudAction::EnqueueManualCheck => {
                    let target_sid = match self.selected {
                        SelectedTarget::Station(sid) => sid,
                        SelectedTarget::Worker(_) => view.station.id,
                    };
                    self.run_command(
                        Command::EnqueueManualCheck {
                            station_id: target_sid,
                            duration_ticks: None,
                        },
                        true,
                        now_secs,
                    );
                }
                HudAction::EnqueueAutonomousCheck => {
                    let target_sid = match self.selected {
                        SelectedTarget::Station(sid) => sid,
                        SelectedTarget::Worker(_) => view.station.id,
                    };
                    self.run_command(
                        Command::EnqueueAutonomousSelfCheck {
                            station_id: target_sid,
                            setup_ticks: None,
                            auto_ticks: None,
                            assigned_worker: None,
                        },
                        true,
                        now_secs,
                    );
                }
                HudAction::EnqueueSampleProcess => {
                    let chosen = view
                        .samples
                        .iter()
                        .find(|s| s.owner_task.is_none())
                        .or_else(|| view.samples.first());
                    if let Some(smp) = chosen {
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
                    } else {
                        self.visuals.push_toast(
                            "当前场景未配置物理样本".to_owned(),
                            true,
                            now_secs,
                            false,
                        );
                    }
                }
                HudAction::RestockReagent => {
                    self.run_command(Command::RestockReagent { amount: 1 }, true, now_secs);
                }
                HudAction::QuickSaveSnapshot => match self.world.save_snapshot_json() {
                    Ok(snap_json) => {
                        self.saved_snapshot_json = Some(snap_json);
                        self.visuals.push_toast(
                            format!("已保存 S7 快照 (t={})", view.now_tick.0),
                            false,
                            now_secs,
                            false,
                        );
                    }
                    Err(e) => {
                        self.visuals.push_toast(
                            format!("保存快照失败：{e}"),
                            true,
                            now_secs,
                            false,
                        );
                    }
                },
                HudAction::QuickLoadSnapshot => {
                    if let Some(snap_json) = &self.saved_snapshot_json {
                        match self.world.try_replace_from_snapshot_json(snap_json) {
                            Ok(()) => {
                                let restored = self.world.view();
                                self.visuals.reset_from_view(&restored, now_secs, false);
                                self.visuals.push_toast(
                                    format!("已从 S7 快照恢复至 t={}", restored.now_tick.0),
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
                HudAction::CancelMostRelevant => {
                    self.cancel_most_relevant(&view, now_secs);
                }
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
                HudAction::ResetWorld => {
                    self.reset_world(now_secs);
                }
                HudAction::ResetCamera => {
                    self.camera.reset();
                }
                HudAction::QuitApp => {
                    #[cfg(not(target_arch = "wasm32"))]
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        if camera_animating || self.visuals.is_animating(&view, now_secs) {
            ctx.request_repaint();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save_png(path: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, image.width() as u32, image.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
    for px in &image.pixels {
        bytes.extend_from_slice(&px.to_array());
    }
    writer.write_image_data(&bytes).map_err(|e| e.to_string())
}
