use super::{
    SelectedTarget as Target, Session,
    hud::{self, HudAction},
    theme,
};
use eframe::egui::{self, Align2};
use sim_core::{SampleLocation, WorldView};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    People,
    Machines,
    Materials,
    Work,
    Records,
}
impl Section {
    pub(super) fn available(self, view: &WorldView) -> bool {
        self != Self::Work || view.has_workflow
    }
    fn label(self) -> &'static str {
        match self {
            Self::People => "人员",
            Self::Machines => "设备",
            Self::Materials => "物料",
            Self::Work => "工作",
            Self::Records => "现场记录",
        }
    }
}
#[derive(Default)]
pub(super) struct Table {
    pub query: String,
    pub filter: Option<String>,
    pub by_status: bool,
    pub reverse: bool,
}
#[derive(Default)]
pub(super) struct Observation {
    pub open: bool,
    section: Section,
    tables: [Table; 3],
    pub cleanliness: bool,
    pub work_graph: bool,
}

pub(super) struct Row<'a> {
    pub target: Target,
    pub name: &'a str,
    pub status: &'static str,
}
pub(super) fn worker_status(w: &sim_core::WorkerView) -> &'static str {
    if w.recovery.is_some() {
        "等待恢复"
    } else if w.recovering_fatigue {
        "休息中"
    } else if w.moving {
        "移动中"
    } else if w.busy {
        "作业中"
    } else if !w.on_duty {
        "离班"
    } else {
        "空闲"
    }
}
pub(super) fn machine_status(s: &sim_core::StationView) -> &'static str {
    if s.service.fault {
        "故障"
    } else if s.supply_interrupted {
        "供给中断"
    } else if let Some(p) = &s.process {
        match p.stage {
            sim_core::ProcessStage::Loaded => "等待启动",
            sim_core::ProcessStage::Running => "运行中",
            sim_core::ProcessStage::CompletedInChamber => "等待取回",
        }
    } else if s.output_sample.is_some() || !s.output_samples.is_empty() {
        "有待取产出"
    } else if s.is_busy {
        "占用中"
    } else {
        "空闲"
    }
}
pub(super) fn rows(v: &WorldView, section: Section) -> Vec<Row<'_>> {
    match section {
        Section::People => v
            .workers
            .iter()
            .map(|w| Row {
                target: Target::Worker(w.id),
                name: &w.name,
                status: worker_status(w),
            })
            .collect(),
        Section::Machines => v
            .stations
            .iter()
            .map(|s| Row {
                target: Target::Station(s.id),
                name: &s.name,
                status: machine_status(s),
            })
            .collect(),
        Section::Materials => v
            .samples
            .iter()
            .map(|s| {
                let status = if s.thermally_compromised {
                    "已失活"
                } else {
                    match s.location {
                        SampleLocation::StorageSlot { .. } => "在库",
                        SampleLocation::CarriedBy { .. } => "携带中",
                        SampleLocation::InsideStation { .. } => "在设备内",
                        SampleLocation::StationOutput { .. } => "待取回",
                    }
                };
                Row {
                    target: Target::Sample(s.id),
                    name: &s.name,
                    status,
                }
            })
            .chain(v.storage_slots.iter().map(|s| Row {
                target: Target::Slot(s.id),
                name: &s.name,
                status: if s.occupant.is_some() {
                    "储位有样品"
                } else {
                    "空储位"
                },
            }))
            .collect(),
        Section::Work | Section::Records => Vec::new(),
    }
}
impl Row<'_> {
    fn draw_entry(&self, ui: &mut egui::Ui, s: &mut Session, v: &WorldView, now: f64) {
        let chosen = s.selected.as_ref() == Some(&self.target);
        let w = self
            .target
            .worker()
            .and_then(|id| v.workers.iter().find(|w| w.id == id));
        let (area, response) = ui.allocate_exact_size(egui::vec2(118., 26.), egui::Sense::click());
        let p = ui.painter();
        if chosen || response.hovered() {
            p.rect_filled(
                area,
                1.,
                if chosen {
                    theme::AMBER_DARK_BG
                } else {
                    theme::SLATE_HEADER
                },
            );
        }
        let mut text_area = area.shrink(2.);
        if let Some(w) = w {
            let face = egui::Rect::from_min_size(area.min, egui::Vec2::splat(25.));
            s.portraits.draw(p, face, w);
            text_area.min.x += 30.;
        }
        let color = if chosen {
            theme::AMBER_BRIGHT
        } else {
            theme::TEXT_PRIMARY
        };
        p.with_clip_rect(text_area.intersect(p.clip_rect())).text(
            text_area.left_center(),
            Align2::LEFT_CENTER,
            self.name,
            egui::FontId::proportional(13.),
            color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                chosen,
                self.name,
            )
        });
        if response.on_hover_text(self.name).clicked() {
            s.select(Some(self.target.clone()), false, now);
        }
        ui.add_sized([74., 24.], egui::Label::new(self.status));
        let detail = self.detail(v);
        let r = ui
            .add_sized([92., 24.], egui::Label::new(&detail).truncate())
            .on_hover_text(detail)
            .rect;
        if let Some(w) = w.filter(|w| w.has_ergonomics) {
            let base = r.left_bottom();
            let length = egui::Vec2::X * r.width();
            ui.painter()
                .line_segment([base, base + length], (2., theme::SLATE_BORDER));
            ui.painter().line_segment(
                [
                    base,
                    base + length * (w.fatigue_permille as f32 / 1000.).clamp(0., 1.),
                ],
                (2., theme::AMBER),
            );
        }
    }

    fn detail(&self, v: &WorldView) -> String {
        let pos = self.target.position(v, false);
        let detail = match self.target {
            Target::Worker(id) => v
                .workers
                .iter()
                .find(|w| w.id == id && w.has_ergonomics)
                .map(|w| format!("({}, {}) · {}‰", w.pos.x, w.pos.y, w.fatigue_permille)),
            Target::Station(id) => v.stations.iter().find(|s| s.id == id).map(|s| {
                s.process.as_ref().map_or_else(
                    || format!("({}, {})", s.interaction_pos.x, s.interaction_pos.y),
                    |p| format!("余 {} 拍", p.ticks_remaining),
                )
            }),
            Target::Sample(id) => v
                .samples
                .iter()
                .find(|s| s.id == id)
                .and_then(|s| Target::from_location(s.location).name(v)),
            _ => None,
        };
        detail
            .or_else(|| pos.map(|p| format!("({}, {})", p.x, p.y)))
            .unwrap_or_else(|| "未知".into())
    }
}

impl Table {
    pub(super) fn apply(&self, rows: &mut Vec<Row<'_>>) {
        let query = self.query.trim().to_lowercase();
        rows.retain(|r| {
            self.filter.as_ref().is_none_or(|f| f == r.status)
                && (query.is_empty() || r.name.to_lowercase().contains(&query))
        });
        rows.sort_by(|a, b| {
            let first = if self.by_status {
                a.status.cmp(b.status)
            } else {
                std::cmp::Ordering::Equal
            };
            let order = first.then_with(|| a.name.cmp(b.name));
            if self.reverse { order.reverse() } else { order }
        });
    }
}
impl Observation {
    pub(super) fn tools(
        &mut self,
        ctx: &egui::Context,
        s: &mut Session,
        v: &WorldView,
    ) -> (bool, bool, bool) {
        if std::mem::take(&mut s.notices.history_requested) {
            self.section = Section::Records;
            self.open = true;
            s.notices.tab = super::shell_notices::RecordTab::History;
            s.notices.current_only = true;
            s.notices.filter = super::shell_notices::RecordType::All;
        }
        let mut menu = false;
        let mut fit = false;
        let sections = [
            Section::People,
            Section::Machines,
            Section::Materials,
            Section::Work,
            Section::Records,
        ];
        let count = sections.iter().filter(|t| t.available(v)).count() + 6;
        let bar = egui::TopBottomPanel::bottom("world_bar")
            .exact_height(35.)
            .frame(egui::Frame::none().fill(theme::SLATE_INPUT))
            .show(ctx, |ui| {
                if s.interaction.panel.is_some() {
                    ui.disable();
                }
                ui.spacing_mut().item_spacing.x = 1.;
                let width = ((ui.available_width() + 1.) / count as f32 - 1.)
                    .floor()
                    .max(70.);
                egui::ScrollArea::horizontal()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let button = |ui: &mut egui::Ui, label: &str, active: bool| {
                                let fill = if active {
                                    theme::AMBER_DARK_BG
                                } else {
                                    theme::SLATE_HEADER
                                };
                                let text = egui::RichText::new(label).size(14.).color(if active {
                                    theme::AMBER_BRIGHT
                                } else {
                                    theme::TEXT_PRIMARY
                                });
                                let response = ui.add_sized(
                                    [width, 35.],
                                    egui::Button::new(text).fill(fill).rounding(0.),
                                );
                                if active || response.hovered() {
                                    ui.painter().line_segment(
                                        [response.rect.left_top(), response.rect.right_top()],
                                        (3., theme::AMBER_BRIGHT),
                                    );
                                }
                                response.clicked()
                            };
                            for t in sections {
                                let active = self.open && self.section == t;
                                if t.available(v) && button(ui, t.label(), active) {
                                    self.section = t;
                                    self.open = !active;
                                    s.interaction.clear();
                                }
                            }
                            let alarms = s.notices.active.len();
                            if button(ui, &format!("告警  {alarms}"), alarms > 0) {
                                self.section = Section::Records;
                                self.open = true;
                                s.notices.tab = super::shell_notices::RecordTab::Alerts;
                                s.interaction.clear();
                            }
                            if button(ui, "洁净度", self.cleanliness) {
                                self.cleanliness = !self.cleanliness;
                                s.interaction.clear();
                            }
                            if button(ui, "诊断标注", s.camera.diagnostics) {
                                s.camera.diagnostics = !s.camera.diagnostics;
                            }
                            if button(ui, "平移 [H]", s.camera.pan_tool) {
                                s.interaction.moving = None;
                                s.camera.pan_tool = !s.camera.pan_tool;
                            }
                            fit = button(ui, "适应全图", false);
                            menu = button(ui, "会话菜单", false);
                        });
                    });
            });
        (hover(ctx, bar.response.rect), menu, fit)
    }

    pub(super) fn window(
        &mut self,
        ctx: &egui::Context,
        s: &mut Session,
        v: &WorldView,
        now: f64,
        actions: &mut Vec<HudAction>,
    ) -> bool {
        if !self.open {
            return false;
        }
        if self.section == Section::Work && !v.has_workflow {
            self.section = Section::People;
        }
        let mut open = true;
        let bottom = if s.selected.is_some() { 211. } else { 36. };
        let area = egui::Window::new(self.section.label())
            .id("world_management".into())
            .open(&mut open)
            .anchor(Align2::LEFT_BOTTOM, [0., -bottom])
            .frame(egui::Frame::window(&ctx.style()).inner_margin(10.))
            .default_width(480.)
            .max_width((ctx.screen_rect().width() * 0.58).max(220.))
            .max_height((ctx.screen_rect().height() - bottom - 145.).max(180.))
            .vscroll(true)
            .resizable(false)
            .collapsible(false)
            .enabled(s.interaction.panel.is_none())
            .show(ctx, |ui| {
                if self.section == Section::Records {
                    s.records(ui, v, now);
                } else if self.section == Section::Work && v.has_workflow {
                    hud::management_work(
                        ui,
                        v,
                        s.selected.as_ref(),
                        &mut s.tasks_ui,
                        &mut self.work_graph,
                        actions,
                    );
                } else {
                    self.table(ui, s, v, now);
                }
            });
        self.open = open;
        area.is_some_and(|w| hover(ctx, w.response.rect))
    }
    fn table(&mut self, ui: &mut egui::Ui, s: &mut Session, v: &WorldView, now: f64) {
        let table = &mut self.tables[self.section as usize];
        let mut entries = rows(v, self.section);
        let statuses: std::collections::BTreeSet<_> = entries.iter().map(|r| r.status).collect();
        ui.push_id(self.section as usize, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut table.query)
                    .hint_text("搜索名称")
                    .desired_width(ui.available_width()),
            );
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("filter")
                    .selected_text(table.filter.as_deref().unwrap_or("全部状态"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut table.filter, None, "全部状态");
                        for status in statuses {
                            ui.selectable_value(&mut table.filter, Some(status.into()), status);
                        }
                    });
                ui.selectable_value(&mut table.by_status, false, "按名称");
                ui.selectable_value(&mut table.by_status, true, "按状态");
                if ui
                    .button(if table.reverse {
                        "降序 ↓"
                    } else {
                        "升序 ↑"
                    })
                    .clicked()
                {
                    table.reverse = !table.reverse;
                }
            });
            let total = entries.len();
            table.apply(&mut entries);
            ui.label(format!("{} / {} 项", entries.len(), total));
            if entries.is_empty() {
                ui.label("没有符合条件的对象");
                return;
            }
            ui.horizontal(|ui| {
                ui.add_sized([118., 18.], egui::Label::new("名称"));
                ui.add_sized([74., 18.], egui::Label::new("状态"));
                ui.label(match self.section {
                    Section::People => "位置 / 疲劳",
                    Section::Machines => "进度 / 操作位",
                    _ => "位置",
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("entity_rows")
                .max_height((ui.ctx().screen_rect().height() * 0.48).max(100.))
                .show_rows(ui, 26., entries.len(), |ui, range| {
                    for row in &entries[range] {
                        ui.push_id(&row.target, |ui| {
                            ui.horizontal(|ui| {
                                row.draw_entry(ui, s, v, now);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("定位").clicked()
                                            && let Some(pos) = row.target.position(v, false)
                                        {
                                            s.select(Some(row.target.clone()), false, now);
                                            s.camera.focus_grid_pos(pos, v.room);
                                        }
                                    },
                                );
                            })
                        });
                    }
                });
        });
    }
    pub(super) fn legend(
        &self,
        ctx: &egui::Context,
        s: &Session,
        v: &WorldView,
        viewport: egui::Rect,
        over_panel: bool,
    ) -> bool {
        if !self.cleanliness {
            return false;
        }
        let a = egui::Area::new("cleanliness_legend".into())
            .anchor(Align2::RIGHT_TOP, [-8., 114.])
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.strong("房间洁净度 · 0–1000‰");
                    ui.horizontal(|ui| {
                        ui.colored_label(theme::OK_GREEN, "达标");
                        ui.colored_label(theme::WARN_YELLOW, "低于阈值");
                        ui.label("无房间或未测绘：未知");
                    });
                    let cell = ctx
                        .pointer_hover_pos()
                        .filter(|p| {
                            !over_panel
                                && viewport.contains(*p)
                                && ctx
                                    .layer_id_at(*p)
                                    .is_none_or(|l| l.order == egui::Order::Background)
                        })
                        .and_then(|p| s.camera.projection_in(viewport, v.room).screen_to_grid(p));
                    if let Some(cell) = cell {
                        if let Some(r) = v.room_at(cell)
                            && let Some((value, minimum, _)) =
                                crate::art::cleanliness::reading(Some(r))
                        {
                            ui.label(format!("{} · {}‰ / 阈值 {}‰", r.name, value, minimum));
                        } else {
                            ui.label("该格无房间数据");
                        }
                    }
                });
            });
        hover(ctx, a.response.rect)
    }
}
fn hover(ctx: &egui::Context, rect: egui::Rect) -> bool {
    ctx.pointer_hover_pos().is_some_and(|p| rect.contains(p))
}
