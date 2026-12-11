use super::{
    SelectedTarget, Session,
    shell_notices::{EVENT_LIMIT, Entry, RecordTab, RecordType, Subject},
};
use crate::theme;
use eframe::egui;
use sim_core::WorldView;

impl super::PdLabApp {
    pub(super) fn maintenance_fixture(now: f64) -> Result<Session, String> {
        let preset = super::ScenarioPreset::S21Recovery;
        let scenario = preset.try_load_scenario().map_err(|e| e.to_string())?;
        let station_id = scenario.station.id;
        let mut session = Session::build(preset, scenario, "设备维修演练".into(), now)?;
        let result = session
            .world
            .apply_command(sim_core::Command::ApplyIntervention {
                intervention: sim_core::WorldIntervention::FaultStation { station_id },
            });
        match result {
            sim_core::CommandOutcome::EquipmentUpdated { .. } => Ok(session),
            outcome => Err(Session::command_toast(outcome).0),
        }
    }
}

impl Session {
    pub(super) fn records(&mut self, ui: &mut egui::Ui, v: &WorldView, now: f64) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.notices.tab, RecordTab::Alerts, "当前告警");
            ui.selectable_value(&mut self.notices.tab, RecordTab::Messages, "消息");
            ui.selectable_value(&mut self.notices.tab, RecordTab::History, "历史");
        });
        let target = match self.notices.tab {
            RecordTab::Alerts => self.current_alerts(ui, v),
            RecordTab::Messages => {
                if self.notices.messages.is_empty() {
                    ui.label("本次会话暂无操作消息");
                }
                if !self.notices.messages.is_empty() {
                    ui.label("最近 32 条操作反馈及完工消息");
                }
                let mut target = None;
                egui::ScrollArea::vertical()
                    .id_salt("messages")
                    .max_height(ui.ctx().screen_rect().height() * 0.48)
                    .show(ui, |ui| {
                        for msg in self.notices.messages.iter().rev() {
                            if let Some(s) = entry_line(ui, msg, self.notices.generation, v) {
                                target = Some(s);
                            }
                        }
                    });
                target
            }
            RecordTab::History => self.history(ui, v),
        };
        if let Some(t) = target
            && t.live(self.notices.generation, v)
            && let Some(p) = t.target.position(v, false)
        {
            self.select(Some(t.target), false, now);
            self.camera.focus_grid_pos(p, v.room);
        }
    }
    fn current_alerts(&mut self, ui: &mut egui::Ui, v: &WorldView) -> Option<Subject> {
        if self.notices.active.is_empty() {
            ui.label("当前没有设备故障、断供或房间保护中断");
            return None;
        }
        let mut target = None;
        let generation = self.notices.generation;
        egui::ScrollArea::vertical()
            .id_salt("alert_rows")
            .max_height(ui.ctx().screen_rect().height() * 0.48)
            .show(ui, |ui| {
                for ((kind, id), a) in &mut self.notices.active {
                    ui.push_id((kind.name(), id.0), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let color = if kind.priority() == "严重" {
                                theme::DANGER_RED
                            } else {
                                theme::WARN_YELLOW
                            };
                            ui.colored_label(color, kind.priority());
                            ui.strong(format!("{} · {}", a.subject.name, kind.name()));
                        });
                        ui.label(format!(
                            "{} · 自第 {} 拍观察到 · 最近变化于第 {} 拍",
                            a.detail, a.started, a.changed
                        ));
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    a.subject.live(generation, v),
                                    egui::Button::new("定位"),
                                )
                                .clicked()
                            {
                                target = Some(a.subject.clone());
                            }
                            if a.acknowledged {
                                ui.label("已查看 · 仍在持续");
                            } else if ui.button("确认已查看").clicked() {
                                a.acknowledged = true;
                            }
                        });
                        ui.separator();
                    });
                }
            });
        target
    }
    fn history(&mut self, ui: &mut egui::Ui, v: &WorldView) -> Option<Subject> {
        let n = &mut self.notices;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut n.current_only, "仅所选对象");
            ui.checkbox(&mut n.recent_only, "最近 50 拍");
        });
        ui.horizontal_wrapped(|ui| {
            for (value, text) in [
                (RecordType::All, "全部"),
                (RecordType::Physical, "物理事件"),
                (RecordType::Alerts, "告警变化"),
                (RecordType::Commands, "操作反馈"),
            ] {
                ui.selectable_value(&mut n.filter, value, text);
            }
        });
        ui.label(format!(
            "物理事件最近 {EVENT_LIMIT} 条；会话自第 {} 拍起保留 96 条告警变化和 32 条反馈。",
            n.bound_tick
        ));
        if n.current_only && self.selected.is_none() {
            ui.label("请先选择要查阅的对象");
            return None;
        }
        let filter = n.current_only.then_some(self.selected.as_ref()).flatten();
        let minimum = if n.recent_only {
            v.now_tick.0.saturating_sub(50)
        } else {
            0
        };
        let mut lines = Vec::new();
        if matches!(n.filter, RecordType::All | RecordType::Physical) {
            for e in v
                .physical_events
                .iter()
                .rev()
                .take(EVENT_LIMIT)
                .rev()
                .filter(|e| e.tick.0 >= minimum)
            {
                let (text, targets) = super::shell_event_text::event_text(e, v);
                if filter.is_some_and(|f| !targets.contains(f)) {
                    continue;
                }
                let subject = filter
                    .cloned()
                    .or_else(|| targets.first().cloned())
                    .map(|t| Subject::new(n.generation, t, v));
                lines.push(Entry {
                    kind: RecordType::Physical,
                    tick: e.tick.0,
                    text,
                    subject,
                    count: 1,
                });
            }
        }
        for (category, records) in [
            (RecordType::Alerts, &n.changes),
            (RecordType::Commands, &n.messages),
        ] {
            if n.filter != RecordType::All && n.filter != category {
                continue;
            }
            lines.extend(
                records
                    .iter()
                    .filter(|e| {
                        e.kind == category
                            && e.tick >= minimum
                            && filter
                                .is_none_or(|f| e.subject.as_ref().is_some_and(|s| s.target == *f))
                    })
                    .cloned(),
            );
        }
        lines.sort_by_key(|e| e.tick);
        if lines.is_empty() {
            ui.label("此范围内暂无记录");
        }
        let mut target = None;
        egui::ScrollArea::vertical()
            .id_salt("history")
            .max_height(ui.ctx().screen_rect().height() * 0.43)
            .show(ui, |ui| {
                for line in lines.iter().rev() {
                    if let Some(s) = entry_line(ui, line, n.generation, v) {
                        target = Some(s);
                    }
                }
            });
        target
    }
    pub(super) fn harvest_feedback(
        &mut self,
        target: Option<SelectedTarget>,
        v: &WorldView,
        now: f64,
    ) {
        let text = std::mem::take(&mut self.interaction.feedback);
        if !text.is_empty() {
            let subject = target.map(|t| Subject::new(self.notices.generation, t, v));
            let prefix = format!("第 {} 拍 · ", v.now_tick.0);
            let text = text.strip_prefix(&prefix).unwrap_or(&text).to_owned();
            self.notices
                .message(RecordType::Commands, v.now_tick.0, text, subject, now);
        }
    }
}
fn entry_line(ui: &mut egui::Ui, e: &Entry, generation: u64, v: &WorldView) -> Option<Subject> {
    let mut target = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("第 {} 拍", e.tick));
        ui.label(&e.text);
        if e.count > 1 {
            ui.label(format!("×{}", e.count));
        }
        if let Some(s) = &e.subject {
            if s.live(generation, v) {
                if ui.small_button("定位").on_hover_text(&s.name).clicked() {
                    target = Some(s.clone());
                }
            } else {
                ui.label("对象已离场，无法定位");
            }
        }
    });
    target
}
