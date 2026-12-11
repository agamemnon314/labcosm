use super::{
    save_io::Request,
    save_transaction::{Choice, Operation},
    shell::menu_button,
    *,
};
use eframe::egui::{Key, Modifiers};

impl PdLabApp {
    pub(super) fn open_saves(&mut self, writing: bool, ctx: &egui::Context) {
        if self.saves.pending.is_some() {
            self.error = Some("正在完成存档操作，请稍候".into());
            if let Some(s) = &mut self.active {
                s.interaction.feedback = "正在完成存档操作，请稍候".into();
            }
            return;
        }
        if self.page == Page::Confirm {
            self.saves.before_confirm = self.saves.previous;
        }
        self.saves.previous = Some(self.page);
        self.saves.name = self
            .active
            .as_ref()
            .map_or(String::new(), |s| s.name.clone());
        self.saves.choice = None;
        self.saves.writing = writing;
        self.page = Page::Saves;
        self.refresh_slots(ctx);
    }
    pub(super) fn quick_save(&mut self, ctx: &egui::Context) {
        self.open_saves(true, ctx);
        if self.page == Page::Saves {
            self.saves.choice = self
                .active
                .as_ref()
                .and_then(|s| s.save.slot.clone())
                .map(Choice::Overwrite);
        }
    }
    pub(super) fn save_shortcut(&mut self, ctx: &egui::Context) -> bool {
        if cfg!(target_arch = "wasm32")
            || ctx.wants_keyboard_input()
            || ctx.memory(|m| m.any_popup_open())
            || self
                .active
                .as_ref()
                .is_some_and(|s| s.interaction.panel.is_some())
        {
            return false;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)) {
            self.quick_save(ctx);
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O)) {
            self.open_saves(false, ctx);
            return true;
        }
        false
    }
    pub(super) fn leave_saves(&mut self) {
        if self.saves.pending.is_some() && !self.saves.cancel_read() {
            self.error = Some("正在完成提交，请等待结果".into());
            return;
        }
        if self.saves.choice.take().is_some() {
            return;
        }
        self.page = self.saves.previous.take().unwrap_or(Page::Main);
        if self.page == Page::Confirm {
            self.saves.previous = self.saves.before_confirm.take();
        }
        self.error = None;
    }
    pub(super) fn load_slot(&mut self, id: String, ctx: &egui::Context) {
        self.io(Operation::Read(id.clone()), Request::Read(id), ctx);
    }
    pub(super) fn file_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.saves.notice.is_empty() {
            ui.label(&self.saves.notice);
        }
        if let Some(p) = &self.saves.pending {
            let cancel = p.op.cancellable();
            ui.label(if cancel {
                "正在读取存档…"
            } else {
                "正在完成持久提交，请稍候…"
            });
            if cancel && ui.button("取消读取").clicked() {
                self.saves.cancel_read();
                self.saves.notice = "已取消读取".into();
            }
            return;
        }
        if let Some(choice) = self.saves.choice.clone() {
            let (verb, name) = match &choice {
                Choice::Overwrite(slot) => ("覆盖", slot.name.as_str()),
                Choice::Delete(_, name) => ("删除", name.as_str()),
            };
            ui.label(format!("确定{verb}“{name}”？"));
            if menu_button(ui, &format!("确认{verb}")) {
                self.saves.choice = None;
                match choice {
                    Choice::Overwrite(slot) => self.capture_save(Some(slot), false, ctx),
                    Choice::Delete(id, _) => {
                        self.io(Operation::Delete(id.clone()), Request::Delete(id), ctx)
                    }
                }
            }
            if ui.button("取消").clicked() {
                self.saves.choice = None;
            }
            return;
        }
        if self.active.is_some() && self.saves.writing {
            ui.label("新存档名称");
            ui.text_edit_singleline(&mut self.saves.name);
            if ui
                .add_enabled(
                    !self.saves.name.trim().is_empty(),
                    egui::Button::new("保存为新槽"),
                )
                .clicked()
            {
                self.capture_save(None, false, ctx);
            }
        }
        if self.saves.rows.is_empty() {
            ui.label("没有已保存的运行。");
        }
        self.slot_rows(ui, ctx);
        ui.separator();
        #[cfg(not(any(windows, target_arch = "wasm32")))]
        {
            ui.label("导入或导出的文件路径（.labcosm）");
            ui.text_edit_singleline(&mut self.saves.path);
        }
        ui.horizontal_wrapped(|ui| {
            if self.saves.previous != Some(Page::Confirm) && ui.button("导入运行存档文件").clicked()
            {
                self.io(
                    Operation::Import,
                    Request::Import(self.saves.path.clone()),
                    ctx,
                );
            }
            if self.active.is_some() && ui.button("导出当前运行").clicked() {
                self.capture_save(
                    self.active.as_ref().and_then(|s| s.save.slot.clone()),
                    true,
                    ctx,
                );
            }
            if ui.button("刷新列表").clicked() {
                self.refresh_slots(ctx);
            }
        });
        if menu_button(ui, "返回") {
            self.leave_saves();
        }
    }
    fn slot_rows(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        for index in 0..self.saves.rows.len() {
            let entry = &self.saves.rows[index];
            let id = entry.id.clone();
            let slot = entry.slot.clone();
            let name = slot
                .as_ref()
                .map_or_else(|| format!("无法读取的槽 {id}"), |s| s.name.clone());
            ui.separator();
            ui.strong(&name);
            if let Some(slot) = &slot {
                ui.label(format!("第 {} 拍", slot.tick));
            }
            if let Some(error) = &entry.problem {
                ui.colored_label(theme::DANGER_RED, error);
            }
            ui.push_id(&id, |ui| {
                ui.horizontal(|ui| {
                    if self.saves.previous != Some(Page::Confirm) && ui.button("载入").clicked() {
                        self.load_slot(id.clone(), ctx);
                    }
                    if self.active.is_some()
                        && self.saves.writing
                        && let Some(slot) = slot
                        && ui.button("覆盖此槽").clicked()
                    {
                        self.saves.choice = Some(Choice::Overwrite(slot));
                    }
                    if ui.button("删除").clicked() {
                        self.saves.choice = Some(Choice::Delete(id.clone(), name));
                    }
                })
            });
        }
    }
    pub(super) fn main_saves(&mut self, ui: &mut egui::Ui) {
        if self
            .saves
            .pending
            .as_ref()
            .is_some_and(|p| p.op.cancellable())
        {
            ui.label("正在读取存档…");
            if ui.button("取消读取").clicked() {
                self.saves.cancel_read();
            }
            return;
        }
        if let Some(first) = self.saves.rows.first() {
            let id = first.id.clone();
            let name = first
                .slot
                .as_ref()
                .map_or("存档不可读", |s| s.name.as_str());
            if menu_button(ui, &format!("继续 · {name}")) {
                self.load_slot(id, ui.ctx());
            }
        }
        if menu_button(ui, "载入运行存档") {
            self.open_saves(false, ui.ctx());
        }
    }
}
