use super::*;

impl Session {
    pub(super) fn devtools(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        actions: &mut Vec<HudAction>,
    ) -> bool {
        let Some(mut tab) = self.open_drawer else {
            return false;
        };
        let mut open = true;
        let window = egui::Window::new("开发工具")
            .id(egui::Id::new("session_devtools"))
            .open(&mut open)
            .default_pos(ctx.screen_rect().min + egui::vec2(16., 114.))
            .default_width(390.)
            .max_width((ctx.screen_rect().width() - 28.).max(200.))
            .max_height((ctx.screen_rect().height() - 160.).max(140.))
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                if self.interaction.panel.is_some() {
                    ui.disable();
                }
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        (MainDrawer::Dispatch, "场景与干预"),
                        (MainDrawer::Tasks, "任务图"),
                        (MainDrawer::Schedule, "调度"),
                        (MainDrawer::Materials, "物料"),
                        (MainDrawer::Logs, "原始记录"),
                    ] {
                        ui.selectable_value(&mut tab, kind, label);
                    }
                });
                ui.separator();
                match tab {
                    MainDrawer::Dispatch => self.dev_scenarios(ui, view, actions),
                    MainDrawer::Tasks => hud::render_tasks_drawer(
                        ui,
                        view,
                        self.selected.as_ref().and_then(SelectedTarget::portrait),
                        &mut self.tasks_ui,
                        actions,
                    ),
                    MainDrawer::Schedule => hud::render_schedule_drawer(ui, view, actions),
                    MainDrawer::Materials => hud::render_materials_drawer(ui, view, actions),
                    MainDrawer::Logs => self.dev_records(ui, view),
                }
            });
        self.open_drawer = open.then_some(tab);
        window.is_some_and(|w| {
            ctx.pointer_hover_pos()
                .is_some_and(|p| w.response.rect.contains(p))
        })
    }

    fn dev_records(&mut self, ui: &mut egui::Ui, view: &WorldView) {
        ui.label("最近 128 条物理事件");
        ui.add(
            egui::TextEdit::singleline(&mut self.dev_filter)
                .hint_text("按事件、对象编号或拍数筛选"),
        );
        let query = self.dev_filter.to_lowercase();
        let rows: Vec<_> = view
            .physical_events
            .iter()
            .rev()
            .take(128)
            .filter_map(|event| serde_json::to_string(event).ok())
            .filter(|text| text.to_lowercase().contains(&query))
            .collect();
        if ui
            .add_enabled(!rows.is_empty(), egui::Button::new("复制筛选记录"))
            .clicked()
        {
            ui.ctx().copy_text(rows.join("\n"));
        }
        if rows.is_empty() {
            ui.label("没有匹配的物理事件");
        }
        ui.collapsing("查看原始事件", |ui| {
            for row in &rows {
                ui.monospace(row);
            }
        });
        hud::render_logs_drawer(ui, view);
    }

    fn dev_scenarios(&self, ui: &mut egui::Ui, view: &WorldView, actions: &mut Vec<HudAction>) {
        ui.label("回归场景");
        hud::developer_presets(ui, view, self.preset, actions);
        ui.horizontal_wrapped(|ui| {
            if ui.button("新建维修演练").clicked() {
                actions.push(HudAction::MaintenanceFixture);
            }
            if ui.button("重新开始此场景").clicked() {
                actions.push(HudAction::ResetWorld);
            }
            if self.preset.supports_demo()
                && ui
                    .button(if self.demo_script_enabled {
                        "关闭演示脚本"
                    } else {
                        "开启演示脚本"
                    })
                    .clicked()
            {
                actions.push(HudAction::ToggleDemoScript);
            }
        });
        ui.horizontal(|ui| {
            for (amount, action) in [
                ("推进 1 拍", HudAction::StepOne),
                ("推进 5 拍", HudAction::StepFive),
            ] {
                if ui.button(amount).clicked() {
                    actions.push(action);
                }
            }
        });
        ui.separator();
        let Some(SelectedTarget::Station(id)) = self.selected else {
            ui.weak("选择现场设备可查看该设备的干预。");
            return;
        };
        let Some(station) = view.stations.iter().find(|s| s.id == id) else {
            return;
        };
        ui.strong(&station.name);
        let serviceable = std::iter::once(&self.scenario.station)
            .chain(&self.scenario.extra_stations)
            .any(|def| def.id == id && def.equipment.service.is_some());
        if serviceable && ui.button("注入设备故障").clicked() {
            actions.push(HudAction::ApplyIntervention(
                sim_core::WorldIntervention::FaultStation { station_id: id },
            ));
        }
        if ui
            .button(if station.supply_interrupted {
                "恢复设备供给"
            } else {
                "注入设备断供"
            })
            .clicked()
        {
            actions.push(HudAction::ApplyIntervention(
                sim_core::WorldIntervention::SetStationSupply {
                    station_id: id,
                    available: station.supply_interrupted,
                },
            ));
        }
    }
}
