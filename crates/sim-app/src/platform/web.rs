use crate::assets::CustomScenarioEntry;
use crate::platform::ImportKind;
use eframe::egui;
use sim_core::scenario::Scenario;
use std::cell::RefCell;
use std::collections::VecDeque;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

const STORAGE_KEY: &str = "pd_world.saved_scenarios.v1";

thread_local! {
    static OPEN_QUEUE: RefCell<VecDeque<(ImportKind, Result<String, String>)>> =
        const { RefCell::new(VecDeque::new()) };
}

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    None
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load_custom_scenarios() -> Vec<CustomScenarioEntry> {
    let Some(storage) = local_storage() else {
        return Vec::new();
    };
    let Ok(Some(raw)) = storage.get_item(STORAGE_KEY) else {
        return Vec::new();
    };
    let mut list: Vec<CustomScenarioEntry> = serde_json::from_str(&raw).unwrap_or_default();
    list.sort_by(|a, b| a.name_zh.cmp(&b.name_zh));
    list
}

pub fn save_custom_scenario(scenario: &Scenario) -> Result<String, String> {
    let json = serde_json::to_string_pretty(scenario).map_err(|e| e.to_string())?;
    let mut list = load_custom_scenarios();
    list.retain(|e| e.id != scenario.scenario_id);
    list.push(CustomScenarioEntry {
        id: scenario.scenario_id.clone(),
        name_zh: scenario.name_zh.clone(),
        json,
    });
    let storage = local_storage().ok_or_else(|| "浏览器未开启 localStorage".to_string())?;
    let serialized = serde_json::to_string(&list).map_err(|e| e.to_string())?;
    storage
        .set_item(STORAGE_KEY, &serialized)
        .map_err(|e| format!("{e:?}"))?;
    Ok(format!("localStorage:{}", scenario.scenario_id))
}

pub fn delete_custom_scenario(id: &str) {
    let Some(storage) = local_storage() else {
        return;
    };
    let mut list = load_custom_scenarios();
    list.retain(|e| e.id != id);
    if let Ok(serialized) = serde_json::to_string(&list) {
        let _ = storage.set_item(STORAGE_KEY, &serialized);
    }
}

pub fn trigger_open_json_dialog(ctx: &egui::Context, kind: ImportKind) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(el) = doc.create_element("input") else {
        return;
    };
    let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    input.set_type("file");
    input.set_accept(".json,application/json");
    let _ = input.set_attribute("style", "display:none");
    if let Some(body) = doc.body() {
        let _ = body.append_child(&input);
    }

    let ctx_clone = ctx.clone();
    let input_ref = input.clone();
    let on_change = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev: web_sys::Event| {
        if let Some(files) = input_ref.files()
            && let Some(file) = files.get(0)
            && let Ok(reader) = web_sys::FileReader::new()
        {
            let r_clone = reader.clone();
            let ctx_inner = ctx_clone.clone();
            let on_load = Closure::<dyn FnMut(web_sys::Event)>::once(move |_| {
                let res = r_clone
                    .result()
                    .ok()
                    .and_then(|v| v.as_string())
                    .ok_or_else(|| "读取所选文件文本失败".to_string());
                OPEN_QUEUE.with(|q| q.borrow_mut().push_back((kind, res)));
                ctx_inner.request_repaint();
            });
            reader.set_onloadend(Some(on_load.as_ref().unchecked_ref()));
            on_load.forget();
            let _ = reader.read_as_text(&file);
        }
        input_ref.remove();
    });
    input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
    on_change.forget();
    input.click();
}

pub fn poll_opened_json() -> Option<(ImportKind, Result<String, String>)> {
    OPEN_QUEUE.with(|q| q.borrow_mut().pop_front())
}

pub fn save_json_dialog(default_name: &str, json_text: &str) -> Result<Option<String>, String> {
    let win = web_sys::window().ok_or_else(|| "无法访问 window".to_string())?;
    let doc = win
        .document()
        .ok_or_else(|| "无法访问 document".to_string())?;
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(json_text));
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type("application/json;charset=utf-8");
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &bag)
        .map_err(|e| format!("{e:?}"))?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(|e| format!("{e:?}"))?;

    let el = doc.create_element("a").map_err(|e| format!("{e:?}"))?;
    let anchor = el
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|e| format!("{e:?}"))?;
    anchor.set_href(&url);
    anchor.set_download(default_name);
    if let Some(body) = doc.body() {
        let _ = body.append_child(&anchor);
    }
    anchor.click();
    anchor.remove();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(Some(default_name.to_string()))
}

pub fn can_quit_app() -> bool {
    false
}
