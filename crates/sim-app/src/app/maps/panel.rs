use super::{FIVE_SUITE, MapAction, MapEditor, Tool, document, layout, storage};
use crate::art::zone_accent;
use crate::theme::AUTO_CYAN;
use eframe::egui::{self, Color32, RichText};
use sim_core::EquipmentArchetype as Eq;

const PILOT_TOUR: &str =
    "https://my.matterport.com/show/?m=BSzwUd8ToAs&sm=2&sr=-1.73,-.56,-1.86&sp=-22.47,57.42,-11.37";

const CATALOG: &[Eq] = &[
    Eq::Bioreactor,
    Eq::PilotBioreactor,
    Eq::DiskStackCentrifuge,
    Eq::ChromatographyColumn,
    Eq::MixingVessel,
    Eq::MobileVessel,
    Eq::TrayRack,
    Eq::PartsBinRack,
    Eq::GlasswareRack,
    Eq::SupplyRack,
    Eq::DisposableCentrifuge,
    Eq::MobileVesselCabinet,
    Eq::AnalyticalBench,
    Eq::SinkBench,
    Eq::Incubator,
    Eq::BiosafetyCabinet,
    Eq::Centrifuge,
    Eq::ChromatographySkid,
    Eq::FiltrationSkid,
    Eq::MixerBench,
    Eq::Balance,
    Eq::PartsWasher,
    Eq::SteamSterilizer,
    Eq::QcAnalyzer,
    Eq::DiagnosticBench,
    Eq::ReportDesk,
];

impl MapEditor {
    pub(super) fn header(&mut self, ctx: &egui::Context, has_session: bool) -> MapAction {
        let mut action = MapAction::Stay;
        egui::TopBottomPanel::top("layout_header").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("布局编辑器");
                ui.separator();
                ui.label(&self.plan.title);
                if matches!(
                    self.plan.id.as_str(),
                    "nibrt_pilot_plant" | "nibrt_pilot_plant_study"
                ) {
                    ui.hyperlink_to("打开整厂 360° 实景", PILOT_TOUR);
                }
                if ui.button("打开布局").clicked() {
                    self.cancel_tool();
                    self.choosing_layout = true;
                    self.message(Ok(""));
                }
                if self.is_dirty() {
                    ui.colored_label(Color32::LIGHT_YELLOW, "未保存");
                }
                ui.separator();
                if ui.button("保存布局").clicked() {
                    let result = self.save_with(storage::save);
                    self.message(result.map(|_| "已保存，下次打开地图时载入"));
                }
                if ui.button("导入 / 导出").clicked() {
                    self.message(Ok(""));
                    self.transfer =
                        Some(document::encode(&self.plan).expect("serializable layout"));
                }
                if ui.button("用此布局新建世界").clicked() {
                    action = MapAction::Run;
                }
                if ui
                    .button(if has_session {
                        "返回原运行"
                    } else {
                        "返回主菜单"
                    })
                    .clicked()
                {
                    action = self.request_back();
                }
            });
            ui.add_space(4.0);
        });
        action
    }

    pub(super) fn layout_picker(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("打开布局")
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 64.).clamp(180., 350.));
                let mut choice = None;
                if crate::app::shell::menu_button(ui, "已保存的布局") {
                    choice = Some((
                        storage::load()
                            .and_then(|raw| raw.ok_or_else(|| "尚无已保存的布局".to_owned()))
                            .and_then(|raw| document::decode(&raw)),
                        true,
                    ));
                }
                if crate::app::shell::menu_button(ui, "NIBRT 整厂平面图") {
                    choice = Some((Ok(super::pilot_plant()), false));
                }
                if crate::app::shell::menu_button(ui, "五区合图（含 G032）") {
                    choice = Some((document::decode(FIVE_SUITE), false));
                }
                if let Some((plan, saved)) = choice {
                    self.request_open(plan, saved);
                    self.choosing_layout = self.error;
                }
                if self.error {
                    ui.colored_label(Color32::LIGHT_RED, &self.status);
                }
                if crate::app::shell::menu_button(ui, "取消") {
                    self.choosing_layout = false;
                }
            });
        self.choosing_layout &= open;
    }

    pub(super) fn sidebar(
        &mut self,
        ctx: &egui::Context,
        active: Option<(&sim_core::ScenarioDef, &str)>,
    ) {
        egui::SidePanel::left("layout_tools")
            .resizable(true)
            .default_width(245.0)
            .width_range(180.0..=340.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.heading("平面布局");
                ui.label(format!(
                    "{} × {} 格  ·  {} 个工位  ·  {} 件家具",
                    self.plan.room.width,
                    self.plan.room.height,
                    1 + self.plan.extra_stations.len(),
                    self.plan
                        .room_zones
                        .iter()
                        .map(|z| z.furnishings.len())
                        .sum::<usize>()
                ));
                ui.separator();
                self.tools(ui);
                if !self.status.is_empty() {
                    ui.colored_label(
                        if self.error {
                            Color32::LIGHT_RED
                        } else {
                            AUTO_CYAN
                        },
                        &self.status,
                    );
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("layout_details")
                    .show(ui, |ui| {
                        if self.cell.is_some() {
                            self.inspector(ui);
                            ui.separator();
                        }
                        ui.strong("分区与设备");
                        self.directory(ui);
                        if matches!(
                            self.plan.id.as_str(),
                            "nibrt_pilot_plant" | "nibrt_pilot_plant_study"
                        ) {
                            ui.collapsing("对照 NIBRT 实景", |ui| {
                                ui.hyperlink_to("中试厂整体扫描", PILOT_TOUR);
                                for (label, model) in [
                                    ("上游 · 反应器操作面", "WzzdHn8n8t6&ss=17&sr=-.11,.26"),
                                    ("下游 · 窗边柱列", "NnqJpNuaSnS&ss=12&sr=-2.53,-.59"),
                                    ("配制间 · 背墙料架", "neUEQUyszdd&ss=3&sr=-3.05,.52"),
                                    ("清洗间 · 第二视点", "fDN7msbbR8E&ss=11&sr=-2.94,.94"),
                                    ("G032 · 分析台端部", "A6LFrDVYQ3e&ss=1&sr=-.1,.43"),
                                ] {
                                    ui.hyperlink_to(
                                        label,
                                        format!("https://my.matterport.com/show/?m={model}"),
                                    );
                                }
                                ui.weak(
                                "G032 来自独立扫描。可在上方「打开布局」中打开含 G032 的五区合图。",
                            );
                            });
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("全图").on_hover_text("缩放至地图边界").clicked()
                            {
                                self.reset_view();
                            }
                            if let Some((active, world_name)) = active
                                && ui.button("打开当前世界的初始布局").clicked()
                            {
                                let mut layout = active.clone();
                                layout.title = world_name.to_owned();
                                self.request_open(Ok(layout), false);
                            }
                        });
                        ui.weak("滚轮缩放 · 中键拖动或选择平移工具");
                    });
            });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        for (group, tools) in [
            (
                "查看",
                &[(Tool::Inspect, "查看对象"), (Tool::Pan, "平移 [H]")][..],
            ),
            (
                "对象",
                &[
                    (Tool::Furnish, "放家具"),
                    (Tool::Place, "放设备"),
                    (Tool::Move, "移动"),
                ][..],
            ),
            (
                "结构",
                &[
                    (Tool::Wall, "砌墙"),
                    (Tool::Door, "开门"),
                    (Tool::Erase, "移除"),
                ][..],
            ),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.weak(group);
                for &(tool, label) in tools {
                    if ui.selectable_value(&mut self.tool, tool, label).clicked() {
                        self.camera.cancel_drag();
                        self.hint = None;
                        self.message(Ok(""));
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.tool != Tool::Inspect,
                    egui::Button::new("取消工具 [Esc]"),
                )
                .clicked()
            {
                self.cancel_tool();
            }
            if ui
                .add_enabled(!self.history.is_empty(), egui::Button::new("撤销"))
                .clicked()
            {
                self.undo();
            }
        });
        if self.tool == Tool::Place {
            egui::ComboBox::from_id_salt("layout_catalog")
                .selected_text(self.kind.label_cn())
                .show_ui(ui, |ui| {
                    for &kind in CATALOG {
                        ui.selectable_value(&mut self.kind, kind, kind.label_cn());
                    }
                });
        }
        if self.tool == Tool::Furnish {
            egui::ComboBox::from_id_salt("furniture_kind")
                .selected_text(self.furniture_kind.label_cn())
                .show_ui(ui, |ui| {
                    for kind in sim_core::FurnitureKind::ALL {
                        ui.selectable_value(&mut self.furniture_kind, kind, kind.label_cn());
                    }
                });
        }
        ui.weak(match self.tool {
            Tool::Pan => "左键拖动画布平移。",
            Tool::Furnish => "点击地格放置家具。",
            Tool::Inspect => "点击房间或设备查看详情。",
            Tool::Move if self.selected.is_none() && self.furniture_at(self.cell).is_none() => {
                "先点设备或家具，再点新位置。"
            }
            Tool::Move => "点击新位置放下所选设备或家具。",
            Tool::Place => "点击地格放置，操作位在设备下方。",
            Tool::Wall => "点击地格或门放置隔墙。",
            Tool::Door => "点击墙格设置通行门。",
            Tool::Erase => "点击移除设备、家具、墙或门。",
        });
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        if let Some(s) = layout::stations(&self.plan).find(|s| Some(s.id) == self.selected) {
            ui.colored_label(
                AUTO_CYAN,
                format!("{}  ·  {}", s.id, s.archetype.label_cn()),
            );
            ui.label(format!(
                "占地 {} × {} 格  ·  {} 个操作位",
                s.footprint_size.width,
                s.footprint_size.height,
                layout::ports(s).count()
            ));
            if let Some(r) = self.room() {
                ui.label(&r.name);
            }
        } else if let Some(f) = self.furniture_at(self.cell) {
            ui.strong(f.kind.label_cn());
            ui.label(format!("家具占地 {} × {} 格", f.size.width, f.size.height));
            return;
        } else if let Some(r) = self.room() {
            ui.colored_label(
                zone_accent(r.kind),
                format!("{}  ·  {} 格", r.name, r.cells.len()),
            );
        } else if let Some(cell) = self.cell {
            let label = self
                .plan
                .doors
                .iter()
                .find(|d| d.pos == cell)
                .map(|d| d.name.as_str())
                .unwrap_or(if self.plan.obstacles.contains(&cell) {
                    "墙格"
                } else {
                    "地面"
                });
            ui.label(format!("{label}  ({}, {})", cell.x, cell.y));
            return;
        } else {
            return;
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .desired_width(120.0)
                    .char_limit(64),
            );
            if ui.button("改名").clicked() {
                let result = self.rename();
                self.message(result.map(|_| "名称已更新"));
            }
        });
    }

    fn directory(&mut self, ui: &mut egui::Ui) {
        let mut select_room = None;
        let mut select_unit = None;
        let focused = self.room().map(|r| r.id);
        for room in self
            .view
            .rooms
            .iter()
            .filter(|r| r.kind != sim_core::RoomZoneKind::Unmapped)
        {
            let items: Vec<_> = layout::stations(&self.plan)
                .filter(|s| {
                    self.view
                        .room_at(s.footprint_pos)
                        .is_some_and(|r| r.id == room.id)
                })
                .collect();
            ui.horizontal(|ui| {
                ui.colored_label(zone_accent(room.kind), "■");
                if ui
                    .selectable_label(
                        focused == Some(room.id),
                        format!(
                            "{}   {} 台 · {} 件家具",
                            room.name,
                            items.len(),
                            room.furnishings.len()
                        ),
                    )
                    .clicked()
                {
                    select_room = Some(room.id);
                }
            });
            if focused == Some(room.id) {
                ui.indent(room.id.0, |ui| {
                    for s in items {
                        if ui
                            .selectable_label(
                                self.selected == Some(s.id),
                                format!("{}  {}", s.id, s.name),
                            )
                            .clicked()
                        {
                            select_unit = Some(s.footprint_pos);
                        }
                    }
                });
            }
        }
        if let Some(id) = select_room {
            self.select_room(id);
            self.focus_room(id);
        }
        if let Some(p) = select_unit {
            self.select(Some(p));
            self.tool = Tool::Inspect;
        }
    }

    pub(super) fn transfer_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut text) = self.transfer.take() else {
            return;
        };
        let mut open = true;
        let mut import = false;
        egui::Window::new("布局 JSON")
            .open(&mut open)
            .default_width(500.0)
            .show(ctx, |ui| {
                ui.label("复制布局文档导出，或粘贴布局 JSON 导入。");
                egui::ScrollArea::vertical()
                    .max_height(230.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
                ui.horizontal(|ui| {
                    if ui.button("复制全部").clicked() {
                        ctx.copy_text(text.clone());
                    }
                    import = ui.button("校验并导入").clicked();
                });
                if self.error {
                    ui.label(RichText::new(&self.status).color(Color32::LIGHT_RED));
                }
            });
        if import {
            self.request_open(document::decode(&text), false);
            open = self.error;
        }
        if open {
            self.transfer = Some(text);
        }
    }
}
