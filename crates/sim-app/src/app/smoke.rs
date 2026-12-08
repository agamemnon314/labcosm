use super::PdLabApp;
use crate::hud::{InspectTab, ScenarioPreset};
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
    open_tab: Option<InspectTab>,
    toast: &'static str,
    file_name: &'static str,
}

fn spec_for_mode(mode: &str) -> SmokePresetSpec {
    match mode {
        "s12" => SmokePresetSpec {
            preset: ScenarioPreset::S12CoopShift,
            advance_ticks: 6,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S12 多人协同装配（W1+W2 到齐屏障同步扣减）+ 夜班休班排班",
            file_name: "s12_native_exe.png",
        },
        "s11_3" => SmokePresetSpec {
            preset: ScenarioPreset::S11_3Bioprocess,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S11.3 CarryTray 多管横扫 + Utility/PreemptResume + 生物工艺全流程",
            file_name: "s11_3_native_exe.png",
        },
        "s11_2" => SmokePresetSpec {
            preset: ScenarioPreset::S11_2BatchCip,
            advance_ticks: 19,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S11.2 p-batch 离心 + s-batch HPLC 共享 Setup 与 CIP 状态切换",
            file_name: "s11_2_native_exe.png",
        },
        "s11_1" => SmokePresetSpec {
            preset: ScenarioPreset::S11TaskGraph,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S11.1 层次 TaskGraph（t=18：RG2 现场配制产耗、冷水机 EE 终点保持中）",
            file_name: "s11_1_native_exe.png",
        },
        "s10_maze" => SmokePresetSpec {
            preset: ScenarioPreset::S10ComplexDetour,
            advance_ticks: 18,
            enqueue_manual_first: false,
            select_worker_1: true,
            open_tab: None,
            toast: "S10.2 多区迷宫绕障（36×22 · t=18：4名研究员跨区绕障与O(1)连通判别）",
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
            open_tab: Some(InspectTab::Bills),
            toast: "S10 下游背压阻塞（t=9：B 台占用阻塞 SMP1 输出，A 台待机槽被占位阻塞 SMP2）",
            file_name: "s10_native_exe.png",
        },
        "s9" => SmokePresetSpec {
            preset: ScenarioPreset::S9Reagent,
            advance_ticks: 40,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S9 有限试剂（t=40：已耗尽 2 份完成 2 单，第 3 单因缺料 MissingReagent 阻塞）",
            file_name: "s9_native_exe.png",
        },
        "s8" => SmokePresetSpec {
            preset: ScenarioPreset::S8Sample,
            advance_ticks: 9,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "S8 物理样本流转（t=9：SMP1 加工完毕停在设备输出位等待卸载归位）",
            file_name: "s8_native_exe.png",
        },
        "s5" => SmokePresetSpec {
            preset: ScenarioPreset::S5Contention,
            advance_ticks: 1,
            enqueue_manual_first: false,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "双人争抢测试（t=1：W1 沿规划路径前往操作位，W2 排队等候设备）",
            file_name: "s5_native_exe.png",
        },
        "s2" => SmokePresetSpec {
            preset: ScenarioPreset::S2Detour,
            advance_ticks: 2,
            enqueue_manual_first: true,
            select_worker_1: true,
            open_tab: Some(InspectTab::Bills),
            toast: "绕障寻路测试（t=2：人员绕过洁净隔断墙体前往设备操作位）",
            file_name: "s2_native_exe.png",
        },
        _ => SmokePresetSpec {
            preset: ScenarioPreset::S6Autonomous,
            advance_ticks: 5,
            enqueue_manual_first: true,
            select_worker_1: false,
            open_tab: Some(InspectTab::Bills),
            toast: "人机分离运行中（t=5：W1 已释放空闲，设备独立自动推进 3/6，T2 待办排队中）",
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
    let mode = smoke_preset.as_deref().unwrap_or("s10");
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
    app.open_tab = spec.open_tab;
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
