use crate::assets::{
    ALL_WORK_CATS, BUILTIN_SCENARIOS, CustomScenarioEntry, PolicyPresetMode, STORYTELLERS,
    StorytellerPresetId, apply_storyteller_preset, build_preview_world_view, build_shift_hours,
    build_standing_policies_for_mode, create_random_worker, delete_custom_scenario,
    group_orders_into_batches, incident_summary_zh, load_custom_scenarios,
    materialize_order_batches, pick_open_json_file, pick_save_json_file, priority_label_zh,
    random_researcher_name, save_custom_scenario,
};
use crate::canvas::{draw_minimap_preview, draw_worker_portrait};
use crate::theme::{
    AMBER, AMBER_BRIGHT, AMBER_DARK_BG, DANGER_RED, DANGER_RED_BG, INFO_BLUE, OK_GREEN,
    OK_GREEN_BG, SLATE_BORDER, SLATE_INPUT, TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW, WARN_YELLOW_BG,
    danger_button, primary_button, rw_card_frame, rw_chip, rw_window_frame, seg_button,
};
use eframe::egui::{self, Align2, Color32, Rounding, Stroke, Vec2};
use sim_core::ids::{MaterialId, StationId};
use sim_core::jobs::OrderPriority;
use sim_core::policy::{ScenarioValidationReport, ScheduledIncidentDef};
use sim_core::scenario::{
    DayCycleConfig, InitialOrderDef, MaterialInitDef, Scenario, StageDef, StationKind,
    TimeAssignment, WorkCategory,
};
use sim_core::view::WorldView;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WizardPage {
    Scenario,
    Storyteller,
    Pawns,
}

pub enum WizardAction {
    None,
    Close,
    Launch(Scenario, bool),
    EnterBlueprint(Scenario, Option<usize>),
    Notify(String, bool),
}

const SOP_STATIONS: &[StationKind] = &[
    StationKind::BufferPrep,
    StationKind::Prep,
    StationKind::Centrifuge,
    StationKind::Chromatography,
    StationKind::Tff,
    StationKind::Analytics,
    StationKind::Archive,
];

const SCHEDULE_CYCLE: &[(TimeAssignment, &str, &str)] = &[
    (TimeAssignment::Work, "工", "工作"),
    (TimeAssignment::Joy, "休", "休息"),
    (TimeAssignment::Sleep, "睡", "睡眠"),
    (TimeAssignment::Anything, "由", "自由"),
];

pub struct SetupWizardState {
    pub open: bool,
    pub page: WizardPage,
    pub edit_mode: bool,
    pub add_part_menu_open: bool,
    pub draft: Option<Scenario>,
    pub preview_view: Option<WorldView>,
    pub report: ScenarioValidationReport,
    pub active_source_id: String,
    pub custom_scenarios: Vec<CustomScenarioEntry>,
    pub selected_stage_idx: usize,
    pub selected_worker_idx: usize,
    pub active_schedule_brush: TimeAssignment,
    pub selected_storyteller: StorytellerPresetId,
    pub start_in_god_mode: bool,
}

impl Default for SetupWizardState {
    fn default() -> Self {
        Self {
            open: false,
            page: WizardPage::Scenario,
            edit_mode: false,
            add_part_menu_open: false,
            draft: None,
            preview_view: None,
            report: ScenarioValidationReport {
                valid: true,
                scenario_hash: None,
                diagnostics: Vec::new(),
            },
            active_source_id: "pd_campus_v3".to_string(),
            custom_scenarios: Vec::new(),
            selected_stage_idx: 0,
            selected_worker_idx: 0,
            active_schedule_brush: TimeAssignment::Work,
            selected_storyteller: StorytellerPresetId::LinMo,
            start_in_god_mode: false,
        }
    }
}

impl SetupWizardState {
    pub fn open_with(&mut self, sc: Scenario, page: WizardPage) {
        self.active_source_id = sc.scenario_id.clone();
        self.selected_storyteller = if !sc.scheduled_incidents.is_empty() {
            if sc.procurement_lead_time_ms.unwrap_or(0) > 0 {
                StorytellerPresetId::ZhouLan
            } else {
                StorytellerPresetId::ChenGong
            }
        } else {
            StorytellerPresetId::LinMo
        };
        self.start_in_god_mode = false;
        self.draft = Some(sc);
        self.custom_scenarios = load_custom_scenarios();
        self.page = page;
        self.edit_mode = false;
        self.add_part_menu_open = false;
        self.selected_stage_idx = 0;
        self.selected_worker_idx = 0;
        self.open = true;
        self.recompute();
    }

    pub fn return_from_blueprint(&mut self, updated: Scenario, return_to_pawns: bool) {
        self.draft = Some(updated);
        self.open = true;
        self.edit_mode = true;
        if return_to_pawns {
            self.page = WizardPage::Pawns;
        } else {
            self.page = WizardPage::Scenario;
        }
        self.recompute();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.add_part_menu_open = false;
    }

    pub fn recompute(&mut self) {
        if let Some(d) = &self.draft {
            self.report = d.validate_report();
            self.preview_view = Some(build_preview_world_view(d));
        }
    }

    pub fn draw(&mut self, ctx: &egui::Context) -> WizardAction {
        if !self.open {
            return WizardAction::Close;
        }
        let Some(mut d) = self.draft.clone() else {
            return WizardAction::Close;
        };

        let mut action = WizardAction::None;
        let mut need_recompute = false;

        // Dim backdrop
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("wizard_backdrop"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    0.0,
                    Color32::from_rgba_unmultiplied(6, 9, 13, 210),
                );
            });

        let win_w = (screen.width() - 48.0).clamp(900.0, 1180.0);
        let win_h = (screen.height() - 48.0).clamp(620.0, 780.0);

        egui::Window::new("wizard_page_window")
            .id(egui::Id::new("wizard_page_window"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(egui::vec2(win_w, win_h))
            .frame(rw_window_frame())
            .show(ctx, |ui| {
                let title = match self.page {
                    WizardPage::Scenario => "新实验立项 · 第一步：选择与定制实验剧本",
                    WizardPage::Storyteller => "新实验立项 · 第二步：运行规程与外部干扰",
                    WizardPage::Pawns => "新实验立项 · 第三步：遴选初始科研团队",
                };

                // Custom Titlebar with step breadcrumbs + close
                let (bar_rect, _) =
                    ui.allocate_exact_size(egui::vec2(win_w, 30.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, 0.0, crate::theme::SLATE_HEADER);
                ui.painter().line_segment(
                    [
                        egui::pos2(bar_rect.left(), bar_rect.bottom()),
                        egui::pos2(bar_rect.right(), bar_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, SLATE_BORDER),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(bar_rect.shrink2(egui::vec2(10.0, 3.0))),
                    |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.label(egui::RichText::new(title).strong().color(AMBER_BRIGHT));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("×").clicked() {
                                        action = WizardAction::Close;
                                    }
                                    if seg_button(ui, "3. 科研团队", self.page == WizardPage::Pawns)
                                        .clicked()
                                    {
                                        self.page = WizardPage::Pawns;
                                    }
                                    if seg_button(
                                        ui,
                                        "2. 运行规程",
                                        self.page == WizardPage::Storyteller,
                                    )
                                    .clicked()
                                    {
                                        self.page = WizardPage::Storyteller;
                                    }
                                    if seg_button(
                                        ui,
                                        "1. 剧本设定",
                                        self.page == WizardPage::Scenario,
                                    )
                                    .clicked()
                                    {
                                        self.page = WizardPage::Scenario;
                                    }
                                },
                            );
                        });
                    },
                );

                let body_h = win_h - 30.0 - 46.0 - 8.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(win_w, body_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                let inner_h = body_h - 20.0;
                                match self.page {
                                    WizardPage::Scenario => {
                                        self.draw_page_scenario(
                                            ui,
                                            &mut d,
                                            inner_h,
                                            &mut action,
                                            &mut need_recompute,
                                        );
                                    }
                                    WizardPage::Storyteller => {
                                        self.draw_page_storyteller(
                                            ui,
                                            &mut d,
                                            inner_h,
                                            &mut need_recompute,
                                        );
                                    }
                                    WizardPage::Pawns => {
                                        self.draw_page_pawns(
                                            ui,
                                            &mut d,
                                            inner_h,
                                            &mut action,
                                            &mut need_recompute,
                                        );
                                    }
                                }
                            });
                    },
                );

                // Bottom RimWorld DoBottomButtons footer
                let foot_rect = egui::Rect::from_min_size(
                    egui::pos2(bar_rect.left(), bar_rect.top() + win_h - 46.0),
                    egui::vec2(win_w, 46.0),
                );
                ui.painter()
                    .rect_filled(foot_rect, 0.0, Color32::from_rgb(18, 23, 29));
                ui.painter().line_segment(
                    [
                        egui::pos2(foot_rect.left(), foot_rect.top()),
                        egui::pos2(foot_rect.right(), foot_rect.top()),
                    ],
                    Stroke::new(1.0_f32, SLATE_BORDER),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new().max_rect(foot_rect.shrink2(egui::vec2(12.0, 8.0))),
                    |ui| {
                        ui.horizontal(|ui| {
                            if self.page == WizardPage::Scenario {
                                if ui.button("返回实验室").clicked() {
                                    action = WizardAction::Close;
                                }
                            } else if ui.button("上一步").clicked() {
                                self.page = if self.page == WizardPage::Pawns {
                                    WizardPage::Storyteller
                                } else {
                                    WizardPage::Scenario
                                };
                            }

                            ui.add_space(16.0);
                            if self.report.valid {
                                rw_chip(ui, "剧本校验通过", OK_GREEN, OK_GREEN_BG, OK_GREEN);
                            } else {
                                rw_chip(
                                    ui,
                                    &format!("待修正 {} 处问题", self.report.diagnostics.len()),
                                    DANGER_RED,
                                    DANGER_RED_BG,
                                    DANGER_RED,
                                );
                            }

                            if ui.button("导入剧本文件").clicked()
                                && let Some(path) = pick_open_json_file()
                            {
                                match std::fs::read_to_string(&path)
                                    .map_err(|e| e.to_string())
                                    .and_then(|s| {
                                        serde_json::from_str::<Scenario>(&s)
                                            .map_err(|e| e.to_string())
                                    }) {
                                    Ok(loaded) => {
                                        self.active_source_id = loaded.scenario_id.clone();
                                        let title = loaded.name_zh.clone();
                                        d = loaded;
                                        need_recompute = true;
                                        action = WizardAction::Notify(
                                            format!("已导入剧本文件「{title}」"),
                                            false,
                                        );
                                    }
                                    Err(err) => {
                                        action =
                                            WizardAction::Notify(format!("导入失败：{err}"), true);
                                    }
                                }
                            }
                            if ui.button("导出剧本文件").clicked()
                                && let Some(path) =
                                    pick_save_json_file(&format!("{}.scenario.json", d.scenario_id))
                            {
                                match serde_json::to_string_pretty(&d)
                                    .map_err(|e| e.to_string())
                                    .and_then(|s| {
                                        std::fs::write(&path, s).map_err(|e| e.to_string())
                                    }) {
                                    Ok(()) => {
                                        action = WizardAction::Notify(
                                            format!("已导出剧本至 {}", path.display()),
                                            false,
                                        );
                                    }
                                    Err(err) => {
                                        action =
                                            WizardAction::Notify(format!("导出失败：{err}"), true);
                                    }
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.page == WizardPage::Pawns {
                                        ui.add_enabled_ui(self.report.valid, |ui| {
                                            if primary_button(ui, "开始实验").clicked() {
                                                action = WizardAction::Launch(
                                                    d.clone(),
                                                    self.start_in_god_mode,
                                                );
                                            }
                                        });
                                    } else {
                                        if primary_button(ui, "下一步").clicked() {
                                            self.page = if self.page == WizardPage::Scenario {
                                                WizardPage::Storyteller
                                            } else {
                                                WizardPage::Pawns
                                            };
                                        }
                                        ui.add_enabled_ui(self.report.valid, |ui| {
                                            if ui.button("直接开局").clicked() {
                                                action = WizardAction::Launch(
                                                    d.clone(),
                                                    self.start_in_god_mode,
                                                );
                                            }
                                        });
                                    }
                                },
                            );
                        });
                    },
                );
            });

        self.draft = Some(d);
        if need_recompute {
            self.recompute();
        }
        action
    }

    fn draw_page_scenario(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut Scenario,
        avail_h: f32,
        action: &mut WizardAction,
        need_recompute: &mut bool,
    ) {
        let total_w = ui.available_width();
        let left_w = 290.0;
        let right_w = (total_w - left_w - 10.0).max(400.0);

        ui.horizontal_top(|ui| {
            // Left Column: Scenario list + Edit mode + Add part
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_height(avail_h);

                rw_card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 16.0);
                    ui.label(
                        egui::RichText::new(format!("标准内置剧本 ({})", BUILTIN_SCENARIOS.len()))
                            .strong()
                            .color(AMBER_BRIGHT),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("wizard_scen_list_scroll")
                        .max_height((avail_h - 135.0).max(200.0))
                        .show(ui, |ui| {
                            for b in BUILTIN_SCENARIOS {
                                let active = self.active_source_id == b.id;
                                let btn =
                                    egui::Button::new(
                                        egui::RichText::new(format!(
                                            "{}\n{}",
                                            b.title_zh, b.subtitle_zh
                                        ))
                                        .size(11.0)
                                        .color(if active { AMBER_BRIGHT } else { TEXT_PRIMARY }),
                                    )
                                    .min_size(egui::vec2(left_w - 28.0, 36.0))
                                    .fill(if active {
                                        AMBER_DARK_BG
                                    } else {
                                        Color32::from_rgb(20, 25, 31)
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if active { AMBER_BRIGHT } else { SLATE_BORDER },
                                    ));
                                if ui.add(btn).clicked()
                                    && let Ok(parsed) = serde_json::from_str::<Scenario>(b.json)
                                {
                                    *d = parsed;
                                    self.active_source_id = b.id.to_string();
                                    self.selected_stage_idx = 0;
                                    self.selected_worker_idx = 0;
                                    *need_recompute = true;
                                }
                            }

                            if !self.custom_scenarios.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "本地自建剧本 ({})",
                                        self.custom_scenarios.len()
                                    ))
                                    .strong()
                                    .color(INFO_BLUE),
                                );
                                let customs = self.custom_scenarios.clone();
                                for c in customs {
                                    ui.horizontal(|ui| {
                                        let active = self.active_source_id == c.id;
                                        if seg_button(ui, &c.name_zh, active).clicked()
                                            && let Ok(parsed) =
                                                serde_json::from_str::<Scenario>(&c.json)
                                        {
                                            *d = parsed;
                                            self.active_source_id = c.id.clone();
                                            *need_recompute = true;
                                        }
                                        if ui.button("×").clicked() {
                                            delete_custom_scenario(&c.id);
                                            self.custom_scenarios = load_custom_scenarios();
                                        }
                                    });
                                }
                            }
                        });
                });

                ui.add_space(6.0);
                rw_card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 16.0);
                    if ui
                        .checkbox(&mut self.edit_mode, "编辑模式（修改规则与部件）")
                        .changed()
                    {
                        self.add_part_menu_open = false;
                    }
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(self.edit_mode, |ui| {
                            if primary_button(ui, "+ 添加规则部件").clicked() {
                                self.add_part_menu_open = !self.add_part_menu_open;
                            }
                        });
                        if ui.button("存为本地剧本").clicked() {
                            let mut saved = d.clone();
                            if BUILTIN_SCENARIOS.iter().any(|b| b.id == saved.scenario_id) {
                                saved.scenario_id = format!("{}_custom", saved.scenario_id);
                                if !saved.name_zh.contains("自建") {
                                    saved.name_zh = format!("{}（自建）", saved.name_zh);
                                }
                            }
                            match save_custom_scenario(&saved) {
                                Ok(_) => {
                                    self.active_source_id = saved.scenario_id.clone();
                                    *d = saved;
                                    self.custom_scenarios = load_custom_scenarios();
                                    *need_recompute = true;
                                    *action = WizardAction::Notify(
                                        "已保存至本地自建剧本库。".to_string(),
                                        false,
                                    );
                                }
                                Err(err) => {
                                    *action =
                                        WizardAction::Notify(format!("保存失败：{err}"), true);
                                }
                            }
                        }
                    });

                    if self.add_part_menu_open && self.edit_mode {
                        ui.separator();
                        if ui.button("突发事件：预定设备故障").clicked() {
                            if let Some(st) = d
                                .stations
                                .iter()
                                .find(|s| {
                                    s.kind == StationKind::Chromatography
                                        || s.kind == StationKind::Analytics
                                })
                                .or_else(|| {
                                    d.stations.iter().find(|s| {
                                        s.kind != StationKind::Storage
                                            && s.kind != StationKind::Archive
                                    })
                                })
                            {
                                d.scheduled_incidents.push(
                                    ScheduledIncidentDef::InjectStationFault {
                                        at_ms: sim_core::time::SimTime(180_000),
                                        station_id: st.id.clone(),
                                        auto_repair_after_ms: Some(45_000),
                                        reason_zh: "预定工艺设备故障测试".to_string(),
                                    },
                                );
                                *need_recompute = true;
                            }
                            self.add_part_menu_open = false;
                        }
                        if ui.button("突发事件：临床紧急插单").clicked() {
                            if let Some(rec) = d.recipes.first() {
                                d.scheduled_incidents
                                    .push(ScheduledIncidentDef::ArriveOrder {
                                        at_ms: sim_core::time::SimTime(240_000),
                                        order_code: format!(
                                            "EMG-{}",
                                            d.scheduled_incidents.len() + 1
                                        ),
                                        recipe_id: rec.id.clone(),
                                        priority: OrderPriority::Urgent,
                                    });
                                *need_recompute = true;
                            }
                            self.add_part_menu_open = false;
                        }
                        if ui.button("突发事件：冷链试剂补给").clicked() {
                            if let Some(mat) = d.materials.first() {
                                d.scheduled_incidents
                                    .push(ScheduledIncidentDef::SupplyDelivery {
                                        at_ms: sim_core::time::SimTime(300_000),
                                        material_id: mat.id.clone(),
                                        quantity: 4,
                                    });
                                *need_recompute = true;
                            }
                            self.add_part_menu_open = false;
                        }
                        if ui.button("开局物资：新增耗材品类").clicked() {
                            let idx = d.materials.len() + 1;
                            if let Ok(mid) = MaterialId::new(format!("reagent_{idx}")) {
                                d.materials.push(MaterialInitDef {
                                    id: mid,
                                    name_zh: format!("补充试剂 {idx}"),
                                    unit_zh: "份".to_string(),
                                    initial_stock: 6,
                                });
                                *need_recompute = true;
                            }
                            self.add_part_menu_open = false;
                        }
                        if ui.button("初始任务：新增高优委托").clicked() {
                            if let Some(rec) = d.recipes.first() {
                                d.initial_orders.push(InitialOrderDef {
                                    order_code: format!("ORD-{:03}", d.initial_orders.len() + 1),
                                    recipe_id: rec.id.clone(),
                                    priority: OrderPriority::High,
                                });
                                *need_recompute = true;
                            }
                            self.add_part_menu_open = false;
                        }
                    }
                });
            });

            // Right Column: Narrative header + ScenPart modular cards
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_height(avail_h);

                rw_card_frame().show(ui, |ui| {
                    ui.set_width(right_w - 16.0);
                    if self.edit_mode {
                        ui.horizontal(|ui| {
                            ui.label("剧本标题:");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut d.name_zh)
                                        .desired_width(right_w - 110.0),
                                )
                                .changed()
                            {
                                *need_recompute = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("实验简报:");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut d.description_zh)
                                        .desired_width(right_w - 110.0),
                                )
                                .changed()
                            {
                                *need_recompute = true;
                            }
                        });
                    } else {
                        ui.label(
                            egui::RichText::new(&d.name_zh)
                                .size(16.0)
                                .strong()
                                .color(AMBER_BRIGHT),
                        );
                        ui.label(egui::RichText::new(&d.description_zh).color(TEXT_MUTED));
                    }
                    if !self.report.valid
                        && let Some(err) = self.report.diagnostics.first()
                    {
                        ui.add_space(4.0);
                        rw_chip(
                            ui,
                            &format!("校验提示：{}（{}）", err.message_zh, err.hint_zh),
                            DANGER_RED,
                            DANGER_RED_BG,
                            DANGER_RED,
                        );
                    }
                });

                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("wizard_scenpart_scroll")
                    .max_height((avail_h - 78.0).max(200.0))
                    .show(ui, |ui| {
                        // ScenPart 1: Real LabRenderer Minimap + Blueprint button
                        rw_card_frame().show(ui, |ui| {
                            ui.set_width(right_w - 22.0);
                            ui.horizontal(|ui| {
                                rw_chip(
                                    ui,
                                    "场地底图",
                                    TEXT_PRIMARY,
                                    Color32::from_rgb(33, 40, 49),
                                    SLATE_BORDER,
                                );
                                ui.strong("园区建筑规划与实景设备布局");
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if let Some(pv) = &self.preview_view {
                                    draw_minimap_preview(
                                        ui,
                                        pv,
                                        &self.report.diagnostics,
                                        egui::vec2(296.0, 138.0),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.label(format!(
                                        "园区尺度: {} × {} 格",
                                        d.map.width, d.map.height
                                    ));
                                    ui.label(format!("工艺与设施: {} 台套设备", d.stations.len()));
                                    ui.label(format!(
                                        "开局编组: {} 名人员 · {} 份委托",
                                        d.workers.len(),
                                        d.initial_orders.len()
                                    ));
                                    ui.add_space(10.0);
                                    if primary_button(ui, "进入实景蓝图测绘").clicked() {
                                        *action = WizardAction::EnterBlueprint(d.clone(), None);
                                    }
                                });
                            });
                        });

                        ui.add_space(6.0);

                        // ScenPart 2: Calendar & Schedule
                        rw_card_frame().show(ui, |ui| {
                            ui.set_width(right_w - 22.0);
                            ui.horizontal_wrapped(|ui| {
                                rw_chip(
                                    ui,
                                    "作息制度",
                                    TEXT_PRIMARY,
                                    Color32::from_rgb(33, 40, 49),
                                    SLATE_BORDER,
                                );
                                ui.strong("跨天排班历法与洁净度工效");
                                let has_day = d.day_cycle.is_some();
                                ui.add_enabled_ui(self.edit_mode, |ui| {
                                    if seg_button(
                                        ui,
                                        if has_day {
                                            "启用跨天昼夜与生理需求"
                                        } else {
                                            "连续无休稳态运行"
                                        },
                                        has_day,
                                    )
                                    .clicked()
                                    {
                                        d.day_cycle = if has_day {
                                            None
                                        } else {
                                            Some(DayCycleConfig {
                                                ms_per_game_hour: 60_000,
                                                start_hour: 8,
                                                apply_room_speed_effects: true,
                                            })
                                        };
                                        *need_recompute = true;
                                    }
                                });
                            });
                            if let Some(dc) = d.day_cycle.as_mut() {
                                ui.horizontal(|ui| {
                                    ui.label(format!("开局时刻: {:02}:00", dc.start_hour));
                                    if self.edit_mode {
                                        if ui.button("-1时").clicked() {
                                            dc.start_hour = (dc.start_hour + 23) % 24;
                                            *need_recompute = true;
                                        }
                                        if ui.button("+1时").clicked() {
                                            dc.start_hour = (dc.start_hour + 1) % 24;
                                            *need_recompute = true;
                                        }
                                        for sec in [30u64, 60, 90] {
                                            if seg_button(
                                                ui,
                                                &format!("1游戏时={sec}秒"),
                                                dc.ms_per_game_hour / 1000 == sec,
                                            )
                                            .clicked()
                                            {
                                                dc.ms_per_game_hour = sec * 1000;
                                                *need_recompute = true;
                                            }
                                        }
                                    }
                                });
                            }
                        });

                        ui.add_space(6.0);

                        // ScenPart 3: Workers roster summary
                        rw_card_frame().show(ui, |ui| {
                            ui.set_width(right_w - 22.0);
                            ui.horizontal_wrapped(|ui| {
                                rw_chip(
                                    ui,
                                    "人员编制",
                                    TEXT_PRIMARY,
                                    Color32::from_rgb(33, 40, 49),
                                    SLATE_BORDER,
                                );
                                ui.strong(format!("初始科研团队 ({} 名)", d.workers.len()));
                                for w in &d.workers {
                                    ui.label(
                                        egui::RichText::new(&w.name_zh).color(Color32::LIGHT_BLUE),
                                    );
                                }
                                if self.edit_mode {
                                    ui.add_enabled_ui(d.workers.len() > 1, |ui| {
                                        if ui.button("-1人").clicked() {
                                            d.workers.pop();
                                            *need_recompute = true;
                                        }
                                    });
                                    if ui.button("+1人").clicked() {
                                        let w = create_random_worker(d, 0);
                                        d.workers.push(w);
                                        *need_recompute = true;
                                    }
                                }
                                if ui.button("调配团队成员").clicked() {
                                    self.page = WizardPage::Pawns;
                                }
                            });
                        });

                        ui.add_space(6.0);

                        // ScenPart 4: Initial Materials & Tools
                        rw_card_frame().show(ui, |ui| {
                            ui.set_width(right_w - 22.0);
                            ui.horizontal(|ui| {
                                rw_chip(
                                    ui,
                                    "开局物资",
                                    TEXT_PRIMARY,
                                    Color32::from_rgb(33, 40, 49),
                                    SLATE_BORDER,
                                );
                                ui.strong("库房起始试剂耗材与洗消套件");
                            });
                            let mat_len = d.materials.len();
                            let mut del_mat = None;
                            for (mi, m) in d.materials.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    if self.edit_mode {
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut m.name_zh)
                                                    .desired_width(140.0),
                                            )
                                            .changed()
                                        {
                                            *need_recompute = true;
                                        }
                                    } else {
                                        ui.strong(&m.name_zh);
                                    }
                                    ui.label(format!("{} {}", m.initial_stock, m.unit_zh));
                                    if self.edit_mode {
                                        for delta in [-5i64, -1, 1, 5] {
                                            let lbl = if delta > 0 {
                                                format!("+{delta}")
                                            } else {
                                                format!("{delta}")
                                            };
                                            if ui.button(lbl).clicked() {
                                                m.initial_stock =
                                                    (m.initial_stock as i64 + delta).max(0) as u64;
                                                *need_recompute = true;
                                            }
                                        }
                                        if mat_len > 1 && ui.button("删").clicked() {
                                            del_mat = Some(mi);
                                        }
                                    }
                                });
                            }
                            if let Some(i) = del_mat {
                                d.materials.remove(i);
                                *need_recompute = true;
                            }
                        });

                        ui.add_space(6.0);

                        // ScenPart 5: SOP Stages (in seconds!)
                        if let Some(rec) = d.recipes.first_mut() {
                            rw_card_frame().show(ui, |ui| {
                                ui.set_width(right_w - 22.0);
                                ui.horizontal(|ui| {
                                    rw_chip(
                                        ui,
                                        "工艺规程",
                                        TEXT_PRIMARY,
                                        Color32::from_rgb(33, 40, 49),
                                        SLATE_BORDER,
                                    );
                                    ui.strong(format!(
                                        "{}（共 {} 道工序）",
                                        rec.name_zh,
                                        rec.stages.len()
                                    ));
                                });
                                ui.horizontal_wrapped(|ui| {
                                    for (si, stg) in rec.stages.iter().enumerate() {
                                        let sec_txt = match stg.auto_ms {
                                            Some(a) if a > 0 => format!(
                                                "{}. {} ({}+{}秒)",
                                                si + 1,
                                                stg.name_zh,
                                                (stg.manual_ms + 500) / 1000,
                                                (a + 500) / 1000
                                            ),
                                            _ => format!(
                                                "{}. {} ({}秒)",
                                                si + 1,
                                                stg.name_zh,
                                                (stg.manual_ms + 500) / 1000
                                            ),
                                        };
                                        if seg_button(ui, &sec_txt, si == self.selected_stage_idx)
                                            .clicked()
                                        {
                                            self.selected_stage_idx = si;
                                        }
                                    }
                                    if self.edit_mode && ui.button("+ 新增工序").clicked() {
                                        rec.stages.push(StageDef {
                                            name_zh: format!("扩展工序 {}", rec.stages.len() + 1),
                                            category: WorkCategory::Prep,
                                            station_kind: StationKind::Prep,
                                            manual_ms: 10_000,
                                            auto_ms: Some(15_000),
                                            consumables: BTreeMap::new(),
                                        });
                                        self.selected_stage_idx = rec.stages.len() - 1;
                                        *need_recompute = true;
                                    }
                                });
                                let stg_len = rec.stages.len();
                                let mut remove_selected_stage = false;
                                if self.edit_mode
                                    && let Some(stg) = rec.stages.get_mut(self.selected_stage_idx)
                                {
                                    ui.separator();
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label("工序名称:");
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut stg.name_zh)
                                                    .desired_width(110.0),
                                            )
                                            .changed()
                                        {
                                            *need_recompute = true;
                                        }
                                        ui.label("人工(秒):");
                                        let mut man_s = ((stg.manual_ms + 500) / 1000) as i32;
                                        if ui
                                            .add(egui::DragValue::new(&mut man_s).range(1..=600))
                                            .changed()
                                        {
                                            stg.manual_ms = (man_s.max(1) as u64) * 1000;
                                            *need_recompute = true;
                                        }
                                        ui.label("自转(秒):");
                                        let mut auto_s =
                                            ((stg.auto_ms.unwrap_or(0) + 500) / 1000) as i32;
                                        if ui
                                            .add(egui::DragValue::new(&mut auto_s).range(0..=600))
                                            .changed()
                                        {
                                            stg.auto_ms = if auto_s > 0 {
                                                Some((auto_s as u64) * 1000)
                                            } else {
                                                None
                                            };
                                            *need_recompute = true;
                                        }
                                        if stg_len > 1 && danger_button(ui, "删除此工序").clicked()
                                        {
                                            remove_selected_stage = true;
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        for sk in SOP_STATIONS {
                                            if seg_button(
                                                ui,
                                                sk.label_zh(),
                                                stg.station_kind == *sk,
                                            )
                                            .clicked()
                                            {
                                                stg.station_kind = *sk;
                                                stg.category = match sk {
                                                    StationKind::BufferPrep => {
                                                        WorkCategory::BufferPrep
                                                    }
                                                    StationKind::Prep => WorkCategory::Prep,
                                                    StationKind::Centrifuge => {
                                                        WorkCategory::Centrifuge
                                                    }
                                                    StationKind::Chromatography => {
                                                        WorkCategory::Chromatography
                                                    }
                                                    StationKind::Tff => WorkCategory::Tff,
                                                    StationKind::Analytics => {
                                                        WorkCategory::Analytics
                                                    }
                                                    _ => WorkCategory::Archive,
                                                };
                                                *need_recompute = true;
                                            }
                                        }
                                    });
                                }
                                if remove_selected_stage {
                                    rec.stages.remove(self.selected_stage_idx);
                                    self.selected_stage_idx =
                                        self.selected_stage_idx.saturating_sub(1);
                                    *need_recompute = true;
                                }
                            });
                            ui.add_space(6.0);
                        }

                        // ScenPart 6: Order Batches
                        rw_card_frame().show(ui, |ui| {
                            ui.set_width(right_w - 22.0);
                            ui.horizontal(|ui| {
                                rw_chip(
                                    ui,
                                    "初始任务",
                                    TEXT_PRIMARY,
                                    Color32::from_rgb(33, 40, 49),
                                    SLATE_BORDER,
                                );
                                ui.strong(format!(
                                    "开局待办实验委托（共 {} 份）",
                                    d.initial_orders.len()
                                ));
                            });
                            let mut batches = group_orders_into_batches(&d.initial_orders);
                            let mut changed_orders = false;
                            for b in &mut batches {
                                let rname = d
                                    .recipes
                                    .iter()
                                    .find(|r| r.id == b.recipe_id)
                                    .map(|r| r.name_zh.as_str())
                                    .unwrap_or("标准工艺");
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "{rname} · {} × {} 份",
                                        priority_label_zh(b.priority),
                                        b.count
                                    ));
                                    if self.edit_mode {
                                        for p in [
                                            OrderPriority::Low,
                                            OrderPriority::Normal,
                                            OrderPriority::High,
                                            OrderPriority::Urgent,
                                        ] {
                                            if seg_button(ui, priority_label_zh(p), b.priority == p)
                                                .clicked()
                                            {
                                                b.priority = p;
                                                changed_orders = true;
                                            }
                                        }
                                        if ui.button("-1").clicked() {
                                            b.count = b.count.saturating_sub(1);
                                            changed_orders = true;
                                        }
                                        if ui.button("+1").clicked() {
                                            b.count += 1;
                                            changed_orders = true;
                                        }
                                    }
                                });
                            }
                            if changed_orders {
                                batches.retain(|b| b.count > 0);
                                d.initial_orders = materialize_order_batches(&batches);
                                *need_recompute = true;
                            }
                        });

                        // ScenPart 7..N: Scheduled Incident Cards
                        let mut remove_inc = None;
                        for (ii, inc) in d.scheduled_incidents.iter().enumerate() {
                            ui.add_space(6.0);
                            let summary = incident_summary_zh(inc, d);
                            rw_card_frame().show(ui, |ui| {
                                ui.set_width(right_w - 22.0);
                                ui.horizontal(|ui| {
                                    rw_chip(
                                        ui,
                                        &format!("突发事件 #{}", ii + 1),
                                        WARN_YELLOW,
                                        WARN_YELLOW_BG,
                                        AMBER,
                                    );
                                    ui.strong(&summary);
                                    if self.edit_mode {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button("×").clicked() {
                                                    remove_inc = Some(ii);
                                                }
                                            },
                                        );
                                    }
                                });
                            });
                        }
                        if let Some(idx) = remove_inc {
                            d.scheduled_incidents.remove(idx);
                            *need_recompute = true;
                        }
                    });
            });
        });
    }

    fn draw_page_storyteller(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut Scenario,
        avail_h: f32,
        need_recompute: &mut bool,
    ) {
        let total_w = ui.available_width();
        let left_w = 340.0;
        let right_w = (total_w - left_w - 12.0).max(400.0);

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_height(avail_h);
                for preset in STORYTELLERS {
                    let active = self.selected_storyteller == preset.id;
                    let btn = egui::Button::new(
                        egui::RichText::new(format!("{}\n{}", preset.name_zh, preset.subtitle_zh))
                            .size(12.0)
                            .color(if active { AMBER_BRIGHT } else { TEXT_PRIMARY }),
                    )
                    .min_size(egui::vec2(left_w, 64.0))
                    .fill(if active {
                        AMBER_DARK_BG
                    } else {
                        Color32::from_rgb(22, 28, 35)
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if active { AMBER_BRIGHT } else { SLATE_BORDER },
                    ));
                    if ui.add(btn).clicked() {
                        self.selected_storyteller = preset.id;
                        self.start_in_god_mode = preset.starts_god_mode;
                        apply_storyteller_preset(d, preset.id);
                        *need_recompute = true;
                    }
                    ui.add_space(6.0);
                }
            });

            let preset = STORYTELLERS
                .iter()
                .find(|p| p.id == self.selected_storyteller)
                .unwrap_or(&STORYTELLERS[0]);
            rw_card_frame().show(ui, |ui| {
                ui.set_width(right_w - 16.0);
                ui.set_height(avail_h - 16.0);
                ui.label(
                    egui::RichText::new(preset.name_zh)
                        .size(16.0)
                        .strong()
                        .color(AMBER_BRIGHT),
                );
                ui.label(egui::RichText::new(preset.subtitle_zh).color(TEXT_MUTED));
                ui.add_space(8.0);
                ui.label(preset.summary_zh);
                ui.add_space(14.0);

                ui.label(egui::RichText::new("供应链采购交期").strong().color(AMBER));
                let cur_lead = d.procurement_lead_time_ms.unwrap_or(0) / 1000;
                ui.horizontal(|ui| {
                    for (sec, lbl) in [
                        (0u64, "即时入库"),
                        (15, "冷链 15 秒"),
                        (30, "加急 30 秒"),
                        (60, "常规 60 秒"),
                    ] {
                        if seg_button(ui, lbl, cur_lead == sec).clicked() {
                            d.procurement_lead_time_ms =
                                if sec > 0 { Some(sec * 1000) } else { None };
                            *need_recompute = true;
                        }
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new("开局预置运营策略条例")
                        .strong()
                        .color(AMBER),
                );
                let has_auto = !d.standing_policies.auto_restock.is_empty();
                let has_full = has_auto && !d.standing_policies.backlog_standby.is_empty();
                let cur_mode = if has_full {
                    PolicyPresetMode::FullAuto
                } else if has_auto {
                    PolicyPresetMode::RestockOnly
                } else {
                    PolicyPresetMode::None
                };
                ui.horizontal_wrapped(|ui| {
                    for (mode, lbl) in [
                        (PolicyPresetMode::None, "不预置（手动或外部AI接管）"),
                        (PolicyPresetMode::RestockOnly, "仅开启安全库存自动请购"),
                        (PolicyPresetMode::FullAuto, "全自动防断料 + 积压扩能"),
                    ] {
                        if seg_button(ui, lbl, cur_mode == mode).clicked() {
                            d.standing_policies = build_standing_policies_for_mode(
                                d,
                                mode,
                                d.procurement_lead_time_ms.unwrap_or(0),
                            );
                            *need_recompute = true;
                        }
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(format!(
                        "已挂载开局突发事件 ({})",
                        d.scheduled_incidents.len()
                    ))
                    .strong()
                    .color(AMBER),
                );
                if d.scheduled_incidents.is_empty() {
                    ui.label(
                        egui::RichText::new("无预设突发意外，全流程严格遵循工艺排程。")
                            .color(TEXT_MUTED),
                    );
                } else {
                    for inc in &d.scheduled_incidents {
                        ui.label(format!("• {}", incident_summary_zh(inc, d)));
                    }
                }

                ui.add_space(14.0);
                if self.start_in_god_mode {
                    rw_chip(
                        ui,
                        "开发者沙盒模式 · 开局解锁实地扩建、空投与故障调试",
                        WARN_YELLOW,
                        WARN_YELLOW_BG,
                        AMBER,
                    );
                } else {
                    rw_chip(
                        ui,
                        "标准受控对局 · 公平策略规则与可比交付计时",
                        OK_GREEN,
                        OK_GREEN_BG,
                        OK_GREEN,
                    );
                }
            });
        });
    }

    fn draw_page_pawns(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut Scenario,
        avail_h: f32,
        action: &mut WizardAction,
        need_recompute: &mut bool,
    ) {
        let total_w = ui.available_width();
        let left_w = 240.0;
        let mid_w = 375.0;
        let right_w = (total_w - left_w - mid_w - 20.0).max(260.0);

        let mut used_cats: BTreeSet<WorkCategory> = BTreeSet::from([WorkCategory::Cleaning]);
        for rec in &d.recipes {
            for stg in &rec.stages {
                used_cats.insert(stg.category);
            }
        }
        let sel_idx = self
            .selected_worker_idx
            .min(d.workers.len().saturating_sub(1));

        ui.horizontal_top(|ui| {
            // Column 1: Team roster + Coverage check
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_height(avail_h);

                rw_card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 16.0);
                    ui.horizontal(|ui| {
                        ui.strong(format!("在编团队 ({})", d.workers.len()));
                        if ui.button("重抽全队").clicked() {
                            let n = d.workers.len();
                            d.workers.clear();
                            for i in 0..n {
                                let nw = create_random_worker(d, i);
                                d.workers.push(nw);
                            }
                            self.selected_worker_idx = 0;
                            *need_recompute = true;
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("wizard_pawn_roster_scroll")
                        .max_height((avail_h - 210.0).max(160.0))
                        .show(ui, |ui| {
                            for (wi, w) in d.workers.iter().enumerate() {
                                let active = wi == sel_idx;
                                let shift_lbl = w.shift_label_zh.as_deref().unwrap_or("常规班");
                                let (row_rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(left_w - 26.0, 34.0),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    row_rect,
                                    1.0,
                                    if active {
                                        AMBER_DARK_BG
                                    } else {
                                        Color32::from_rgb(20, 25, 31)
                                    },
                                );
                                ui.painter().rect_stroke(
                                    row_rect,
                                    1.0,
                                    Stroke::new(
                                        1.0_f32,
                                        if active { AMBER_BRIGHT } else { SLATE_BORDER },
                                    ),
                                );
                                let face_rect = egui::Rect::from_min_size(
                                    row_rect.min + egui::vec2(4.0, 4.0),
                                    egui::vec2(26.0, 26.0),
                                );
                                draw_worker_portrait(
                                    ui.painter(),
                                    face_rect,
                                    w.id.as_str(),
                                    &w.name_zh,
                                    w.initially_active,
                                    false,
                                );
                                ui.painter().text(
                                    row_rect.min + egui::vec2(36.0, 5.0),
                                    Align2::LEFT_TOP,
                                    &w.name_zh,
                                    egui::FontId::proportional(12.0),
                                    if active { AMBER_BRIGHT } else { TEXT_PRIMARY },
                                );
                                ui.painter().text(
                                    row_rect.min + egui::vec2(36.0, 19.0),
                                    Align2::LEFT_TOP,
                                    shift_lbl,
                                    egui::FontId::proportional(10.0),
                                    TEXT_MUTED,
                                );
                                if resp.clicked() {
                                    self.selected_worker_idx = wi;
                                }
                                ui.add_space(3.0);
                            }
                        });
                    ui.horizontal(|ui| {
                        if primary_button(ui, "+ 增募人员").clicked() {
                            let nw = create_random_worker(d, 0);
                            d.workers.push(nw);
                            self.selected_worker_idx = d.workers.len() - 1;
                            *need_recompute = true;
                        }
                        ui.add_enabled_ui(d.workers.len() > 1, |ui| {
                            if danger_button(ui, "裁撤").clicked() {
                                d.workers.remove(sel_idx);
                                self.selected_worker_idx = sel_idx.saturating_sub(1);
                                *need_recompute = true;
                            }
                        });
                    });
                });

                ui.add_space(6.0);
                rw_card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 16.0);
                    ui.strong("团队工种覆盖检查");
                    egui::Grid::new("team_cov_grid")
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for (ci, (cat, label)) in ALL_WORK_CATS
                                .iter()
                                .filter(|(c, _)| used_cats.contains(c))
                                .enumerate()
                            {
                                let count = d
                                    .workers
                                    .iter()
                                    .filter(|w| w.preferences.get(cat).copied().unwrap_or(0) > 0)
                                    .count();
                                let col = if count == 0 { DANGER_RED } else { OK_GREEN };
                                ui.horizontal(|ui| {
                                    ui.label(*label);
                                    ui.label(
                                        egui::RichText::new(format!("{count}人"))
                                            .strong()
                                            .color(col),
                                    );
                                });
                                if ci % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            });

            // Column 2: Selected Dossier + 2x12 Schedule Paint Strip
            rw_card_frame().show(ui, |ui| {
                ui.set_width(mid_w - 16.0);
                ui.set_height(avail_h - 16.0);
                let mut enter_blueprint_idx = None;
                if let Some(w) = d.workers.get_mut(sel_idx) {
                    let w_id_clone = w.id.as_str().to_string();
                    let w_name_clone = w.name_zh.clone();
                    let w_active = w.initially_active;
                    ui.horizontal(|ui| {
                        let (face_rect, _) =
                            ui.allocate_exact_size(egui::vec2(58.0, 58.0), egui::Sense::hover());
                        draw_worker_portrait(
                            ui.painter(),
                            face_rect,
                            &w_id_clone,
                            &w_name_clone,
                            w_active,
                            false,
                        );
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut w.name_zh)
                                            .desired_width(130.0),
                                    )
                                    .changed()
                                {
                                    *need_recompute = true;
                                }
                                if ui.button("随机换人").clicked() {
                                    let used: BTreeSet<String> = BTreeSet::new();
                                    w.name_zh = random_researcher_name(&used, sel_idx + 17);
                                    *need_recompute = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "站位: ({}, {})",
                                    w.start_pos.x, w.start_pos.y
                                ));
                                if ui.button("实景地图重选位置").clicked() {
                                    enter_blueprint_idx = Some(sel_idx);
                                }
                            });
                        });
                    });

                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("班次模板").strong().color(AMBER));
                    ui.horizontal_wrapped(|ui| {
                        for (sid, slbl) in [
                            ("early", "早班 (08-17)"),
                            ("mid", "中班 (12-21)"),
                            ("late", "晚班 (16-01)"),
                            ("flex", "机动全时"),
                        ] {
                            let tag = slbl.split(' ').next().unwrap_or("");
                            if seg_button(ui, slbl, w.shift_label_zh.as_deref() == Some(tag))
                                .clicked()
                            {
                                let (lbl, hours) = build_shift_hours(sid);
                                w.shift_label_zh = Some(lbl.to_string());
                                w.initial_schedule = Some(hours);
                                *need_recompute = true;
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("步态移速").strong().color(AMBER));
                    ui.horizontal(|ui| {
                        for (ms, lbl) in [
                            (800u64, "敏捷 (0.8秒/格)"),
                            (1000, "标准 (1.0秒/格)"),
                            (1150, "沉稳 (1.15秒/格)"),
                        ] {
                            if seg_button(ui, lbl, w.walk_ms_per_tile == ms).clicked() {
                                w.walk_ms_per_tile = ms;
                                *need_recompute = true;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("24小时作息涂抹（点击时段格切换）")
                            .strong()
                            .color(AMBER),
                    );
                    ui.horizontal(|ui| {
                        for &(tk, short, lbl) in SCHEDULE_CYCLE {
                            if seg_button(
                                ui,
                                &format!("{lbl} ({short})"),
                                self.active_schedule_brush == tk,
                            )
                            .clicked()
                            {
                                self.active_schedule_brush = tk;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let sched = w
                        .initial_schedule
                        .get_or_insert_with(|| build_shift_hours("early").1);
                    if sched.len() != 24 {
                        *sched = build_shift_hours("early").1;
                    }
                    egui::Grid::new("wizard_sched_2x12")
                        .num_columns(12)
                        .spacing([2.0, 2.0])
                        .show(ui, |ui| {
                            for (h, slot) in sched.iter_mut().enumerate().take(24) {
                                let cur = *slot;
                                let (bg, short) = match cur {
                                    TimeAssignment::Work => (Color32::from_rgb(38, 72, 46), "工"),
                                    TimeAssignment::Joy => (Color32::from_rgb(92, 68, 22), "休"),
                                    TimeAssignment::Sleep => (Color32::from_rgb(34, 46, 68), "睡"),
                                    TimeAssignment::Anything => {
                                        (Color32::from_rgb(48, 56, 64), "由")
                                    }
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(format!("{h:02}{short}"))
                                        .size(9.5)
                                        .color(TEXT_PRIMARY),
                                )
                                .min_size(egui::vec2(26.5, 22.0))
                                .fill(bg)
                                .stroke(Stroke::new(1.0_f32, SLATE_BORDER));
                                if ui.add(btn).clicked() {
                                    *slot = self.active_schedule_brush;
                                    *need_recompute = true;
                                }
                                if h == 11 {
                                    ui.end_row();
                                }
                            }
                        });
                }
                if let Some(idx) = enter_blueprint_idx {
                    *action = WizardAction::EnterBlueprint(d.clone(), Some(idx));
                }
            });

            // Column 3: Skills & Work Priorities (1-4)
            rw_card_frame().show(ui, |ui| {
                ui.set_width(right_w - 16.0);
                ui.set_height(avail_h - 16.0);
                ui.strong("专业分工擅长度与工种优先级 (1 最高 · 点击循环)");
                ui.add_space(6.0);
                if let Some(w) = d.workers.get_mut(sel_idx) {
                    for &(cat, label) in ALL_WORK_CATS {
                        let cur = w.preferences.get(&cat).copied().unwrap_or(0);
                        let (pct, desc, bar_col) = match cur {
                            1 => (0.95, "核心主责", OK_GREEN),
                            2 => (0.75, "熟练协同", INFO_BLUE),
                            3 => (0.52, "常规支援", WARN_YELLOW),
                            4 => (0.32, "应急补位", AMBER),
                            _ => (0.08, "禁止指派", TEXT_MUTED),
                        };
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(66.0, 20.0), |ui| {
                                ui.label(label);
                            });
                            let (bar_rect, _) = ui.allocate_exact_size(
                                egui::vec2((right_w - 140.0).max(80.0), 18.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(bar_rect, 1.0, SLATE_INPUT);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    bar_rect.min,
                                    egui::vec2(bar_rect.width() * pct, bar_rect.height()),
                                ),
                                1.0,
                                bar_col.linear_multiply(0.35),
                            );
                            ui.painter().rect_stroke(
                                bar_rect,
                                1.0,
                                Stroke::new(1.0_f32, SLATE_BORDER),
                            );
                            ui.painter().text(
                                bar_rect.min + egui::vec2(6.0, 2.0),
                                Align2::LEFT_TOP,
                                desc,
                                egui::FontId::proportional(10.5),
                                TEXT_PRIMARY,
                            );

                            let prio_txt = if cur == 0 {
                                "-".to_string()
                            } else {
                                cur.to_string()
                            };
                            let pbtn = egui::Button::new(
                                egui::RichText::new(&prio_txt).strong().color(bar_col),
                            )
                            .min_size(egui::vec2(28.0, 20.0));
                            let resp = ui.add(pbtn);
                            if resp.clicked() {
                                let next = if cur == 0 {
                                    1
                                } else if cur >= 4 {
                                    0
                                } else {
                                    cur + 1
                                };
                                w.preferences.insert(cat, next);
                                *need_recompute = true;
                            } else if resp.secondary_clicked() {
                                let next = if cur == 0 {
                                    4
                                } else {
                                    cur.saturating_sub(1)
                                };
                                w.preferences.insert(cat, next);
                                *need_recompute = true;
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(
                        "提示：数字越小越优先响应调度（1 为最高优先），“-”表示不主动承接。确保左侧「团队工种覆盖检查」无红色缺岗项可避免阻塞。",
                    )
                    .size(11.0)
                    .color(TEXT_MUTED),
                );
            });
        });
    }
}

#[allow(dead_code)]
fn _unused_station_check(_s: &StationId, _r: &Rounding) {}
