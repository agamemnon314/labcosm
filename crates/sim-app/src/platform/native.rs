use crate::assets::CustomScenarioEntry;
use crate::platform::ImportKind;
use eframe::egui;
use sim_core::scenario::Scenario;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

thread_local! {
    static OPEN_QUEUE: RefCell<VecDeque<(ImportKind, Result<String, String>)>> =
        const { RefCell::new(VecDeque::new()) };
}

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    if let Ok(env_path) = std::env::var("PD_WORLD_FONT")
        && let Ok(bytes) = std::fs::read(&env_path)
    {
        return Some(bytes);
    }

    #[cfg(target_os = "windows")]
    let candidates = [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
    ];
    #[cfg(target_os = "macos")]
    let candidates = [
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Supplemental/Songti.ttc",
    ];
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let candidates = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

fn saved_scenarios_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("saved_scenarios")
}

pub fn load_custom_scenarios() -> Vec<CustomScenarioEntry> {
    let dir = saved_scenarios_dir();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(sc) = serde_json::from_str::<Scenario>(&raw)
        {
            out.push(CustomScenarioEntry {
                id: sc.scenario_id,
                name_zh: sc.name_zh,
                json: raw,
            });
        }
    }
    out.sort_by(|a, b| a.name_zh.cmp(&b.name_zh));
    out
}

pub fn save_custom_scenario(scenario: &Scenario) -> Result<String, String> {
    let dir = saved_scenarios_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_id: String = scenario
        .scenario_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{safe_id}.scenario.json"));
    let json = serde_json::to_string_pretty(scenario).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

pub fn delete_custom_scenario(id: &str) {
    let dir = saved_scenarios_dir();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(sc) = serde_json::from_str::<Scenario>(&raw)
            && sc.scenario_id == id
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn trigger_open_json_dialog(ctx: &egui::Context, kind: ImportKind) {
    if let Some(path) = pick_open_json_file() {
        let res = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
        OPEN_QUEUE.with(|q| q.borrow_mut().push_back((kind, res)));
        ctx.request_repaint();
    }
}

pub fn poll_opened_json() -> Option<(ImportKind, Result<String, String>)> {
    OPEN_QUEUE.with(|q| q.borrow_mut().pop_front())
}

pub fn save_json_dialog(default_name: &str, json_text: &str) -> Result<Option<String>, String> {
    let Some(path) = pick_save_json_file(default_name) else {
        return Ok(None);
    };
    std::fs::write(&path, json_text).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

pub fn can_quit_app() -> bool {
    true
}

#[cfg(target_os = "windows")]
fn pick_open_json_file() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 512];
    let filter: Vec<u16> = "JSON Files (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "导入 JSON 文件\0".encode_utf16().collect();

    // SAFETY: Win32 GetOpenFileNameW reads valid null-terminated UTF-16 buffers.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn pick_save_json_file(default_name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_EXPLORER, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 512];
    for (i, ch) in default_name.encode_utf16().take(500).enumerate() {
        file_buf[i] = ch;
    }
    let filter: Vec<u16> = "JSON Files (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let def_ext: Vec<u16> = "json\0".encode_utf16().collect();
    let title: Vec<u16> = "导出 JSON 文件\0".encode_utf16().collect();

    // SAFETY: Win32 GetSaveFileNameW reads valid null-terminated UTF-16 buffers.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn) != 0 {
            let end = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
        } else {
            None
        }
    }
}

#[cfg(target_os = "macos")]
fn pick_open_json_file() -> Option<PathBuf> {
    let script = r#"POSIX path of (choose file of type {"public.json", "json"} with prompt "导入 JSON 文件")"#;
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p))
    }
}

#[cfg(target_os = "macos")]
fn pick_save_json_file(default_name: &str) -> Option<PathBuf> {
    let escaped = default_name.replace('"', "\\\"");
    let script = format!(
        r#"POSIX path of (choose file name with prompt "导出 JSON 文件" default name "{escaped}")"#
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p))
    }
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn pick_open_json_file() -> Option<PathBuf> {
    if let Ok(out) = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=导入 JSON 文件",
            "--file-filter=*.json",
        ])
        .output()
        && out.status.success()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    if let Ok(out) = std::process::Command::new("kdialog")
        .args(["--getopenfilename", ".", "*.json"])
        .output()
        && out.status.success()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    None
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn pick_save_json_file(default_name: &str) -> Option<PathBuf> {
    if let Ok(out) = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--save",
            "--confirm-overwrite",
            &format!("--filename={default_name}"),
        ])
        .output()
        && out.status.success()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    if let Ok(out) = std::process::Command::new("kdialog")
        .args(["--getsavefilename", default_name, "*.json"])
        .output()
        && out.status.success()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    None
}
