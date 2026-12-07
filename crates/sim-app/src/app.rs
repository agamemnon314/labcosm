use crate::assets::{AGENT_DEMO_LOG_JSON, builtin_json, next_orientation};
use crate::blueprint::{BlueprintAction, BlueprintEditorState};
use crate::canvas::{BlueprintTool, LabCanvas, SelectedEntity};
use crate::hud::{HudAction, HudState, SavedSnapshotEntry};
use crate::platform::{ImportKind, poll_opened_json, save_json_dialog, trigger_open_json_dialog};
use crate::replay::AgentReplayController;
use crate::theme;
use crate::wizard::{SetupWizardState, WizardAction, WizardPage};
use eframe::egui::{self, Color32, Key};
use sim_core::agent::AuthorityLevel;
use sim_core::commands::{Command, CommandLogFile, CommandLogOrigin, TileEdit};
use sim_core::scenario::Scenario;
use sim_core::snapshot::Snapshot;
use sim_core::spatial::{GridPos, TileKind};
use sim_core::world::World;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
struct SmokeCaptureRunner {
    out_dir: PathBuf,
    step: u8,
    frames_in_step: u32,
    pending_shot: bool,
    captured: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl SmokeCaptureRunner {
    fn new(out_dir: PathBuf) -> Self {
        Self {
            out_dir,
            step: 0,
            frames_in_step: 0,
            pending_shot: false,
            captured: 0,
        }
    }
}

pub struct PdLabApp {
    world: World,
    scenario: Scenario,
    current_scenario_id: String,
    canvas: LabCanvas,
    hud: HudState,
    wizard: SetupWizardState,
    blueprint: BlueprintEditorState,
    replay: AgentReplayController,
    selected: Option<SelectedEntity>,
    snapshots: Vec<SavedSnapshotEntry>,
    last_time_sec: Option<f64>,
    pending_sim_ms: f64,
    #[cfg(not(target_arch = "wasm32"))]
    smoke: Option<SmokeCaptureRunner>,
    blueprint_from_menu: bool,
    wizard_return_pawns: bool,
    dragging_cam: bool,
    drag_moved: bool,
}

impl PdLabApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        smoke_dir: Option<PathBuf>,
        font_bytes: Option<Vec<u8>>,
    ) -> Self {
        let mut app = Self::new_common(cc, font_bytes);
        app.smoke = smoke_dir.map(SmokeCaptureRunner::new);
        if app.smoke.is_some() {
            let scenario: Scenario = serde_json::from_str(builtin_json("pd_campus_v3"))
                .expect("valid legacy demo scenario");
            app.load_scenario(scenario, Some("pd_campus_v3"), false);
            if let Ok(log) = serde_json::from_str::<CommandLogFile>(AGENT_DEMO_LOG_JSON) {
                app.replay.start(log, "自动化策略回放 (生物医药研发园区)");
                let _ = app
                    .replay
                    .advance_with_replay(&mut app.world, sim_core::time::SimTime(380_000));
            }
            app.hud.active_drawer = Some(crate::hud::DrawerKind::Policies);
            app.hud.speed_multiplier = 10;
        }
        app
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_web(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        Self::new_common(cc, font_bytes)
    }

    fn new_common(cc: &eframe::CreationContext<'_>, font_bytes: Option<Vec<u8>>) -> Self {
        theme::configure_fonts_and_style(&cc.egui_ctx, font_bytes);
        let raw = builtin_json("pd_campus_autonomous");
        let scenario: Scenario = serde_json::from_str(raw).expect("valid embedded campus scenario");
        let world = World::new(scenario.clone()).expect("campus world initializes");

        Self {
            world,
            scenario,
            current_scenario_id: "pd_campus_autonomous".to_string(),
            canvas: LabCanvas::default(),
            hud: HudState::default(),
            wizard: SetupWizardState::default(),
            blueprint: BlueprintEditorState::default(),
            replay: AgentReplayController::default(),
            selected: None,
            snapshots: Vec::new(),
            last_time_sec: None,
            pending_sim_ms: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            smoke: None,
            blueprint_from_menu: false,
            wizard_return_pawns: false,
            dragging_cam: false,
            drag_moved: false,
        }
    }

    fn is_smoke_hold(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.smoke.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    fn load_scenario(&mut self, sc: Scenario, id_hint: Option<&str>, start_god: bool) {
        match World::new(sc.clone()) {
            Ok(mut w) => {
                if start_god {
                    let _ = w.apply_command_checked(
                        Command::SetGodMode { enabled: true },
                        AuthorityLevel::DirectorGodMode,
                    );
                }
                self.current_scenario_id = id_hint.unwrap_or(&sc.scenario_id).to_string();
                self.scenario = sc;
                self.world = w;
                self.replay.stop();
                self.selected = None;
                self.snapshots.clear();
                self.hud.active_drawer = None;
                self.hud.game_menu_open = false;
                self.hud.last_comparison = None;
                self.hud.policy_draft = None;
                self.canvas.active_tool = None;
                self.canvas.camera.has_auto_centered = false;
            }
            Err(err) => {
                self.hud
                    .show_banner(format!("加载剧本失败：{err}"), true, 0.0);
            }
        }
    }

    fn apply_ui_command(&mut self, cmd: Command, now_sec: f64) {
        match self
            .world
            .apply_command_checked(cmd, AuthorityLevel::DirectorGodMode)
        {
            Ok(outcome) => {
                self.hud
                    .show_banner(outcome.message_zh, !outcome.accepted, now_sec);
            }
            Err(err) => {
                self.hud
                    .show_banner(format!("命令执行异常：{err}"), true, now_sec);
            }
        }
    }

    fn handle_imported_json(
        &mut self,
        kind: ImportKind,
        res: Result<String, String>,
        now_sec: f64,
    ) {
        match (kind, res) {
            (ImportKind::WizardScenario, Ok(raw)) => match serde_json::from_str::<Scenario>(&raw) {
                Ok(loaded) => {
                    let title = self.wizard.apply_imported_scenario(loaded);
                    self.hud
                        .show_banner(format!("已导入剧本文件「{title}」"), false, now_sec);
                }
                Err(err) => {
                    self.hud
                        .show_banner(format!("导入剧本失败：{err}"), true, now_sec);
                }
            },
            (ImportKind::WorldSnapshot, Ok(raw)) => {
                match serde_json::from_str::<Snapshot>(&raw)
                    .map_err(|e| e.to_string())
                    .and_then(|snap| World::restore(snap).map_err(|e| e.to_string()))
                {
                    Ok(w) => {
                        self.world = w;
                        self.replay.stop();
                        self.hud
                            .show_banner("已成功导入并还原外部快照。", false, now_sec);
                    }
                    Err(err) => {
                        self.hud
                            .show_banner(format!("快照导入失败：{err}"), true, now_sec);
                    }
                }
            }
            (ImportKind::AgentReplay, Ok(raw)) => {
                match serde_json::from_str::<CommandLogFile>(&raw) {
                    Ok(log) => {
                        self.replay.start(log, "外部导入决策轨迹");
                        self.hud.speed_multiplier = 10;
                        self.hud
                            .show_banner("已载入决策轨迹，开始 10× 回放。", false, now_sec);
                    }
                    Err(err) => {
                        self.hud
                            .show_banner(format!("读取轨迹失败：{err}"), true, now_sec);
                    }
                }
            }
            (_, Err(err)) => {
                self.hud
                    .show_banner(format!("读取文件失败：{err}"), true, now_sec);
            }
        }
    }

    fn build_tile_edits(start: GridPos, end: GridPos, tk: TileKind) -> Vec<TileEdit> {
        let mut edits = Vec::new();
        if tk == TileKind::Wall || tk == TileKind::Door {
            let dx = end.x.abs_diff(start.x);
            let dy = end.y.abs_diff(start.y);
            if dx >= dy {
                for x in start.x.min(end.x)..=start.x.max(end.x) {
                    edits.push(TileEdit {
                        pos: GridPos::new(x, start.y),
                        tile: tk,
                    });
                }
            } else {
                for y in start.y.min(end.y)..=start.y.max(end.y) {
                    edits.push(TileEdit {
                        pos: GridPos::new(start.x, y),
                        tile: tk,
                    });
                }
            }
        } else {
            for y in start.y.min(end.y)..=start.y.max(end.y) {
                for x in start.x.min(end.x)..=start.x.max(end.x) {
                    edits.push(TileEdit {
                        pos: GridPos::new(x, y),
                        tile: tk,
                    });
                }
            }
        }
        edits.truncate(128);
        edits
    }

    fn handle_hud_action(&mut self, ctx: &egui::Context, action: HudAction, now_sec: f64) {
        match action {
            HudAction::None => {}
            HudAction::Command(cmd) => self.apply_ui_command(cmd, now_sec),
            HudAction::SetSpeed(sp) => self.hud.speed_multiplier = sp,
            HudAction::StepNextEvent => {
                self.hud.speed_multiplier = 0;
                match self.world.advance_next_event() {
                    Ok(Some(rep)) => self.hud.show_banner(
                        format!(
                            "推进至 {}s (处理 {} 个事件)",
                            rep.to_ms.0 / 1000,
                            rep.events_processed
                        ),
                        false,
                        now_sec,
                    ),
                    Ok(None) => self
                        .hud
                        .show_banner("当前无待处理离散事件。", false, now_sec),
                    Err(e) => self
                        .hud
                        .show_banner(format!("推进失败：{e}"), true, now_sec),
                }
            }
            HudAction::Select(sel) => self.selected = sel,
            HudAction::FocusTile(pos) => {
                self.canvas.camera.focus_tile(ctx.screen_rect(), pos);
            }
            HudAction::CenterMap => {
                let v = self.world.view();
                self.canvas
                    .camera
                    .center_map(ctx.screen_rect(), v.map.width, v.map.height);
            }
            HudAction::PickArchitectTool(t) => {
                self.canvas.active_tool = t;
                self.canvas.drag_start_tile = None;
            }
            HudAction::RotateArchitect => {
                self.canvas.orientation = next_orientation(self.canvas.orientation);
            }
            HudAction::SaveSnapshot(lbl) => {
                if let Ok(snap) = self.world.snapshot() {
                    let entry = SavedSnapshotEntry {
                        label: if lbl.trim().is_empty() {
                            format!("快照 #{}", self.snapshots.len() + 1)
                        } else {
                            lbl
                        },
                        now_ms: snap.state.now_ms.0,
                        state_hash: snap.expected_state_hash.to_string(),
                        snapshot: snap,
                    };
                    self.hud
                        .show_banner(format!("已保存快照「{}」", entry.label), false, now_sec);
                    self.snapshots.push(entry);
                }
            }
            HudAction::RestoreSnapshot(snap) => match World::restore(*snap) {
                Ok(w) => {
                    self.world = w;
                    self.replay.stop();
                    self.hud.show_banner("已还原所选世界快照。", false, now_sec);
                }
                Err(e) => self
                    .hud
                    .show_banner(format!("快照校验失败：{e}"), true, now_sec),
            },
            HudAction::ImportSnapshotFile => {
                trigger_open_json_dialog(ctx, ImportKind::WorldSnapshot);
            }
            HudAction::ExportSnapshotFile => {
                if let Ok(snap) = self.world.snapshot()
                    && let Ok(txt) = serde_json::to_string_pretty(&snap)
                {
                    let name = format!("{}.snapshot.json", self.current_scenario_id);
                    match save_json_dialog(&name, &txt) {
                        Ok(Some(dest)) => {
                            self.hud
                                .show_banner(format!("已导出快照至 {dest}"), false, now_sec)
                        }
                        Ok(None) => {}
                        Err(e) => self
                            .hud
                            .show_banner(format!("导出快照失败：{e}"), true, now_sec),
                    }
                }
            }
            HudAction::ExportCommandLogFile => {
                let log = self.world.command_log();
                if let Ok(txt) = serde_json::to_string_pretty(&log) {
                    let name = format!("{}.commands.json", self.current_scenario_id);
                    match save_json_dialog(&name, &txt) {
                        Ok(Some(dest)) => {
                            self.hud
                                .show_banner(format!("已导出命令日志至 {dest}"), false, now_sec)
                        }
                        Ok(None) => {}
                        Err(e) => {
                            self.hud
                                .show_banner(format!("导出命令日志失败：{e}"), true, now_sec)
                        }
                    }
                }
            }
            HudAction::RunBranchCompare {
                snap_idx,
                horizon_ms,
                preset_b,
            } => {
                if let Some(entry) = self.snapshots.get(snap_idx) {
                    let origin_hash = entry.snapshot.expected_state_hash.clone();
                    let t0 = entry.now_ms;
                    let until_ms = t0 + horizon_ms;
                    let log_a = CommandLogFile {
                        schema_version: sim_core::COMMAND_LOG_SCHEMA_VERSION.to_string(),
                        engine_semantics_version: sim_core::ENGINE_SEMANTICS_VERSION.to_string(),
                        origin: CommandLogOrigin::Snapshot {
                            origin_snapshot_hash: origin_hash.clone(),
                            origin_time_ms: sim_core::time::SimTime(t0),
                            start_command_sequence: entry.snapshot.state.next_command_sequence,
                        },
                        records: Vec::new(),
                    };
                    let mut cmds_b = Vec::new();
                    match preset_b {
                        0 => {
                            if let Ok(s1) = sim_core::ids::StationId::new("ana-1") {
                                cmds_b.push((
                                    t0,
                                    Command::SetStationActive {
                                        station_id: s1,
                                        active: true,
                                    },
                                ));
                            }
                            if let Ok(s2) = sim_core::ids::StationId::new("ana-2") {
                                cmds_b.push((
                                    t0,
                                    Command::SetStationActive {
                                        station_id: s2,
                                        active: true,
                                    },
                                ));
                            }
                        }
                        1 => {
                            if let Ok(s2) = sim_core::ids::StationId::new("ana-2") {
                                cmds_b.push((t0, Command::EnableStandbyStation { station_id: s2 }));
                            }
                        }
                        _ => {
                            if let Ok(mid) = sim_core::ids::MaterialId::new("prep_kit") {
                                cmds_b.push((
                                    t0,
                                    Command::RestockMaterial {
                                        material_id: mid,
                                        quantity: 4,
                                    },
                                ));
                            }
                        }
                    }
                    let mut start_seq = entry.snapshot.state.next_command_sequence;
                    let recs_b = cmds_b
                        .into_iter()
                        .map(|(sim_time_ms, command)| {
                            let r = sim_core::commands::CommandLogRecord {
                                command_sequence: start_seq,
                                sim_time_ms: sim_core::time::SimTime(sim_time_ms),
                                boundary: "after_settle".to_string(),
                                command,
                                accepted: true,
                                reason_code: "OK".to_string(),
                                authority: None,
                            };
                            start_seq += 1;
                            r
                        })
                        .collect();
                    let log_b = CommandLogFile {
                        schema_version: sim_core::COMMAND_LOG_SCHEMA_VERSION.to_string(),
                        engine_semantics_version: sim_core::ENGINE_SEMANTICS_VERSION.to_string(),
                        origin: CommandLogOrigin::Snapshot {
                            origin_snapshot_hash: origin_hash,
                            origin_time_ms: sim_core::time::SimTime(t0),
                            start_command_sequence: entry.snapshot.state.next_command_sequence,
                        },
                        records: recs_b,
                    };
                    match World::compare_branches(
                        entry.snapshot.clone(),
                        "当前配置",
                        &log_a,
                        "对照干预",
                        &log_b,
                        sim_core::time::SimTime(until_ms),
                    ) {
                        Ok(rep) => {
                            self.hud.last_comparison = Some(rep);
                            self.hud
                                .show_banner("已完成双分支反事实比较。", false, now_sec);
                        }
                        Err(e) => self
                            .hud
                            .show_banner(format!("分支比较失败：{e}"), true, now_sec),
                    }
                }
            }
            HudAction::LoadBuiltinScenario(id) => {
                if let Ok(sc) = serde_json::from_str::<Scenario>(builtin_json(id)) {
                    self.load_scenario(sc, Some(id), false);
                }
            }
            HudAction::OpenWizard => {
                self.wizard
                    .open_with(self.scenario.clone(), WizardPage::Scenario);
            }
            HudAction::OpenBlueprint => {
                self.blueprint_from_menu = true;
                self.wizard_return_pawns = false;
                self.blueprint.open(&self.scenario, None, &mut self.canvas);
            }
            HudAction::ExportGodToWizard => {
                let mut exported = self.world.export_as_scenario(
                    format!("{}_edited", self.scenario.scenario_id),
                    format!("{}（自建改装）", self.scenario.name_zh),
                );
                exported.description_zh = self.scenario.description_zh.clone();
                self.wizard.open_with(exported, WizardPage::Scenario);
            }
            HudAction::StartAgentDemoReplay => {
                if let (Ok(sc), Ok(log)) = (
                    serde_json::from_str::<Scenario>(builtin_json("pd_campus_v3")),
                    serde_json::from_str::<CommandLogFile>(AGENT_DEMO_LOG_JSON),
                ) {
                    self.load_scenario(sc, Some("pd_campus_v3"), false);
                    self.replay.start(log, "智能体示范回放 (生物医药研发园区)");
                    self.hud.speed_multiplier = 10;
                    self.hud
                        .show_banner("已启动 10× 策略运营回放。", false, now_sec);
                }
            }
            HudAction::ImportAgentReplayFile => {
                trigger_open_json_dialog(ctx, ImportKind::AgentReplay);
            }
            HudAction::StopAgentReplay => {
                self.replay.stop();
                self.hud
                    .show_banner("已停止回放，接管手动操作。", false, now_sec);
            }
            HudAction::QuitApp => {
                #[cfg(not(target_arch = "wasm32"))]
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let w = std::io::BufWriter::new(file);
        let mut enc = png::Encoder::new(w, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn process_smoke_capture(&mut self, ctx: &egui::Context) {
        let captured_img = ctx.input(|i| {
            i.events.iter().find_map(|ev| {
                if let egui::Event::Screenshot { image, .. } = ev {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });

        let Some(smoke) = self.smoke.as_mut() else {
            return;
        };

        if let Some(img) = captured_img {
            let fname = match smoke.step {
                0 => "native_exe_gameplay.png",
                1 => "native_exe_wizard.png",
                _ => "native_exe_blueprint.png",
            };
            let out_path = smoke.out_dir.join(fname);
            let mut rgba = Vec::with_capacity(img.pixels.len() * 4);
            for c in &img.pixels {
                rgba.extend_from_slice(&[c.r(), c.g(), c.b(), c.a()]);
            }
            let _ = Self::save_rgba_png(&out_path, img.width() as u32, img.height() as u32, &rgba);
            smoke.captured += 1;
            smoke.pending_shot = false;
            smoke.frames_in_step = 0;

            match smoke.step {
                0 => {
                    smoke.step = 1;
                    self.hud.active_drawer = None;
                    self.wizard
                        .open_with(self.scenario.clone(), WizardPage::Scenario);
                    self.wizard.edit_mode = true;
                }
                1 => {
                    smoke.step = 2;
                    self.wizard.close();
                    self.blueprint_from_menu = false;
                    self.blueprint.open(&self.scenario, None, &mut self.canvas);
                    self.canvas.show_room_stats = true;
                    if let Some(st) = self.scenario.stations.first() {
                        self.blueprint.selected = Some(SelectedEntity::Station(st.id.clone()));
                    }
                    self.blueprint.active_group = 2;
                }
                _ => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
            return;
        }

        smoke.frames_in_step += 1;
        if smoke.frames_in_step >= 4 && !smoke.pending_shot {
            smoke.pending_shot = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        } else if smoke.frames_in_step > 60 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    fn cycle_selected_worker(&mut self, ctx: &egui::Context, forward: bool) {
        let view = self.world.view();
        let workers = &view.workers;
        if workers.is_empty() {
            return;
        }
        let cur_idx = match &self.selected {
            Some(SelectedEntity::Worker(id)) => workers.iter().position(|w| &w.id == id),
            _ => None,
        };
        let next_idx = match (cur_idx, forward) {
            (Some(i), true) => (i + 1) % workers.len(),
            (Some(i), false) => (i + workers.len() - 1) % workers.len(),
            (None, true) => 0,
            (None, false) => workers.len() - 1,
        };
        let target = &workers[next_idx];
        self.selected = Some(SelectedEntity::Worker(target.id.clone()));
        self.hud.inspector_hidden_manual = false;
        self.canvas.camera.focus_tile(ctx.screen_rect(), target.pos);
    }
}

fn compute_zoom_factor(pinch_delta: f32, scroll_y: f32) -> Option<f32> {
    if (pinch_delta - 1.0).abs() > 0.001 {
        return Some(pinch_delta.clamp(0.75, 1.35));
    }
    if scroll_y.abs() > 0.1 {
        return Some((scroll_y * 0.0025).clamp(-0.22, 0.22).exp());
    }
    None
}

impl eframe::App for PdLabApp {
    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(&mut *self)
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now_sec = ctx.input(|i| i.time);
        let dt_wall = self
            .last_time_sec
            .map(|prev| (now_sec - prev).clamp(0.0, 0.1))
            .unwrap_or(0.016);
        self.last_time_sec = Some(now_sec);

        while let Some((kind, res)) = poll_opened_json() {
            self.handle_imported_json(kind, res, now_sec);
        }

        // Advance simulation only during active gameplay
        let running_sim = !self.is_smoke_hold()
            && !self.wizard.open
            && !self.blueprint.active
            && self.hud.speed_multiplier > 0;
        if running_sim {
            self.pending_sim_ms += dt_wall * 1000.0 * (self.hud.speed_multiplier as f64) * 4.0;
            if self.pending_sim_ms >= 40.0 {
                let step = self.pending_sim_ms.floor().min(50_000.0) as u64;
                self.pending_sim_ms -= step as f64;
                let target = sim_core::time::SimTime(self.world.now().0 + step);
                if self.replay.active {
                    if let Some(msg) = self.replay.advance_with_replay(&mut self.world, target) {
                        self.hud.show_banner(msg, false, now_sec);
                    }
                } else {
                    let _ = self.world.advance_to(target);
                }
            }
            ctx.request_repaint();
        } else {
            self.pending_sim_ms = 0.0;
        }

        // Keyboard shortcuts
        let wants_kb = ctx.wants_keyboard_input();
        if !wants_kb {
            let mut cycle_worker: Option<bool> = None;
            ctx.input(|i| {
                if i.key_pressed(Key::Escape) {
                    if self.blueprint.active {
                        if !self.blueprint.handle_escape(&mut self.canvas) {
                            self.blueprint.close(&mut self.canvas);
                            if self.blueprint_from_menu {
                                self.hud.game_menu_open = true;
                            } else {
                                self.wizard.return_from_blueprint(
                                    self.blueprint
                                        .draft
                                        .clone()
                                        .unwrap_or_else(|| self.scenario.clone()),
                                    self.wizard_return_pawns,
                                );
                            }
                        }
                    } else if self.wizard.open {
                        self.wizard.close();
                    } else if self.hud.game_menu_open {
                        self.hud.game_menu_open = false;
                    } else if self.canvas.active_tool.is_some() {
                        self.canvas.active_tool = None;
                        self.canvas.drag_start_tile = None;
                    } else if self.hud.active_drawer.is_some() {
                        self.hud.active_drawer = None;
                    } else if self.hud.legend_open {
                        self.hud.legend_open = false;
                    } else if self.selected.is_some() {
                        self.selected = None;
                    } else {
                        self.hud.game_menu_open = true;
                    }
                }
                if i.key_pressed(Key::R)
                    && (self.blueprint.active || self.canvas.active_tool.is_some())
                {
                    self.canvas.orientation = next_orientation(self.canvas.orientation);
                }
                if i.key_pressed(Key::Home) || i.key_pressed(Key::H) {
                    let v = if self.blueprint.active {
                        self.blueprint
                            .preview_view
                            .clone()
                            .unwrap_or_else(|| self.world.view())
                    } else {
                        self.world.view()
                    };
                    self.canvas
                        .camera
                        .center_map(ctx.screen_rect(), v.map.width, v.map.height);
                }
                if !self.wizard.open && !self.blueprint.active {
                    if i.key_pressed(Key::Space) {
                        self.hud.speed_multiplier =
                            if self.hud.speed_multiplier == 0 { 1 } else { 0 };
                    } else if i.key_pressed(Key::Num1) {
                        self.hud.speed_multiplier = 1;
                    } else if i.key_pressed(Key::Num2) {
                        self.hud.speed_multiplier = 3;
                    } else if i.key_pressed(Key::Num3) {
                        self.hud.speed_multiplier = 10;
                    } else if i.key_pressed(Key::Num4) {
                        self.hud.speed_multiplier = 30;
                    } else if i.key_pressed(Key::OpenBracket) {
                        cycle_worker = Some(false);
                    } else if i.key_pressed(Key::CloseBracket) {
                        cycle_worker = Some(true);
                    }
                }
            });
            if let Some(forward) = cycle_worker {
                self.cycle_selected_worker(ctx, forward);
            }
        }

        // Render Main Full-Bleed Canvas
        let active_view = if self.blueprint.active
            && let Some(pv) = &self.blueprint.preview_view
        {
            pv.clone()
        } else {
            self.world.view()
        };
        let active_selected = if self.blueprint.active {
            self.blueprint.selected.clone()
        } else {
            self.selected.clone()
        };
        let diags = if self.blueprint.active {
            self.blueprint.report.diagnostics.clone()
        } else {
            Vec::new()
        };

        let mut canvas_rect_out = ctx.screen_rect();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::from_rgb(16, 23, 30)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                canvas_rect_out = rect;
                let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());

                let painting = self.canvas.active_tool.is_some()
                    || (self.blueprint.active && self.blueprint.moving_worker_idx.is_some());

                if resp.hovered() {
                    if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
                        self.canvas.hover_tile = self.canvas.camera.screen_to_tile(
                            rect,
                            ptr,
                            active_view.map.width,
                            active_view.map.height,
                        );
                        self.canvas.hover_entity = if painting {
                            None
                        } else {
                            self.canvas.hit_test(rect, ptr)
                        };
                    }
                    let (pinch_delta, scroll_y, anchor) = ctx
                        .input(|i| (i.zoom_delta(), i.raw_scroll_delta.y, i.pointer.hover_pos()));
                    if let Some(factor) = compute_zoom_factor(pinch_delta, scroll_y) {
                        self.canvas.camera.zoom_by(rect, factor, anchor);
                    }
                } else {
                    self.canvas.hover_tile = None;
                    self.canvas.hover_entity = None;
                }

                let ctrl_secondary =
                    cfg!(target_os = "macos") && resp.clicked() && ctx.input(|i| i.modifiers.ctrl);
                if resp.secondary_clicked() || ctrl_secondary {
                    if self.blueprint.active {
                        self.canvas.active_tool = None;
                        self.canvas.drag_start_tile = None;
                        self.blueprint.moving_worker_idx = None;
                        self.blueprint.active_group = 0;
                    } else if self.canvas.active_tool.is_some() {
                        self.canvas.active_tool = None;
                        self.canvas.drag_start_tile = None;
                    }
                }

                if painting {
                    if resp.drag_started_by(egui::PointerButton::Primary)
                        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                    {
                        self.canvas.drag_start_tile = self.canvas.camera.screen_to_tile(
                            rect,
                            pos,
                            active_view.map.width,
                            active_view.map.height,
                        );
                    }
                    if !ctrl_secondary
                        && (resp.clicked() || resp.drag_stopped_by(egui::PointerButton::Primary))
                        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                    {
                        let tile = self.canvas.camera.screen_to_tile(
                            rect,
                            pos,
                            active_view.map.width,
                            active_view.map.height,
                        );
                        if self.blueprint.active {
                            if let Some((msg, err)) = self.blueprint.apply_tile_or_station_action(
                                &mut self.canvas,
                                tile,
                                None,
                            ) {
                                self.hud.show_banner(msg, err, now_sec);
                            }
                        } else if let (Some(tool), Some(tpos)) = (self.canvas.active_tool, tile) {
                            match tool {
                                BlueprintTool::Tile(tk, _) => {
                                    let start = self.canvas.drag_start_tile.take().unwrap_or(tpos);
                                    let edits = Self::build_tile_edits(start, tpos, tk);
                                    let lbl = self.hud.room_label_input.trim().to_string();
                                    self.apply_ui_command(
                                        Command::PaintTiles {
                                            edits,
                                            room_label_zh: if lbl.is_empty() {
                                                None
                                            } else {
                                                Some(lbl)
                                            },
                                        },
                                        now_sec,
                                    );
                                }
                                BlueprintTool::Station(kind, _) => {
                                    self.apply_ui_command(
                                        Command::PlaceStation {
                                            station_id: None,
                                            name_zh: None,
                                            station_kind: kind,
                                            top_left: tpos,
                                            orientation: self.canvas.orientation,
                                        },
                                        now_sec,
                                    );
                                }
                                BlueprintTool::Demolish => {
                                    if let Some(st) = active_view
                                        .stations
                                        .iter()
                                        .find(|s| s.footprint.contains(&tpos))
                                    {
                                        self.apply_ui_command(
                                            Command::DemolishStation {
                                                station_id: st.id.clone(),
                                            },
                                            now_sec,
                                        );
                                    }
                                }
                            }
                        }
                    }
                } else {
                    if resp.dragged_by(egui::PointerButton::Primary)
                        || resp.dragged_by(egui::PointerButton::Middle)
                    {
                        let delta = ctx.input(|i| i.pointer.delta());
                        if delta.length_sq() > 0.2 {
                            self.dragging_cam = true;
                            self.drag_moved = true;
                            self.canvas.camera.pan += delta;
                        }
                    }
                    if resp.drag_stopped() {
                        self.dragging_cam = false;
                    }
                    if resp.clicked()
                        && !self.drag_moved
                        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                    {
                        let hit = self.canvas.hit_test(rect, pos);
                        if self.blueprint.active {
                            self.blueprint.selected = hit;
                        } else {
                            self.selected = hit;
                            if self.selected.is_some() {
                                self.hud.inspector_hidden_manual = false;
                            }
                        }
                    }
                    if !resp.dragged() {
                        self.drag_moved = false;
                    }
                }

                let display_ms = active_view.now_ms.0 + (self.pending_sim_ms as u64);
                let anim_phase = if self.is_smoke_hold() {
                    1.25_f32
                } else {
                    now_sec as f32
                };
                self.canvas.render(
                    ui,
                    rect,
                    &active_view,
                    active_selected.as_ref(),
                    display_ms,
                    anim_phase,
                    &diags,
                    true,
                );
            });

        // Foreground HUD / Blueprint / Setup Wizard
        if self.blueprint.active {
            let bp_act = self
                .blueprint
                .draw_hud(ctx, &mut self.canvas, canvas_rect_out);
            match bp_act {
                BlueprintAction::None => {}
                BlueprintAction::Cancel => {
                    self.blueprint.close(&mut self.canvas);
                    if self.blueprint_from_menu {
                        self.hud.game_menu_open = true;
                    } else {
                        let fallback = self
                            .wizard
                            .draft
                            .clone()
                            .unwrap_or_else(|| self.scenario.clone());
                        self.wizard
                            .return_from_blueprint(fallback, self.wizard_return_pawns);
                    }
                }
                BlueprintAction::SaveAndReturn(updated) => {
                    self.blueprint.close(&mut self.canvas);
                    if self.blueprint_from_menu {
                        self.wizard.open_with(updated, WizardPage::Scenario);
                    } else {
                        self.wizard
                            .return_from_blueprint(updated, self.wizard_return_pawns);
                    }
                }
                BlueprintAction::LaunchDirect(updated) => {
                    self.blueprint.close(&mut self.canvas);
                    self.load_scenario(updated, None, false);
                }
                BlueprintAction::Notify(msg, err) => self.hud.show_banner(msg, err, now_sec),
            }
        } else if self.wizard.open {
            match self.wizard.draw(ctx) {
                WizardAction::None => {}
                WizardAction::Close => self.wizard.close(),
                WizardAction::Launch(sc, god) => {
                    self.wizard.close();
                    self.load_scenario(sc, None, god);
                }
                WizardAction::EnterBlueprint(draft, worker_idx) => {
                    self.wizard.close();
                    self.blueprint_from_menu = false;
                    self.wizard_return_pawns = worker_idx.is_some();
                    self.blueprint.open(&draft, worker_idx, &mut self.canvas);
                }
                WizardAction::Notify(msg, err) => self.hud.show_banner(msg, err, now_sec),
            }
        } else {
            let hud_act = self.hud.draw(
                ctx,
                &active_view,
                &self.scenario,
                &mut self.canvas,
                self.selected.as_ref(),
                &self.snapshots,
                &self.replay,
                &self.current_scenario_id,
            );
            self.handle_hud_action(ctx, hud_act, now_sec);
        }

        #[cfg(not(target_arch = "wasm32"))]
        self.process_smoke_capture(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::compute_zoom_factor;

    #[test]
    fn zoom_factor_handles_pinch_and_smooth_trackpad_scroll() {
        assert_eq!(compute_zoom_factor(1.0, 0.0), None);
        assert_eq!(compute_zoom_factor(1.0, 0.05), None);

        let pinch = compute_zoom_factor(1.08, 40.0).unwrap();
        assert!((pinch - 1.08).abs() < 1e-6);
        assert_eq!(compute_zoom_factor(2.5, 0.0), Some(1.35));
        assert_eq!(compute_zoom_factor(0.3, 0.0), Some(0.75));

        let small_trackpad = compute_zoom_factor(1.0, 4.0).unwrap();
        assert!(small_trackpad > 1.0 && small_trackpad < 1.02);

        let wheel_notch = compute_zoom_factor(1.0, 45.0).unwrap();
        assert!(wheel_notch > 1.10 && wheel_notch < 1.14);

        let neg_clamped = compute_zoom_factor(1.0, -500.0).unwrap();
        assert!((neg_clamped - (-0.22_f32).exp()).abs() < 1e-6);
    }
}
