use super::save::Slot;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::sync::mpsc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Entry {
    pub id: String,
    pub millis: u64,
    pub slot: Option<Slot>,
    pub problem: Option<String>,
}

pub(super) enum Request {
    List,
    Read(String),
    Write {
        id: String,
        json: String,
        overwrite: bool,
    },
    Delete(String),
    Import(String),
    Export {
        path: String,
        json: String,
    },
}

pub(super) type Answer = Result<Option<String>, String>;
pub(super) struct Reply {
    pub ticket: u64,
    pub result: Answer,
}
pub(super) struct Mailbox {
    pub sender: mpsc::Sender<Reply>,
    pub receiver: mpsc::Receiver<Reply>,
}
impl Default for Mailbox {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver }
    }
}
impl Mailbox {
    pub fn submit(&self, ticket: u64, req: Request, ctx: &egui::Context) {
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let finish = move |result| {
            let _ = sender.send(Reply { ticket, result });
            ctx.request_repaint();
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move { finish(super::save_web::run(req).await) });
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || finish(super::save_native::run(req)));
    }
}

pub(super) fn millis() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as u64
    }
}

pub(super) fn new_id(op: u64) -> String {
    #[cfg(target_arch = "wasm32")]
    let nonce = (js_sys::Math::random() * u64::MAX as f64) as u64;
    #[cfg(not(target_arch = "wasm32"))]
    let nonce = {
        use std::hash::BuildHasher;
        std::collections::hash_map::RandomState::new().hash_one((std::process::id(), op))
    };
    format!("{:016x}{:016x}", millis(), nonce ^ op)
}
