use super::PdLabApp;
use super::SelectedTarget;
use crate::hud::{MainDrawer, ScenarioPreset};
use eframe::egui;
use sim_core::Command;
use std::path::{Path, PathBuf};

pub(super) struct SmokeRunner {
    out_dir: PathBuf,
    file_name: String,
    frames: u32,
    requested: bool,
    saved: bool,
}

struct SmokePresetSpec {
    preset: ScenarioPreset,
    advance_ticks: u64,
    enqueue_manual_first: bool,
    select_worker_1: bool,
    open_drawer: Option<MainDrawer>,
    caption: &'static str,
    file_name: &'static str,
}

fn facility_map_spec(file_name: &'static str) -> SmokePresetSpec {
    SmokePresetSpec {
        preset: ScenarioPreset::FacilityMap,
        advance_ticks: 0,
        enqueue_manual_first: false,
        select_worker_1: false,
        open_drawer: None,
        caption: "五区车间地图",
        file_name,
    }
}

fn physical_spec() -> SmokePresetSpec {
    SmokePresetSpec {
        preset: ScenarioPreset::S17Physical,
        advance_ticks: 6,
        enqueue_manual_first: false,
        select_worker_1: false,
        open_drawer: None,
        caption: "无订单样品链 · 第 6 拍 · 设备自主运行",
        file_name: "s17_native_exe.png",
    }
}

fn facilities_spec() -> SmokePresetSpec {
    SmokePresetSpec {
        preset: ScenarioPreset::S20Facilities,
        advance_ticks: 4,
        caption: "第 4 拍 · 设备停机、样件暴露",
        file_name: "s20_native_exe.png",
        ..physical_spec()
    }
}

fn effect_boundary_spec() -> SmokePresetSpec {
    SmokePresetSpec {
        preset: ScenarioPreset::S21EffectBoundary,
        advance_ticks: 5,
        open_drawer: Some(MainDrawer::Tasks),
        caption: "第 5 拍 · 设备再次投入使用，清洗订单等待确认",
        file_name: "s21_1_effect_boundary.png",
        ..physical_spec()
    }
}

fn physical_smoke_spec(mode: &str) -> Option<SmokePresetSpec> {
    Some(match mode {
        "facility_map" => facility_map_spec("five_suite_map.png"),
        "facility_map_upstream" => facility_map_spec("nibrt_upstream.png"),
        "facility_map_g032" => facility_map_spec("nibrt_g032.png"),
        "facility_map_live" => facility_map_spec("five_suite_live.png"),
        "s21-recovery" => SmokePresetSpec {
            preset: ScenarioPreset::S21Recovery,
            advance_ticks: 32,
            open_drawer: Some(MainDrawer::Materials),
            caption: "局部控制 · 暴露优先",
            file_name: "s21_recovery.png",
            ..physical_spec()
        },
        "s22" => SmokePresetSpec {
            preset: ScenarioPreset::S22Outage,
            advance_ticks: 14,
            open_drawer: Some(MainDrawer::Materials),
            caption: "保护中断 · 复测完成",
            file_name: "s22_reading.png",
            ..physical_spec()
        },
        "s23" => SmokePresetSpec {
            preset: ScenarioPreset::S23Thermal,
            advance_ticks: 9,
            caption: "恢复供给 · 再次保温",
            file_name: "s23_thermal.png",
            ..physical_spec()
        },
        "s21" => effect_boundary_spec(),
        "s20" => facilities_spec(),
        "s17" => physical_spec(),
        _ => return None,
    })
}

fn spec_for_mode(mode: &str) -> SmokePresetSpec {
    if let Some(spec) = physical_smoke_spec(mode) {
        return spec;
    }
    match mode {
        "s16" => SmokePresetSpec {
            preset: ScenarioPreset::S16GowningFatigue,
            advance_ticks: 30,
            enqueue_manual_first: false,
            select_worker_1: true,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S16：5M1E 全维车间 · W1 休息区休整(78%) · W2 B级无菌服纯化作业中",
            file_name: "s16_native_exe.png",
        },
        "s15" => SmokePresetSpec {
            preset: ScenarioPreset::S15ColdChainSop,
            advance_ticks: 75,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Materials),
            caption: "S15：SOP 双批次并发 · 携行冻存管冷链暴露(23/40t) · 双离心机池化",
            file_name: "s15_native_exe.png",
        },
        "s14" => SmokePresetSpec {
            preset: ScenarioPreset::S14CleanroomAirlock,
            advance_ticks: 8,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S14：四分区洁净车间 · W2 互锁气闸缓冲(2t) · RM1 超限消杀闭环",
            file_name: "s14_native_exe.png",
        },
        "ui2" => SmokePresetSpec {
            preset: ScenarioPreset::S13MulticellLab,
            advance_ticks: 7,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "UI2：五维原型功能美术 · 空间工艺流向与交互式 TaskGraph 图谱",
            file_name: "ui2_native_exe.png",
        },
        "ui2_s11_3" => SmokePresetSpec {
            preset: ScenarioPreset::S11_3Bioprocess,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "UI2：S11.3 生物工艺全流程 DAG 图谱与托盘容器视觉",
            file_name: "ui2_s11_3_native_exe.png",
        },
        "s13" => SmokePresetSpec {
            preset: ScenarioPreset::S13MulticellLab,
            advance_ticks: 7,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S13：2×2 生物反应器双操作位协同接种 · 2×1 层析机架绕障",
            file_name: "s13_native_exe.png",
        },
        "s12" => SmokePresetSpec {
            preset: ScenarioPreset::S12CoopShift,
            advance_ticks: 4,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "双人协同反应器装配中（W1+W2 到齐同步推进）· W3 夜班休班待命",
            file_name: "s12_native_exe.png",
        },
        "s12_schedule" => SmokePresetSpec {
            preset: ScenarioPreset::S12CoopShift,
            advance_ticks: 15,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Schedule),
            caption: "夜班交接时段：W3 续做 QC 复核，T3 等待白班全员上岗",
            file_name: "s12_schedule_native_exe.png",
        },
        "s11_3" => SmokePresetSpec {
            preset: ScenarioPreset::S11_3Bioprocess,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S11.3 生物工艺全流程：多孔托盘搬运与抢占续做运行中",
            file_name: "s11_3_native_exe.png",
        },
        "s11_2" => SmokePresetSpec {
            preset: ScenarioPreset::S11_2BatchCip,
            advance_ticks: 19,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S11.2 并行批离心与串行批液相色谐清洗切换演示",
            file_name: "s11_2_native_exe.png",
        },
        other => legacy_smoke_spec(other),
    }
}

fn legacy_smoke_spec(mode: &str) -> SmokePresetSpec {
    match mode {
        "s11_1" => SmokePresetSpec {
            preset: ScenarioPreset::S11TaskGraph,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S11.1 层次任务图（现场配制产耗与终点保持门禁）",
            file_name: "s11_1_native_exe.png",
        },
        "s10_maze" => SmokePresetSpec {
            preset: ScenarioPreset::S10ComplexDetour,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: true,
            open_drawer: None,
            caption: "S10 多区迷宫绕障实验室（4 名研究员跨区协作）",
            file_name: "s10_maze_native_exe.png",
        },
        "s10" => SmokePresetSpec {
            preset: ScenarioPreset::S10Backpressure,
            advance_ticks: 9,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S10 下游背压阻塞（B 台占用阻塞 A 台样本转移）",
            file_name: "s10_native_exe.png",
        },
        "s9" => SmokePresetSpec {
            preset: ScenarioPreset::S9Reagent,
            advance_ticks: 40,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Materials),
            caption: "S9 有限试剂台账（试剂耗尽阻塞排队中）",
            file_name: "s9_native_exe.png",
        },
        "s8" => SmokePresetSpec {
            preset: ScenarioPreset::S8Sample,
            advance_ticks: 9,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Materials),
            caption: "S8 物理样本流转（待从设备输出位卸载归位）",
            file_name: "s8_native_exe.png",
        },
        "s5" => SmokePresetSpec {
            preset: ScenarioPreset::S5Contention,
            advance_ticks: 1,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S5 双人争抢设备（W1 前往操作位，W2 排队等待）",
            file_name: "s5_native_exe.png",
        },
        "s2" => SmokePresetSpec {
            preset: ScenarioPreset::S2Detour,
            advance_ticks: 2,
            enqueue_manual_first: true,
            select_worker_1: true,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S2 洁净隔断绕障寻路测试",
            file_name: "s2_native_exe.png",
        },
        _ => SmokePresetSpec {
            preset: ScenarioPreset::S6Autonomous,
            advance_ticks: 5,
            enqueue_manual_first: true,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            caption: "S6 人机分离自主运行演示",
            file_name: "s6_native_exe.png",
        },
    }
}

pub(super) fn configure_smoke_mode(
    app: &mut PdLabApp,
    dir: PathBuf,
    smoke_preset: Option<String>,
    now: f64,
) {
    let mode = smoke_preset.as_deref().unwrap_or("s12");
    if mode == "campaign" || mode == "campaign-detail" {
        let mut viewer = super::campaign::Viewer::open().expect("campaign replay");
        viewer.preview(mode == "campaign-detail");
        app.campaign = Some(viewer);
        app.smoke = Some(SmokeRunner {
            out_dir: dir,
            file_name: format!("{mode}.png"),
            frames: 0,
            requested: false,
            saved: false,
        });
        return;
    }
    if mode == "lab10" {
        let mut tour = super::tour::Spectator::open().expect("bundled tour");
        tour.seek_for_smoke(234);
        app.tour = Some(tour);
        app.smoke = Some(SmokeRunner {
            out_dir: dir,
            file_name: "lab10.png".into(),
            frames: 0,
            requested: false,
            saved: false,
        });
        return;
    }
    if mode == "operations" {
        let mut desk = super::operations::Desk::new();
        desk.step(
            vec![],
            Some(serde_json::json!({"kind":"camera","target":1})),
        );
        app.desk = Some(desk);
        app.smoke = Some(SmokeRunner {
            out_dir: dir,
            file_name: "operations.png".into(),
            frames: 0,
            requested: false,
            saved: false,
        });
        return;
    }
    let spec = spec_for_mode(mode);
    let scene = spec.preset.load_scenario();
    let name = scene.title.clone();
    let session =
        super::Session::build(spec.preset, scene, name, now).expect("valid smoke fixture");
    app.replace_session(session);
    app.developer = true;
    if matches!(
        mode,
        "facility_map" | "facility_map_upstream" | "facility_map_g032"
    ) {
        let mut editor = if mode == "facility_map_g032" {
            super::maps::MapEditor::combined()
        } else {
            super::maps::MapEditor::builtin()
        };
        if mode == "facility_map_upstream" {
            editor.focus_room(sim_core::RoomId(1));
        }
        if mode == "facility_map_g032" {
            editor.focus_room(sim_core::RoomId(5));
        }
        app.editor = Some(editor);
        app.page = super::Page::Editor;
    }
    let session = app.active.as_mut().expect("configured smoke session");
    session.demo_script_enabled = true;
    if spec.enqueue_manual_first {
        let _ = session.world.apply_command(Command::EnqueueManualCheck {
            station_id: session.scenario.station.id,
            duration_ticks: None,
        });
    }
    session.step_demo(spec.advance_ticks);
    session.world.set_paused(true);
    let target = if spec.select_worker_1 {
        SelectedTarget::Worker(session.scenario.worker.id)
    } else {
        SelectedTarget::Station(session.scenario.station.id)
    };
    session.select(Some(target), false, now);
    session.open_drawer = spec.open_drawer;
    session.interaction.feedback = spec.caption.to_owned();

    let view = session.world.view();
    session.visuals.reset_from_view(&view, now, true);
    app.smoke = Some(SmokeRunner {
        out_dir: dir,
        file_name: spec.file_name.to_owned(),
        frames: 0,
        requested: false,
        saved: false,
    });
}

pub(super) fn tick_smoke_capture(app: &mut PdLabApp, ctx: &egui::Context) {
    let Some(smoke) = app.smoke.as_mut() else {
        return;
    };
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

/// Read-only framebuffer evidence for interactive native tests. F12 never changes the session.
pub(super) struct FrameCapture {
    directory: PathBuf,
    sequence: u32,
}

impl FrameCapture {
    pub(super) fn new(directory: std::ffi::OsString) -> Self {
        Self {
            directory: directory.into(),
            sequence: 0,
        }
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            ctx.request_repaint();
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            self.sequence += 1;
            let path = self
                .directory
                .join(format!("frame-{:03}.png", self.sequence));
            if let Err(error) = save_png(&path, &image) {
                eprintln!("capture {}: {error}", path.display());
            }
        }
    }
}

fn save_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let rgba = image.as_raw();
    let [w, h] = image.size;
    image_png_write(path, w as u32, h as u32, rgba)
}

fn image_png_write(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}
