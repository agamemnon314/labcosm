use crate::assets::CustomScenarioEntry;
use crate::platform::ImportKind;
use eframe::egui;
use sim_core::scenario::Scenario;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};

type OpenQueueItem = (ImportKind, Result<String, String>);

static OPEN_QUEUE: OnceLock<Mutex<VecDeque<OpenQueueItem>>> = OnceLock::new();

#[cfg(target_os = "macos")]
static DIALOG_OPEN_BUSY: AtomicBool = AtomicBool::new(false);

fn open_queue() -> &'static Mutex<VecDeque<OpenQueueItem>> {
    OPEN_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn push_opened_json(kind: ImportKind, res: Result<String, String>) {
    if let Ok(mut q) = open_queue().lock() {
        q.push_back((kind, res));
    }
}

fn is_valid_font_bytes(bytes: &[u8]) -> bool {
    if bytes.len() <= 12 {
        return false;
    }
    matches!(
        &bytes[..4],
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1" | b"ttcf"
    )
}

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    if let Ok(env_path) = std::env::var("PD_WORLD_FONT")
        && let Ok(bytes) = std::fs::read(&env_path)
        && is_valid_font_bytes(&bytes)
    {
        return Some(bytes);
    }

    #[cfg(target_os = "windows")]
    let candidates: Vec<PathBuf> = [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();

    #[cfg(target_os = "macos")]
    let candidates: Vec<PathBuf> = {
        let mut list = Vec::new();
        if let Some(home) = std::env::var_os("HOME") {
            list.push(PathBuf::from(home).join("Library/Fonts/PingFang.ttc"));
        }
        list.extend(
            [
                "/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/STHeiti Medium.ttc",
                "/System/Library/Fonts/STHeiti Light.ttc",
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
                "/System/Library/Fonts/Supplemental/Songti.ttc",
            ]
            .into_iter()
            .map(PathBuf::from),
        );
        list
    };

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let candidates: Vec<PathBuf> = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path)
            && is_valid_font_bytes(&bytes)
        {
            return Some(bytes);
        }
    }
    None
}

fn saved_scenarios_dir_with(data_dir_override: Option<&str>, home_dir: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = data_dir_override
        && !dir.trim().is_empty()
    {
        return PathBuf::from(dir).join("saved_scenarios");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = home_dir {
        return home.join("Library/Application Support/pd-world/saved_scenarios");
    }

    #[cfg(not(target_os = "macos"))]
    let _ = home_dir;

    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("saved_scenarios")
}

fn saved_scenarios_dir() -> PathBuf {
    let data_dir = std::env::var("PD_WORLD_DATA_DIR").ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    saved_scenarios_dir_with(data_dir.as_deref(), home)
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
    #[cfg(target_os = "macos")]
    {
        if DIALOG_OPEN_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            if let Some(path) = pick_open_json_file() {
                let res =
                    std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
                push_opened_json(kind, res);
                ctx_clone.request_repaint();
            }
            DIALOG_OPEN_BUSY.store(false, Ordering::Release);
        });
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(path) = pick_open_json_file() {
            let res =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
            push_opened_json(kind, res);
            ctx.request_repaint();
        }
    }
}

pub fn poll_opened_json() -> Option<(ImportKind, Result<String, String>)> {
    open_queue().lock().ok().and_then(|mut q| q.pop_front())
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

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn escape_applescript_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {}
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn pick_open_json_file() -> Option<PathBuf> {
    let script = r#"POSIX path of (choose file of type {"public.json", "json"} with prompt "导入 JSON 文件")"#;
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "activate", "-e", script])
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
    let escaped = escape_applescript_string(default_name);
    let script = format!(
        r#"POSIX path of (choose file name with prompt "导出 JSON 文件" default name "{escaped}")"#
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "activate", "-e", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() {
        None
    } else {
        let mut path = PathBuf::from(p);
        if path.extension().is_none() {
            path.set_extension("json");
        }
        Some(path)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_font_headers() {
        assert!(!is_valid_font_bytes(&[]));
        assert!(!is_valid_font_bytes(b"short"));
        assert!(!is_valid_font_bytes(b"not-a-valid-font-header"));
        let mut ttc = b"ttcf".to_vec();
        ttc.extend_from_slice(&[0u8; 16]);
        assert!(is_valid_font_bytes(&ttc));
        let mut otf = b"OTTO".to_vec();
        otf.extend_from_slice(&[0u8; 16]);
        assert!(is_valid_font_bytes(&otf));
        let mut ttf = vec![0x00, 0x01, 0x00, 0x00];
        ttf.extend_from_slice(&[0u8; 16]);
        assert!(is_valid_font_bytes(&ttf));
    }

    #[test]
    fn applescript_escaping_sanitizes_quotes_backslashes_and_newlines() {
        assert_eq!(escape_applescript_string(r#"a\b"c"#), r#"a\\b\"c"#);
        assert_eq!(escape_applescript_string("line1\r\nline2"), "line1line2");
    }

    #[test]
    fn saved_scenarios_dir_honors_override_and_macos_app_support() {
        let overridden = saved_scenarios_dir_with(
            Some("/tmp/pd-world-test"),
            Some(PathBuf::from("/Users/tester")),
        );
        assert_eq!(
            overridden,
            PathBuf::from("/tmp/pd-world-test/saved_scenarios")
        );

        #[cfg(target_os = "macos")]
        {
            let default_mac = saved_scenarios_dir_with(None, Some(PathBuf::from("/Users/tester")));
            assert_eq!(
                default_mac,
                PathBuf::from("/Users/tester/Library/Application Support/pd-world/saved_scenarios")
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_finds_valid_cjk_font_bytes() {
        let bytes = load_cjk_font_bytes().expect("macOS system CJK font should be found");
        assert!(is_valid_font_bytes(&bytes));
    }
}
