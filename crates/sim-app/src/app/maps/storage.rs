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
        crate::app::save_native::publish(&target, false, |f| f.write_all(json.as_bytes()))
            .map_err(|e| e.to_string())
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

#[cfg(target_arch = "wasm32")]
pub(super) use draft_guard::DirtyDraftGuard;

#[cfg(target_arch = "wasm32")]
mod draft_guard {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};

    // A draft can outlive a Session or exist before the first world is created.
    pub(in crate::app::maps) struct DirtyDraftGuard {
        window: web_sys::Window,
        callback: Closure<dyn FnMut(web_sys::Event)>,
    }

    impl DirtyDraftGuard {
        pub(in crate::app::maps) fn install() -> Option<Self> {
            let window = web_sys::window()?;
            let callback = Closure::wrap(Box::new(|event: web_sys::Event| {
                event.prevent_default();
                let _ = js_sys::Reflect::set(
                    event.as_ref(),
                    &JsValue::from_str("returnValue"),
                    &JsValue::from_str(""),
                );
            }) as Box<dyn FnMut(_)>);
            window
                .add_event_listener_with_callback("beforeunload", callback.as_ref().unchecked_ref())
                .ok()?;
            Some(Self { window, callback })
        }
    }

    impl Drop for DirtyDraftGuard {
        fn drop(&mut self) {
            let _ = self.window.remove_event_listener_with_callback(
                "beforeunload",
                self.callback.as_ref().unchecked_ref(),
            );
        }
    }
}
