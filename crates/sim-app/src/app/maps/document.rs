use super::{MapAction, MapEditor, layout, storage};
use eframe::egui;
use serde::{Deserialize, Serialize};
use sim_core::ScenarioDef;

const FORMAT: &str = "labcosm-layout-v1";

#[derive(Serialize, Deserialize)]
struct LayoutDocument<T> {
    format: String,
    layout: T,
}

pub(super) fn encode(plan: &ScenarioDef) -> Result<String, String> {
    serde_json::to_string_pretty(&LayoutDocument {
        format: FORMAT.into(),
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
        Some(format) if format.as_str() == Some(FORMAT) => {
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
    Back,
    Quit,
    Open { plan: Box<ScenarioDef>, saved: bool },
}

impl MapEditor {
    pub(super) fn save_with(
        &mut self,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        write(&encode(&self.plan)?)?;
        self.baseline = self.plan.clone();
        self.dirty = false;
        Ok(())
    }

    pub(in crate::app) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(in crate::app) fn request_back(&mut self) -> MapAction {
        self.request_draft(DraftIntent::Back)
    }

    pub(in crate::app) fn request_quit(&mut self) {
        self.transfer = None;
        self.intent = Some(DraftIntent::Quit);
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
            DraftIntent::Back | DraftIntent::Quit => {
                if discard {
                    let plan = self.baseline.clone();
                    *self = Self::from_plan(plan);
                }
                if matches!(intent, DraftIntent::Quit) {
                    MapAction::Quit
                } else {
                    MapAction::Back
                }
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
                ui.label("是否保存当前布局的编辑？");
                if self.error {
                    ui.colored_label(crate::theme::DANGER_RED, &self.status);
                }
                if ui.button("保存布局并继续").clicked() {
                    action = self.save_and_continue(storage::save);
                }
                if ui.button("取消，保留草稿").clicked() {
                    self.intent = None;
                }
                if ui.button("放弃布局编辑并继续").clicked() {
                    action = self.finish_draft(true);
                }
            });
        action
    }
}

#[cfg(test)]
#[path = "document_checks.rs"]
mod checks;
