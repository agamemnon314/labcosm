use super::{MapAction, MapEditor, layout, storage};
use eframe::egui;
use serde::{Deserialize, Serialize};
use sim_core::ScenarioDef;

pub(crate) const LAYOUT_FORMAT: &str = "labcosm-layout-v1";

#[derive(Serialize, Deserialize)]
struct LayoutDocument<T> {
    format: String,
    layout: T,
}

pub(super) fn encode(plan: &ScenarioDef) -> Result<String, String> {
    serde_json::to_string_pretty(&LayoutDocument {
        format: LAYOUT_FORMAT.into(),
        layout: plan,
    })
    .map_err(|e| e.to_string())
}

pub(super) fn decode(json: &str) -> Result<ScenarioDef, String> {
    if json.len() > 2_000_000 {
        return Err("布局 JSON 超过 2 MB".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("布局 JSON 无法解析：{e}"))?;
    match value.get("format") {
        None => serde_json::from_value(value).map_err(|e| format!("旧布局缺少必要数据：{e}")),
        Some(format) if format.as_str() == Some(LAYOUT_FORMAT) => {
            serde_json::from_value::<LayoutDocument<ScenarioDef>>(value)
                .map(|doc| doc.layout)
                .map_err(|e| format!("布局文档不完整：{e}"))
        }
        Some(format) => Err(format!(
            "此文件不是支持的布局文档（{format}）。运行存档请在会话菜单载入。"
        )),
    }
}

pub(super) enum DraftIntent {
    Leave(MapAction),
    Open { plan: Box<ScenarioDef>, saved: bool },
}

impl MapEditor {
    pub(super) fn save_with(
        &mut self,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        write(&encode(&self.plan)?)?;
        self.baseline = self.plan.clone();
        self.set_dirty(false);
        Ok(())
    }

    pub(super) fn set_dirty(&mut self, dirty: bool) {
        self.dirty = dirty;
        #[cfg(target_arch = "wasm32")]
        if dirty {
            if self.unload_guard.is_none() {
                self.unload_guard = storage::DirtyDraftGuard::install();
            }
        } else {
            self.unload_guard = None;
        }
    }

    pub(in crate::app) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(in crate::app) fn request_back(&mut self) -> MapAction {
        self.request_draft(DraftIntent::Leave(MapAction::Back))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn request_quit(&mut self) {
        self.transfer = None;
        self.message(Ok(""));
        self.intent = Some(DraftIntent::Leave(MapAction::Quit));
    }

    pub(super) fn request_open(&mut self, plan: Result<ScenarioDef, String>, saved: bool) {
        match plan.and_then(|p| layout::preview(&p).map(|_| p)) {
            Ok(plan) => {
                self.transfer = None;
                self.message(Ok(""));
                self.request_draft(DraftIntent::Open {
                    plan: Box::new(plan),
                    saved,
                });
            }
            Err(e) => self.message(Err(e)),
        }
    }

    fn request_draft(&mut self, destination: DraftIntent) -> MapAction {
        self.cancel_tool();
        self.message(Ok(""));
        self.intent = Some(destination);
        if self.dirty {
            MapAction::Stay
        } else {
            self.finish_draft(false)
        }
    }

    fn finish_draft(&mut self, discard: bool) -> MapAction {
        let Some(intent) = self.intent.take() else {
            return MapAction::Stay;
        };
        match intent {
            DraftIntent::Leave(action) => {
                if discard {
                    let plan = self.baseline.clone();
                    *self = Self::from_plan(plan);
                }
                action
            }
            DraftIntent::Open { plan, saved } => {
                if saved {
                    self.baseline = (*plan).clone();
                }
                self.plan = *plan;
                self.refresh_preview(layout::preview(&self.plan).expect("validated candidate"));
                self.history.clear();
                self.reset_view();
                self.message(Ok("已打开布局"));
                MapAction::Stay
            }
        }
    }

    fn save_and_continue(&mut self, write: impl FnOnce(&str) -> Result<(), String>) -> MapAction {
        if let Err(e) = self.save_with(write) {
            self.message(Err(format!("布局保存失败：{e}")));
            return MapAction::Stay;
        }
        if let Some(DraftIntent::Open { saved: true, plan }) = &mut self.intent {
            **plan = self.plan.clone();
        }
        self.finish_draft(false)
    }

    pub(super) fn confirm_layout(&mut self, ctx: &egui::Context) -> MapAction {
        let mut action = MapAction::Stay;
        egui::Window::new("布局草稿尚未保存")
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 64.).clamp(180., 350.));
                ui.label(format!("是否保存「{}」的布局编辑？", self.plan.title));
                if self.error {
                    ui.colored_label(crate::theme::DANGER_RED, &self.status);
                }
                if crate::app::shell::menu_button(ui, "保存布局并继续") {
                    action = self.save_and_continue(storage::save);
                }
                if crate::app::shell::menu_button(ui, "取消，保留草稿") {
                    self.intent = None;
                }
                if crate::app::shell::menu_button(ui, "放弃布局编辑并继续") {
                    action = self.finish_draft(true);
                }
            });
        action
    }
}

#[cfg(test)]
#[path = "document_checks.rs"]
mod checks;
