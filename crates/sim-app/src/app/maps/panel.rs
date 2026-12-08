use super::{FIVE_SUITE, MapAction, MapEditor, Tool, layout, storage};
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
    pub(super) fn header(&mut self, ctx: &egui::Context) -> MapAction {
        let mut action = MapAction::Stay;
        egui::TopBottomPanel::top("layout_header").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("车间地图");
                ui.separator();
                ui.label(&self.plan.title);
                if matches!(
                    self.plan.id.as_str(),
                    "nibrt_pilot_plant" | "nibrt_pilot_plant_study"
                ) {
                    ui.hyperlink_to("打开整厂 360° 实景", PILOT_TOUR);
                }
                ui.menu_button("载入参观图", |ui| {
                    if ui.button("NIBRT 整厂平面图").clicked() {
                        let result = self.replace(super::pilot_plant());
                        if result.is_ok() {
                            self.reset_view();
                        }
                        self.message(result.map(|_| "已载入整厂平面图"));
                        ui.close_menu();
                    }
                    if ui.button("五区合图（含 G032）").clicked() {
                        let result = self.import(FIVE_SUITE);
                        self.message(result.map(|_| "已载入五区合图"));
                        ui.close_menu();
                    }
                });
                if self.dirty {
                    ui.colored_label(Color32::LIGHT_YELLOW, "未保存");
                }
                ui.separator();
                if ui.button("保存布局").clicked() {
                    let result = serde_json::to_string_pretty(&self.plan)
                        .map_err(|e| e.to_string())
                        .and_then(|json| storage::save(&json));
                    if result.is_ok() {
                        self.dirty = false;
                    }
                    self.message(result.map(|_| "已保存，下次打开地图时载入"));
                }
                if ui.button("导入 / 导出").clicked() {
                    self.transfer =
                        Some(serde_json::to_string_pretty(&self.plan).expect("scenario JSON"));
                }
                if ui.button("以此图新开模拟").clicked() {
                    action = MapAction::Run;
                }
                if ui.button("返回现场").clicked() {
                    action = MapAction::Back;
                }
            });
            ui.add_space(4.0);
        });
        action
    }

    pub(super) fn sidebar(&mut self, ctx: &egui::Context, active: &sim_core::ScenarioDef) {
        egui::SidePanel::left("layout_tools")
            .resizable(true)
            .default_width(245.0)
            .width_range(180.0..=340.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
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
                    if self.cell.is_some() {
                        self.inspector(ui);
                        ui.separator();
                    }
                    ui.strong("分区与设备");
                    self.directory(ui);
                    if matches!(self.plan.id.as_str(), "nibrt_pilot_plant" | "nibrt_pilot_plant_study") {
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
                                "G032 来自独立扫描。可在上方「载入参观图」中打开含 G032 的五区合图。",
                            );
                        });
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("全图").on_hover_text("缩放至地图边界").clicked() {
                            self.reset_view();
                        }
                        if ui
                            .button("载入现场底图")
                            .on_hover_text("编辑当前模拟的初始布局，可撤销")
                            .clicked()
                        {
                            let result = self.replace(active.clone());
                            if result.is_ok() {
                                self.reset_view();
                            }
                            self.message(result.map(|_| "已载入现场底图"));
                        }
                    });
                    ui.weak("滚轮缩放 · 拖动画布平移");
                });
            });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (tool, label) in [
                (Tool::Inspect, "查看"),
                (Tool::Furnish, "放家具"),
                (Tool::Move, "移动"),
                (Tool::Place, "放设备"),
                (Tool::Wall, "砌墙"),
                (Tool::Door, "开门"),
                (Tool::Erase, "移除"),
            ] {
                if ui.selectable_value(&mut self.tool, tool, label).clicked() {
                    self.message(Ok(""));
                }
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
        egui::Window::new("地图 JSON")
            .open(&mut open)
            .default_width(500.0)
            .show(ctx, |ui| {
                ui.label("复制场景 JSON 导出，或粘贴地图后导入。");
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
            let result = self.import(&text);
            open = result.is_err();
            self.message(result.map(|_| "地图已导入"));
        }
        if open {
            self.transfer = Some(text);
        }
    }
}
