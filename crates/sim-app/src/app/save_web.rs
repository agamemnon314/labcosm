use super::save_io::{Answer, Request};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = globalThis, js_name = labcosmSaveIo)]
    async fn storage(op: &str, id: &str, data: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = globalThis, js_name = labcosmDirty)]
    pub(super) fn set_dirty(dirty: bool);
}

pub(super) async fn run(req: Request) -> Answer {
    let (op, id, data) = match req {
        Request::List => ("list", String::new(), String::new()),
        Request::Read(id) => ("read", id, String::new()),
        Request::Delete(id) => ("delete", id, String::new()),
        Request::Write {
            id,
            json,
            overwrite,
        } => (if overwrite { "overwrite" } else { "create" }, id, json),
        Request::Import(hint) => ("import", hint, String::new()),
        Request::Export { path, json } => ("export", path, json),
    };
    storage(op, &id, &data)
        .await
        .map(|v| v.as_string())
        .map_err(|v| js_sys::Error::from(v).message().into())
}
