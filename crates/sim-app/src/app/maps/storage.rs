#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use std::{
        env, fs,
        io::{ErrorKind, Write},
        path::PathBuf,
    };

    fn path() -> Result<PathBuf, String> {
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("XDG_DATA_HOME"))
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .ok_or("无法确定布局保存目录")?;
        Ok(base.join("pd-world").join("facility-map.json"))
    }
    pub fn load() -> Result<Option<String>, String> {
        match fs::read_to_string(path()?) {
            Ok(json) => Ok(Some(json)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    pub fn save(json: &str) -> Result<(), String> {
        let target = path()?;
        let dir = target.parent().ok_or("无布局目录")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let tmp = dir.join(format!(".facility-{}-{nonce}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let flushed = file
            .write_all(json.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let result = flushed.and_then(|()| fs::rename(&tmp, target));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(|e| e.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    const KEY: &str = "pd-world.facility-map.v1";
    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| "浏览器存储不可用，可使用 JSON 导出".into())
    }
    pub fn load() -> Result<Option<String>, String> {
        storage()?.get_item(KEY).map_err(|_| "读取地图失败".into())
    }
    pub fn save(json: &str) -> Result<(), String> {
        storage()?
            .set_item(KEY, json)
            .map_err(|_| "保存地图失败，可使用 JSON 导出".into())
    }
}

pub(super) use platform::{load, save};
