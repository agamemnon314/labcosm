use super::{
    SelectedTarget as Target, Session,
    command_provider::{Draft, options},
    targeting::Context,
};
use crate::theme::{ActionIcon, action_tile};
use eframe::egui::{self, Align2, Color32};
use sim_core::{ProcessStage, WorkerId, WorldView};

fn actor_picker(ui: &mut egui::Ui, view: &WorldView, actor: &mut Option<WorkerId>) {
    let text = actor
        .and_then(|w| Target::Worker(w).name(view))
        .unwrap_or_else(|| "选择执行者…".into());
    egui::ComboBox::from_id_salt("command_actor")
        .selected_text(text)
        .show_ui(ui, |ui| {
            for w in &view.workers {
                ui.selectable_value(actor, Some(w.id), &w.name);
            }
        });
}

fn command_icon(d: &Draft) -> ActionIcon {
    use sim_core::{Command, PhysicalAction as A};
    match &d.command {
        Command::WorkerControl { .. } => ActionIcon::Stop,
        Command::LoadSelection { .. } => ActionIcon::Deposit,
        Command::SubmitAction { action } => match action {
            A::MoveWorker { .. } => ActionIcon::Move,
            A::TakeFromRun { .. } | A::PickupSample { .. } => ActionIcon::Take,
            A::LoadChamber { .. } | A::PlaceSample { .. } => ActionIcon::Deposit,
            A::Maintain { .. } => ActionIcon::Service,
            A::SanitizeRoom { .. } => ActionIcon::Clean,
            A::Train { .. } | A::Assess { .. } => ActionIcon::Learn,
            A::StartRun { .. } | A::StartProcess { .. } | A::StartBatchRun { .. } => {
                ActionIcon::Run
            }
            _ => ActionIcon::Other,
        },
        _ => ActionIcon::Other,
    }
}

impl Session {
    pub(super) fn inspector(
        &mut self,
        ctx: &egui::Context,
        v: &WorldView,
        generation: u64,
        now: f64,
    ) -> bool {
        let Some(target) = self.selected.clone() else {
            return false;
        };
        let Some(name) = target.name(v) else {
            self.select(None, false, now);
            self.interaction.feedback = "所选对象已离开当前世界".into();
            return false;
        };
        let width = (ctx.screen_rect().width() - 220.).clamp(230., 432.);
        let panel = egui::Area::new("world_selection".into())
            .anchor(Align2::LEFT_BOTTOM, [0., -36.])
            .movable(false)
            .show(ctx, |ui| {
                if self.interaction.panel.is_some() {
                    ui.disable();
                }
                egui::Frame::window(ui.style())
                    .inner_margin(10.)
                    .show(ui, |ui| {
                        ui.set_width(width - 20.);
                        ui.set_min_height(145.);
                        ui.horizontal(|ui| {
                            if let Target::Worker(id) = &target
                                && let Some(w) = v.workers.iter().find(|w| w.id == *id)
                            {
                                let (r, portrait) = ui.allocate_exact_size(
                                    egui::Vec2::splat(40.),
                                    egui::Sense::click(),
                                );
                                if portrait.on_hover_text("定位到此人").clicked() {
                                    self.camera.focus_grid_pos(w.pos, v.room);
                                    self.camera.zoom = 2.2;
                                }
                                self.portraits.draw(ui.painter(), r, w);
                                ui.vertical(|ui| {
                                    ui.strong(&name);
                                    ui.colored_label(crate::theme::TEXT_MUTED, w.role.label_cn());
                                });
                            } else {
                                ui.add_sized(
                                    [width * 0.53, 34.],
                                    egui::Label::new(egui::RichText::new(&name).strong().size(16.))
                                        .truncate(),
                                )
                                .on_hover_text(&name);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("关闭").clicked() {
                                        self.select(None, false, now);
                                    }
                                    if ui.button("历史").clicked() {
                                        self.notices.history_requested = true;
                                    }
                                },
                            );
                        });
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt(&target)
                            .max_height(91.)
                            .show(ui, |ui| {
                                self.details(ui, v, &target, now);
                                if let Some(pos) = target.position(v, false)
                                    && let Some(room) = v.room_at(pos)
                                    && !matches!(target, Target::Room(_))
                                    && ui
                                        .small_button(format!("所在房间 · {}", room.name))
                                        .clicked()
                                {
                                    self.select(Some(Target::Room(room.id)), false, now);
                                }
                            });
                    });
            });
        let over = |r: egui::Rect| ctx.pointer_hover_pos().is_some_and(|p| r.contains(p));
        if self.selected.as_ref() != Some(&target) {
            return true;
        }
        let grid = egui::Area::new("selection_actions".into())
            .movable(false)
            .anchor(Align2::LEFT_BOTTOM, [width + 6., -40.])
            .show(ctx, |ui| {
                if self.interaction.panel.is_some() {
                    ui.disable();
                }
                ui.set_width((ctx.screen_rect().width() - width - 214.).clamp(168., 580.));
                self.action_grid(ui, v, &target, generation, now);
            });
        over(panel.response.rect) || over(grid.response.rect)
    }

    fn action_grid(
        &mut self,
        ui: &mut egui::Ui,
        v: &WorldView,
        target: &Target,
        generation: u64,
        now: f64,
    ) {
        let actor = match target {
            Target::Workers(_) => {
                ui.label("执行动作前请单选一人");
                return;
            }
            Target::Worker(id) => Some(*id),
            Target::Door(_) | Target::Cell(_) => return,
            _ => {
                egui::Frame::popup(ui.style())
                    .inner_margin(5.)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("执行者");
                            actor_picker(ui, v, &mut self.interaction.inspector_actor);
                        })
                    });
                self.interaction.inspector_actor
            }
        };
        let drafts = options(v, &self.world, generation, actor, target);
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt(target)
            .max_height(158.)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4., 4.);
                    if let Target::Worker(id) = target
                        && action_tile(ui, ActionIcon::Move, "选择移动目的地")
                            .on_hover_text("左键确定位置，右键取消")
                            .clicked()
                    {
                        self.camera.pan_tool = false;
                        self.interaction.moving = Some((generation, *id));
                    }
                    for d in &drafts {
                        let check = d.check(&self.world, v, generation);
                        let response = ui
                            .add_enabled_ui(check.is_ok(), |ui| {
                                action_tile(ui, command_icon(d), &d.title)
                            })
                            .inner;
                        if let Err(reason) = check {
                            response.on_disabled_hover_text(reason);
                        } else if response.clicked() {
                            chosen = Some(d.clone());
                        }
                    }
                });
            });
        if let Some(d) = chosen {
            self.submit_draft(d, generation);
            self.harvest_feedback(Some(target.clone()), v, now);
        }
    }

    fn buttons(
        &self,
        ui: &mut egui::Ui,
        v: &WorldView,
        generation: u64,
        drafts: &[Draft],
    ) -> Option<Draft> {
        for draft in drafts {
            let check = draft.check(&self.world, v, generation);
            if ui
                .add_enabled(
                    check.is_ok(),
                    egui::Button::new(&draft.title).min_size(egui::vec2(ui.available_width(), 26.)),
                )
                .clicked()
            {
                return Some(draft.clone());
            }
            if let Err(reason) = check {
                ui.colored_label(crate::theme::WARN_YELLOW, reason);
            }
        }
        None
    }

    fn related(&mut self, ui: &mut egui::Ui, v: &WorldView, target: Target, now: f64) {
        if let Some(name) = target.name(v)
            && ui.small_button(name).clicked()
        {
            self.select(Some(target), false, now);
        }
    }

    fn details(&mut self, ui: &mut egui::Ui, v: &WorldView, target: &Target, now: f64) {
        match target {
            Target::Worker(id) => {
                if let Some(w) = v.workers.iter().find(|w| w.id == *id) {
                    self.worker_details(ui, v, w, now);
                }
            }
            Target::Station(id) => {
                if let Some(st) = v.stations.iter().find(|st| st.id == *id) {
                    self.station_details(ui, v, st, now);
                }
            }
            Target::Slot(id) => {
                if let Some(s) = v.storage_slots.iter().find(|s| s.id == *id) {
                    ui.label(format!(
                        "取放位 ({}, {})",
                        s.interaction_pos.x, s.interaction_pos.y
                    ));
                    if let Some(id) = s.occupant {
                        ui.label("架上样品");
                        self.related(ui, v, Target::Sample(id), now);
                    } else {
                        ui.label("储位空闲");
                    }
                }
            }
            Target::Sample(id) => {
                if let Some(s) = v.samples.iter().find(|s| s.id == *id) {
                    ui.label("当前位置");
                    self.related(ui, v, Target::from_location(s.location), now);
                    ui.label(format!("已完成 {} 道设备处理", s.completed_stations.len()));
                    if s.thermally_compromised {
                        ui.label("样品已失活");
                    }
                    ui.collapsing("数量、暴露与读数", |ui| {
                        if let Some(c) = v.quantities.containers.iter().find(|c| c.carrier == *id) {
                            ui.label(format!("数量 {} / {} 单位", c.units, c.capacity));
                        } else {
                            ui.label("数量模型不适用");
                        }
                        if let Some(limit) = s.max_ambient_exposure_ticks {
                            ui.label(format!(
                                "环境暴露 {} 拍 / 容许 {} 拍",
                                s.ambient_exposure_ticks, limit
                            ));
                        } else {
                            ui.label("未设置暴露上限");
                        }
                        if let Some(r) = v
                            .quantities
                            .readings
                            .iter()
                            .rev()
                            .find(|r| r.input.carrier == *id)
                        {
                            ui.label(format!("最近读数 {} · 第 {} 拍", r.value, r.tick.0));
                        } else {
                            ui.label("暂无读数");
                        }
                    });
                }
            }
            Target::Workers(ids) => {
                for w in v.workers.iter().filter(|w| ids.contains(&w.id)) {
                    ui.label(format!(
                        "{} · ({}, {}) · {}",
                        w.name,
                        w.pos.x,
                        w.pos.y,
                        if w.busy { "作业中" } else { "空闲" }
                    ));
                }
            }
            Target::Room(id) => {
                if let Some(r) = v.rooms.iter().find(|r| r.id == *id) {
                    if let Some((value, min, meets)) = crate::art::cleanliness::reading(Some(r)) {
                        ui.label(format!("洁净度 {value}‰ · 阈值 {min}‰"));
                        ui.label(if !meets {
                            "当前低于阈值"
                        } else {
                            "当前已达标"
                        });
                        ui.collapsing("空间详情", |ui| {
                            ui.label(format!("房间面积 {} 格", r.cell_count));
                        });
                    } else {
                        ui.label("未测绘，洁净度未知");
                    }
                }
            }
            Target::Door(id) => {
                if let Some(d) = v.doors.iter().find(|d| d.id == *id) {
                    ui.label(if d.is_open { "已开启" } else { "已关闭" });
                }
            }
            Target::Cell(_) => {}
        }
    }

    fn worker_details(
        &mut self,
        ui: &mut egui::Ui,
        v: &WorldView,
        w: &sim_core::WorkerView,
        now: f64,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "位置 ({}, {}) · {}",
                w.pos.x,
                w.pos.y,
                super::shell_management::worker_status(w)
            ));
            if w.has_ergonomics {
                ui.label(format!("疲劳 {}‰", w.fatigue_permille));
            }
            if w.active_job_id.is_some() {
                if w.moving {
                    ui.label(format!("路径剩余 {} 格", w.path_remaining.len()));
                } else {
                    ui.label(format!("本步操作剩余 {} 拍", w.ticks_remaining));
                }
            }
        });
        if let Some(id) = w.carried_samples.first() {
            ui.horizontal(|ui| {
                ui.colored_label(
                    crate::theme::AMBER_BRIGHT,
                    format!("携带 {} 份", w.carried_samples.len()),
                );
                self.related(ui, v, Target::Sample(*id), now);
            });
        }
        ui.collapsing("能力与随身物料", |ui| {
            if let Some(job) = w.active_job_id {
                ui.label(format!("作业标识 {job}"));
            }
            ui.label(format!("技能：{}", format_skills_cn(w.skills)));
            ui.label(format!(
                "装载熟练度 {}‰ · 凭证 {} 项",
                w.training.proficiency.rate_permille,
                w.training.credentials.len()
            ));
            if !w.has_ergonomics {
                ui.label("疲劳模型不适用");
            }
            for id in w.carried_samples.iter().skip(1) {
                self.related(ui, v, Target::Sample(*id), now);
            }
        });
    }

    fn station_details(
        &mut self,
        ui: &mut egui::Ui,
        v: &WorldView,
        s: &sim_core::StationView,
        now: f64,
    ) {
        ui.label(format!(
            "操作位 ({}, {})",
            s.interaction_pos.x, s.interaction_pos.y
        ));
        if let Some(p) = &s.process {
            let status = match p.stage {
                ProcessStage::Loaded => "等待启动",
                ProcessStage::Running => "运行中",
                ProcessStage::CompletedInChamber => "完成，等待取回",
            };
            ui.label(format!("{status} · 余 {} 拍", p.ticks_remaining));
            if let Some(id) = p.sample_id {
                self.related(ui, v, Target::Sample(id), now);
            }
        } else if !s.supply_interrupted && !s.service.fault {
            ui.label(super::shell_management::machine_status(s));
        }
        if s.supply_interrupted {
            ui.colored_label(crate::theme::WARN_YELLOW, "供给中断");
        }
        if s.service.fault {
            ui.colored_label(
                crate::theme::WARN_YELLOW,
                if s.service.job.is_some() {
                    "维修中 · 故障尚未解除"
                } else {
                    "设备故障 · 等待维修"
                },
            );
        }
        ui.collapsing("设备与操作条件", |ui| {
            ui.label(format!(
                "占地 {} × {} 格",
                s.footprint_size.width, s.footprint_size.height
            ));
            if let Some(p) = &s.process {
                ui.label(format!("过程标识 {}", p.id));
            }
        });
        if let Some(id) = s.output_sample {
            self.related(ui, v, Target::Sample(id), now);
        }
    }
    pub(super) fn context_panel(
        &mut self,
        ctx: &egui::Context,
        v: &WorldView,
        generation: u64,
        now: f64,
    ) -> bool {
        let Some(mut panel) = self.interaction.panel.take() else {
            return false;
        };
        let mut close = false;
        let mut to_submit = None;
        let size = ctx.screen_rect();
        let pos = egui::pos2(
            panel.anchor.x.min(size.right() - 300.).max(size.left()),
            panel
                .anchor
                .y
                .min(size.bottom() - 280.)
                .max(size.top() + 44.),
        );
        let response = egui::Window::new("地图操作")
            .id("map_context".into())
            .frame(egui::Frame::window(&ctx.style()).inner_margin(10.))
            .title_bar(false)
            .fixed_pos(pos)
            .default_width(255.)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                if let Some(target) = panel.target.clone() {
                    ui.strong(target.name(v).unwrap_or_else(|| "目标已失效".into()));
                    if let Some(actor) = panel.actor.and_then(|id| Target::Worker(id).name(v)) {
                        ui.label(format!("人员动作 · {actor}"));
                    } else {
                        ui.label("人员动作需要单选一名执行者。");
                    }
                    if let (Some(id), Some(pos)) = (panel.actor, target.position(v, true))
                        && v.workers.iter().any(|w| w.id == id && w.pos == pos)
                        && matches!(
                            target,
                            Target::Slot(_) | Target::Sample(_) | Target::Station(_)
                        )
                    {
                        ui.label("人员已在操作位");
                    }
                    egui::ScrollArea::vertical()
                        .max_height(size.height() * 0.42)
                        .show(ui, |ui| {
                            to_submit = self.buttons(ui, v, generation, &panel.drafts);
                        });
                    if !matches!(target, Target::Cell(_)) && ui.button("查看对象详情").clicked()
                    {
                        self.select(Some(target), false, now);
                        close = true;
                    }
                } else {
                    ui.label("此处有多个对象，请选择");
                    self.choose_candidate(ui, v, generation, &mut panel, now, &mut close);
                }
                if ui.small_button("关闭").clicked() {
                    close = true;
                }
            });
        let over = response.is_some_and(|w| {
            ctx.pointer_hover_pos()
                .is_some_and(|p| w.response.rect.contains(p))
        });
        if let Some(d) = to_submit {
            let subject = d.target.clone();
            self.submit_draft(d, generation);
            self.harvest_feedback(Some(subject), v, now);
        } else if !close && (over || !ctx.input(|i| i.pointer.any_pressed())) {
            self.interaction.panel = Some(panel);
        }
        true
    }

    fn choose_candidate(
        &mut self,
        ui: &mut egui::Ui,
        v: &WorldView,
        generation: u64,
        panel: &mut Context,
        now: f64,
        close: &mut bool,
    ) {
        for t in &panel.candidates {
            if let Some(name) = t.name(v)
                && ui.button(name).clicked()
            {
                if panel.selecting {
                    self.select(Some(t.clone()), panel.shift, now);
                    *close = true;
                } else {
                    panel.drafts = options(v, &self.world, generation, panel.actor, t);
                    panel.target = Some(t.clone());
                }
                break;
            }
        }
    }

    pub(super) fn message_bar(&mut self, ctx: &egui::Context, _view: &WorldView) -> bool {
        let now = ctx.input(|i| i.time);
        let text = if self.interaction.moving.is_some() {
            "选择移动目的地 · 左键确认，右键或 Esc 取消"
        } else if let Some((text, created)) = &self.notices.brief
            && now - *created < 6.
        {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                (6. - (now - *created)).clamp(0.01, 6.),
            ));
            text
        } else {
            return false;
        };
        let r = egui::Area::new("action_feedback".into())
            .anchor(Align2::RIGHT_TOP, [-10., 12.])
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(220.);
                    ui.colored_label(Color32::WHITE, text);
                });
            });
        ctx.pointer_hover_pos()
            .is_some_and(|p| r.response.rect.contains(p))
    }
}

fn format_skills_cn(mask: sim_core::SkillMask) -> String {
    use sim_core::SkillMask;
    if mask == SkillMask::ALL {
        return "全能".to_owned();
    }
    let mut parts = Vec::new();
    for (flag, name) in [
        (SkillMask::UPSTREAM, "上游"),
        (SkillMask::PURIFICATION, "纯化"),
        (SkillMask::ANALYTICAL, "分析"),
        (SkillMask::DOCUMENTATION, "文档"),
        (SkillMask::ENGINEERING, "工程"),
    ] {
        if mask.satisfies(flag) {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        "通用".to_owned()
    } else {
        parts.join("/")
    }
}
