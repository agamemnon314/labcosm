use super::PdLabApp;
use crate::hud::{MainDrawer, ScenarioPreset};
use crate::tween::SelectedTarget;
use eframe::egui;
use sim_core::{Command, SimTick};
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
    toast: &'static str,
    file_name: &'static str,
}

fn spec_for_mode(mode: &str) -> SmokePresetSpec {
    match mode {
        "s12" => SmokePresetSpec {
            preset: ScenarioPreset::S12CoopShift,
            advance_ticks: 4,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "双人协同反应器装配中（W1+W2 到齐同步推进）· W3 夜班休班待命",
            file_name: "s12_native_exe.png",
        },
        "s12_schedule" => SmokePresetSpec {
            preset: ScenarioPreset::S12CoopShift,
            advance_ticks: 15,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Schedule),
            toast: "夜班交接时段：W3 续做 QC 复核，T3 等待白班全员上岗",
            file_name: "s12_schedule_native_exe.png",
        },
        "s11_3" => SmokePresetSpec {
            preset: ScenarioPreset::S11_3Bioprocess,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S11.3 生物工艺全流程：多孔托盘搬运与抢占续做运行中",
            file_name: "s11_3_native_exe.png",
        },
        "s11_2" => SmokePresetSpec {
            preset: ScenarioPreset::S11_2BatchCip,
            advance_ticks: 19,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S11.2 并行批离心与串行批液相色谐清洗切换演示",
            file_name: "s11_2_native_exe.png",
        },
        "s11_1" => SmokePresetSpec {
            preset: ScenarioPreset::S11TaskGraph,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S11.1 层次任务图（现场配制产耗与终点保持门禁）",
            file_name: "s11_1_native_exe.png",
        },
        "s10_maze" => SmokePresetSpec {
            preset: ScenarioPreset::S10ComplexDetour,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: true,
            open_drawer: None,
            toast: "S10 多区迷宫绕障实验室（4 名研究员跨区协作）",
            file_name: "s10_maze_native_exe.png",
        },
        other => legacy_smoke_spec(other),
    }
}

fn legacy_smoke_spec(mode: &str) -> SmokePresetSpec {
    match mode {
        "s10" => SmokePresetSpec {
            preset: ScenarioPreset::S10Backpressure,
            advance_ticks: 9,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S10 下游背压阻塞（B 台占用阻塞 A 台样本转移）",
            file_name: "s10_native_exe.png",
        },
        "s9" => SmokePresetSpec {
            preset: ScenarioPreset::S9Reagent,
            advance_ticks: 40,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Materials),
            toast: "S9 有限试剂台账（试剂耗尽阻塞排队中）",
            file_name: "s9_native_exe.png",
        },
        "s8" => SmokePresetSpec {
            preset: ScenarioPreset::S8Sample,
            advance_ticks: 9,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Materials),
            toast: "S8 物理样本流转（待从设备输出位卸载归位）",
            file_name: "s8_native_exe.png",
        },
        "s5" => SmokePresetSpec {
            preset: ScenarioPreset::S5Contention,
            advance_ticks: 1,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S5 双人争抢设备（W1 前往操作位，W2 排队等待）",
            file_name: "s5_native_exe.png",
        },
        "s2" => SmokePresetSpec {
            preset: ScenarioPreset::S2Detour,
            advance_ticks: 2,
            enqueue_manual_first: true,
            select_worker_1: true,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S2 洁净隔断绕障寻路测试",
            file_name: "s2_native_exe.png",
        },
        _ => SmokePresetSpec {
            preset: ScenarioPreset::S6Autonomous,
            advance_ticks: 5,
            enqueue_manual_first: true,
            select_worker_1: false,
            open_drawer: Some(MainDrawer::Tasks),
            toast: "S6 人机分离自主运行演示",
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
    let spec = spec_for_mode(mode);
    app.select_preset(spec.preset, now);
    if spec.enqueue_manual_first {
        let _ = app.world.apply_command(Command::EnqueueManualCheck {
            station_id: app.scenario.station.id,
            duration_ticks: None,
        });
    }
    let _ = app.world.advance_to(SimTick(spec.advance_ticks));
    app.world.set_paused(true);
    app.selected = if spec.select_worker_1 {
        SelectedTarget::Worker(app.scenario.worker.id)
    } else {
        SelectedTarget::Station(app.scenario.station.id)
    };
    app.open_drawer = spec.open_drawer;
    app.visuals.toasts.clear();
    app.visuals
        .push_toast(spec.toast.to_owned(), false, now, true);

    let view = app.world.view();
    app.visuals.reset_from_view(&view, now, true);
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
