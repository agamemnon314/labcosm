use super::*;
use crate::art;
use eframe::egui::{Color32, RichText, Vec2};

const SCENES: [(ScenarioPreset, &str, &str); 3] = [
    (
        ScenarioPreset::S17Physical,
        "样品处理室",
        "一名研究员、一台分析仪和一个储位。手动完成单份样品的处理。",
    ),
    (
        ScenarioPreset::S16GowningFatigue,
        "洁净车间",
        "在多个房间观察人员、设备、样品与正在执行的工作。",
    ),
    (
        ScenarioPreset::NightShift,
        "松川研究所 · 夜班",
        "60 人的多室研究所。由调度器分派样品处理与设备检查。",
    ),
];

impl PdLabApp {
    /// Launch one of the normal catalog entries using the same session as the menu.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn run_scene(&mut self, id: &str, now: f64) -> Result<(), String> {
        if self.active.is_some() {
            return Err("不能同时启动场景和截图预设".into());
        }
        for (preset, name, _) in SCENES {
            let scene = preset.try_load_scenario().map_err(|e| e.to_string())?;
            if scene.id == id {
                let mut session = Session::build(preset, scene, name.into(), now)?;
                session.world.set_paused(false);
                self.replace_session(session);
                return Ok(());
            }
        }
        Err(format!("场景目录中没有 {id}"))
    }

    pub(super) fn request(&mut self, to: Destination) {
        if self
            .saves
            .pending
            .as_ref()
            .is_some_and(|p| !p.op.cancellable())
        {
            self.error = Some("正在完成存档提交，请稍候".into());
            return;
        }
        self.saves.cancel_read();
        self.cancel_page = self.page;
        self.pending = Some(to);
        self.page = Page::Confirm;
        if let Some(s) = &mut self.active {
            s.interaction.clear();
            s.last_time_secs = None;
        }
    }

    pub(super) fn prepare(
        &mut self,
        preset: ScenarioPreset,
        scenario: Result<sim_core::ScenarioDef, String>,
        name: String,
        now: f64,
    ) {
        let candidate = scenario.and_then(|scene| Session::build(preset, scene, name, now));
        self.stage_candidate(candidate, false);
    }

    pub(super) fn stage_candidate(&mut self, candidate: Result<Session, String>, developer: bool) {
        match candidate {
            Ok(candidate) if self.active.is_some() => self.request(Destination::Install {
                candidate: Box::new(candidate),
                developer,
            }),
            Ok(candidate) => self.replace_session(candidate),
            Err(error) => {
                self.error = Some(format!("无法创建运行：{error}"));
                if self.page == Page::Editor {
                    if let Some(editor) = &mut self.editor {
                        editor.run_error(error);
                    }
                } else if self.page == Page::World {
                    self.page = Page::Menu;
                }
                if self.active.is_none() {
                    self.page = Page::Main;
                }
            }
        }
    }

    pub(super) fn discard(&mut self, _ctx: &egui::Context) {
        match self.pending.take() {
            Some(Destination::Install {
                candidate: session,
                developer: dev,
            }) => {
                self.replace_session(*session);
                self.developer = dev;
            }
            Some(Destination::Main) => {
                self.active = None;
                self.developer = false;
                self.page = Page::Main;
                self.input.clear();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(Destination::Quit) => {
                self.editor = None;
                self.active = None;
                self.page = Page::Main;
                _ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => self.page = Page::Main,
        }
    }

    pub(super) fn cancel(&mut self) {
        if self.page == Page::Saves {
            self.leave_saves();
            return;
        }
        self.error = None;
        self.page = match self.page {
            Page::Confirm => {
                self.pending = None;
                self.cancel_page
            }
            Page::New | Page::Editor if self.active.is_none() => Page::Main,
            Page::New => Page::Menu,
            Page::Menu | Page::Editor => Page::World,
            page => page,
        };
        if let Some(s) = &mut self.active {
            s.last_time_secs = None;
        }
    }

    pub(super) fn open_catalog(&mut self) {
        if self
            .saves
            .pending
            .as_ref()
            .is_some_and(|p| matches!(p.op, save_transaction::Operation::List))
        {
            self.saves.initialized = false;
        }
        self.saves.cancel_read();
        self.chosen = None;
        self.world_name.clear();
        self.error = None;
        self.page = Page::New;
    }

    fn menu_background(&self, ctx: &egui::Context, now: f64) {
        let rect = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(rect, 0.0, theme::SLATE_BG);
        if self.active.is_none() {
            theme::draw_title_field(&painter, rect);
        }
        if let Some(s) = &self.active {
            let view = s.world.view();
            let proj = s
                .camera
                .projection_in(MapCamera::world_viewport(rect), view.room);
            art::draw_world(
                &painter,
                &view,
                &s.visuals,
                &proj,
                None,
                s.selected.as_ref(),
                &s.tasks_ui,
                now,
                s.world.subtick_progress(),
            );
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(184));
        }
    }

    pub(super) fn show_menu(&mut self, ctx: &egui::Context, now: f64) {
        self.menu_background(ctx, now);
        let title = match self.page {
            Page::Main => "Labcosm",
            Page::New => "新建世界",
            Page::Menu => self.active.as_ref().map_or("会话菜单", |s| s.name.as_str()),
            Page::Confirm => "离开当前运行？",
            Page::Saves => "运行存档",
            _ => return,
        }
        .to_owned();
        let launch = self.page == Page::Main && ctx.screen_rect().width() >= 780.;
        let (anchor, offset) = if launch {
            (
                egui::Align2::RIGHT_CENTER,
                egui::vec2(-ctx.screen_rect().width() * 0.08, 0.),
            )
        } else {
            (egui::Align2::CENTER_CENTER, Vec2::ZERO)
        };
        let max_width =
            (ctx.screen_rect().width() - 48.0).clamp(220.0, if launch { 314. } else { 460. });
        egui::Window::new(&title)
            .id(egui::Id::new("application_menu"))
            .anchor(anchor, offset)
            .resizable(false)
            .collapsible(false)
            .frame(egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(18.0)))
            .title_bar(false)
            .movable(false)
            .auto_sized()
            .show(ctx, |ui| {
                ui.set_width(max_width);
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 76.0).max(100.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.style_mut()
                            .text_styles
                            .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .size(if launch { 47. } else { 27. })
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if self.page == Page::Main
                                && ui
                                    .button("经营练习")
                                    .on_hover_text("进入三班实验室经营练习")
                                    .clicked()
                            {
                                self.desk = Some(super::operations::Desk::new());
                            }
                        });
                        if launch {
                            ui.label(
                                RichText::new("实 验 室 世 界")
                                    .size(14.)
                                    .color(theme::AMBER_BRIGHT),
                            );
                        }
                        ui.separator();
                        if let Some(error) = &self.error {
                            ui.colored_label(theme::DANGER_RED, error);
                        }
                        match self.page {
                            Page::Main => {
                                if menu_button(ui, "新建世界") {
                                    self.open_catalog();
                                }
                                self.main_saves(ui);
                                ui.columns(3, |cols| {
                                    if menu_button(&mut cols[0], "布局编辑器") {
                                        self.open_editor();
                                    }
                                    if menu_button(&mut cols[1], "工单演示") {
                                        match tour::Spectator::open() {
                                            Ok(tour) => self.tour = Some(tour),
                                            Err(err) => self.error = Some(err),
                                        }
                                    }
                                    if menu_button(&mut cols[2], "经营挑战") {
                                        match campaign::Viewer::open() {
                                            Ok(viewer) => self.campaign = Some(viewer),
                                            Err(err) => self.error = Some(err),
                                        }
                                    }
                                });
                                display_settings(ui);
                                if crate::platform::can_quit_app() && menu_button(ui, "退出应用")
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            Page::New => self.catalog(ui, now),
                            Page::Menu => self.session_menu(ui),
                            Page::Confirm => self.confirmation(ui, ctx),
                            Page::Saves => self.file_menu(ui, ctx),
                            _ => {}
                        }
                        ui.add_space(6.0);
                    });
            });
    }

    fn confirmation(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(current) = &self.active else { return };
        let (destination, confirm) = match &self.pending {
            Some(Destination::Install { candidate, .. }) => {
                (format!("进入“{}”", candidate.name), "放弃并进入新世界")
            }
            Some(Destination::Main) => ("返回主菜单".to_owned(), "放弃并返回主菜单"),
            #[cfg(not(target_arch = "wasm32"))]
            Some(Destination::Quit) => ("退出 Labcosm".to_owned(), "放弃并退出应用"),
            None => return,
        };
        ui.label(format!(
            "“{}”的运行进度尚未保存。继续将结束这次运行并{destination}。",
            current.name
        ));
        if menu_button(ui, "保存并继续") {
            self.quick_save(ctx);
        }
        if menu_button(ui, "取消") {
            self.cancel();
        }
        if menu_button(ui, confirm) {
            self.discard(ctx);
        }
    }

    fn catalog(&mut self, ui: &mut egui::Ui, now: f64) {
        for (preset, name, description) in SCENES {
            if ui
                .selectable_label(self.chosen == Some(preset), RichText::new(name).size(17.0))
                .clicked()
            {
                self.chosen = Some(preset);
                self.world_name = name.into();
            }
            ui.label(description);
        }
        ui.separator();
        ui.label("世界名称");
        ui.add(egui::TextEdit::singleline(&mut self.world_name).desired_width(f32::INFINITY));
        let name = self.world_name.trim().to_owned();
        if ui
            .add_enabled(
                self.chosen.is_some() && !name.is_empty(),
                egui::Button::new("进入世界"),
            )
            .clicked()
            && let Some(preset) = self.chosen
        {
            self.prepare(
                preset,
                preset.try_load_scenario().map_err(|e| e.to_string()),
                name,
                now,
            );
        }
        if ui.button("返回").clicked() {
            self.cancel();
        }
    }

    fn session_menu(&mut self, ui: &mut egui::Ui) {
        if menu_button(ui, "返回现场") {
            self.cancel();
        }
        if let Some(s) = &self.active {
            ui.label(if s.is_dirty() {
                "当前运行有未保存进展"
            } else {
                "当前运行已保存"
            });
        }
        if !self.saves.notice.is_empty() {
            ui.label(&self.saves.notice);
        }
        if menu_button(ui, "保存运行") {
            self.quick_save(ui.ctx());
        }
        if menu_button(ui, "另存为") {
            self.open_saves(true, ui.ctx());
        }
        if menu_button(ui, "载入运行存档") {
            self.open_saves(false, ui.ctx());
        }
        if menu_button(ui, "新建世界") {
            self.open_catalog();
        }
        if menu_button(ui, "布局编辑器") {
            self.open_editor();
        }
        if menu_button(
            ui,
            if self.developer {
                "关闭开发工具"
            } else {
                "打开开发工具"
            },
        ) {
            self.developer = !self.developer;
            if let Some(s) = &mut self.active {
                s.interaction.clear();
                s.camera.cancel_drag();
                s.camera.pan_tool = false;
                s.open_drawer = self.developer.then_some(MainDrawer::Dispatch);
            }
            self.cancel();
        }
        display_settings(ui);
        if menu_button(ui, "返回主菜单") {
            self.request(Destination::Main);
        }
    }

    pub(super) fn open_editor(&mut self) {
        let editor = self.editor.get_or_insert_with(maps::MapEditor::open);
        editor.cancel_tool();
        self.input.clear();
        if let Some(s) = &mut self.active {
            s.camera.cancel_drag();
            s.interaction.clear();
            s.last_time_secs = None;
        }
        self.page = Page::Editor;
    }

    pub(super) fn show_editor(&mut self, ctx: &egui::Context, now: f64) {
        let active = self.active.as_ref().map(|s| (&s.scenario, s.name.as_str()));
        let editor = self.editor.as_mut().expect("editor route owns a draft");
        match editor.show(ctx, active) {
            maps::MapAction::Back => self.cancel(),
            #[cfg(not(target_arch = "wasm32"))]
            maps::MapAction::Quit => {
                if self.active.is_some() {
                    self.request(Destination::Quit);
                } else {
                    self.editor = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            maps::MapAction::Run => {
                let scene = editor.scenario().clone();
                let name = scene.title.clone();
                self.prepare(ScenarioPreset::FacilityMap, Ok(scene), name, now);
            }
            maps::MapAction::Stay => {}
        }
    }
}

fn display_settings(ui: &mut egui::Ui) {
    ui.collapsing("显示设置", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("界面缩放");
            let current = ui.ctx().zoom_factor();
            for percent in [80, 100, 125, 150] {
                let scale = percent as f32 / 100.;
                let enabled =
                    scale <= 1. || ui.ctx().screen_rect().width() * current / scale >= 1024.;
                let option = egui::SelectableLabel::new(
                    (current - scale).abs() < 0.001,
                    format!("{percent}%"),
                );
                if ui
                    .add_enabled(enabled, option)
                    .on_disabled_hover_text("请先增大窗口")
                    .clicked()
                {
                    ui.ctx().set_zoom_factor(scale);
                }
            }
        });
    });
}

pub(super) fn menu_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add_sized(
        [ui.available_width(), 34.0],
        egui::Button::new(RichText::new(text).size(16.0)),
    )
    .clicked()
}
