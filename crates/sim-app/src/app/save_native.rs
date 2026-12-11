use super::save::{Slot, header};
use super::save_io::{Answer, Entry, Request};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn directory() -> Result<PathBuf, String> {
    let base = if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    };
    base.map(|p| p.join("Labcosm/saves"))
        .ok_or_else(|| "无法确定用户存档目录".into())
}

fn file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !Slot::valid_id(id) {
        return Err("无效的存档槽标识".into());
    }
    Ok(dir.join(format!("{id}.labcosm")))
}

fn list(dir: &Path) -> Answer {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some("[]".into())),
        Err(e) => return Err(format!("无法读取存档目录：{e}")),
    };
    let mut rows = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("labcosm") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| Slot::valid_id(s))
        else {
            continue;
        };
        let meta = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| header(&s))
            .and_then(|s| {
                (s.id == id)
                    .then_some(s)
                    .ok_or_else(|| "存档槽标识不符".to_owned())
            });
        let modified = || {
            fs::metadata(&path)
                .ok()?
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|t| t.as_millis() as u64)
        };
        rows.push(match meta {
            Ok(slot) => Entry {
                id: id.into(),
                millis: slot.millis,
                slot: Some(slot),
                problem: None,
            },
            Err(e) => Entry {
                id: id.into(),
                millis: modified().unwrap_or_default(),
                slot: None,
                problem: Some(e),
            },
        });
    }
    serde_json::to_string(&rows)
        .map(Some)
        .map_err(|e| e.to_string())
}

pub(super) fn publish(
    path: &Path,
    create: bool,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let temp = parent.join(format!(".{}.tmp", super::save_io::new_id(0)));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let wrote = write(&mut f).and_then(|()| f.sync_all());
    drop(f);
    let result = wrote.and_then(|()| promote(&temp, path, create));
    let _ = fs::remove_file(temp);
    result
}

#[cfg(windows)]
fn promote(temp: &Path, target: &Path, create: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let from = wide(temp);
    let to = wide(target);
    let flags = MOVEFILE_WRITE_THROUGH | if create { 0 } else { MOVEFILE_REPLACE_EXISTING };
    // Both paths are in the same directory; without REPLACE an ID collision is a failure.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn promote(temp: &Path, target: &Path, create: bool) -> io::Result<()> {
    if create {
        fs::hard_link(temp, target)
    } else {
        fs::rename(temp, target)
    }
}

#[cfg(windows)]
fn choose_file(_path: String, save: bool) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST,
        OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let filter: Vec<u16> = "Labcosm 运行存档\0*.labcosm\0所有文件\0*.*\0\0"
        .encode_utf16()
        .collect();
    let ext: Vec<u16> = "labcosm\0".encode_utf16().collect();
    let mut filename = vec![0u16; 32768];
    // The dialog borrows these UTF-16 buffers for this synchronous OS call.
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrDefExt = ext.as_ptr();
    dialog.lpstrFile = filename.as_mut_ptr();
    dialog.nMaxFile = filename.len() as u32;
    dialog.Flags = OFN_NOCHANGEDIR
        | OFN_PATHMUSTEXIST
        | if save {
            OFN_OVERWRITEPROMPT
        } else {
            OFN_FILEMUSTEXIST
        };
    let picked = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if picked == 0 {
        let err = unsafe { CommDlgExtendedError() };
        return if err == 0 {
            Ok(None)
        } else {
            Err(format!("打开文件选择器失败（{err}）"))
        };
    }
    let len = filename
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(filename.len());
    Ok(Some(std::ffi::OsString::from_wide(&filename[..len]).into()))
}

#[cfg(not(windows))]
fn choose_file(path: String, _: bool) -> Result<Option<PathBuf>, String> {
    if path.trim().is_empty() {
        return Err("请输入完整的运行存档文件路径".into());
    }
    Ok(Some(path.into()))
}

pub(super) fn run(req: Request) -> Answer {
    match req {
        Request::Import(path) => choose_file(path, false)?
            .map(fs::read_to_string)
            .transpose()
            .map_err(|e| format!("无法导入运行存档：{e}")),
        Request::Export { path, json } => {
            let Some(path) = choose_file(path, true)? else {
                return Ok(None);
            };
            publish(&path, !cfg!(windows), |f| f.write_all(json.as_bytes()))
                .map_err(|e| format!("导出失败：{e}"))?;
            Ok(Some(String::new()))
        }
        Request::List => list(&directory()?),
        Request::Read(id) => fs::read_to_string(file(&directory()?, &id)?)
            .map(Some)
            .map_err(|e| format!("无法读取存档：{e}")),
        Request::Delete(id) => fs::remove_file(file(&directory()?, &id)?)
            .map(|()| Some(String::new()))
            .map_err(|e| format!("无法删除存档：{e}")),
        Request::Write {
            id,
            json,
            overwrite,
        } => {
            let dir = directory()?;
            fs::create_dir_all(&dir).map_err(|e| format!("无法创建存档目录：{e}"))?;
            let path = file(&dir, &id)?;
            if overwrite && !path.try_exists().map_err(|e| e.to_string())? {
                return Err("要覆盖的存档已不存在，请另存".into());
            }
            publish(&path, !overwrite, |f| f.write_all(json.as_bytes()))
                .map_err(|e| format!("存档提交失败：{e}"))?;
            Ok(Some(String::new()))
        }
    }
}
