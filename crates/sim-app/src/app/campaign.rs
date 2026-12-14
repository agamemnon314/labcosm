//! A single viewer clock drives recorded decisions through the authoritative world.
mod story;
use super::{MapCamera, TasksUiState, VisualStateTracker, egui};
use crate::art;
use egui::{Align2, Color32, FontId, RichText, vec2};
use serde_json::Value;
use sim_operations::campaign::Campaign;
use story::Story;
const INK: Color32 = Color32::from_rgb(12, 22, 32);
const CARD: Color32 = Color32::from_rgb(25, 41, 54);
const MINT: Color32 = Color32::from_rgb(105, 227, 198);
const GOLD: Color32 = Color32::from_rgb(245, 191, 103);
const BLUE: Color32 = Color32::from_rgb(136, 193, 250);
const VIOLET: Color32 = Color32::from_rgb(202, 166, 248);
struct Lane {
    record: Value,
    session: Campaign,
    camera: MapCamera,
    visuals: VisualStateTracker,
    tint: Color32,
}
fn game(record: &Value) -> Result<Campaign, String> {
    Campaign::new(serde_json::from_value(record["config"].clone()).map_err(|e| e.to_string())?)
}
fn name(r: &Value) -> &'static str {
    match r["label"].as_str() {
        Some("A") => "A   默认派工",
        Some("B") => "B   推荐顺序",
        Some("C") => "C   滚动规划",
        Some("D0") => "D   AI 首版",
        Some("D1") => "D   AI 静态开发",
        Some("D2") => "D   AI 旧工具",
        Some("Before") => "改进前   ·   原工具",
        Some("After") => "改进后   ·   AI 新工具",
        Some("Adapted") => "D   AI 试玩改进",
        _ => "未识别",
    }
}
fn reason(code: &Value) -> &str {
    match code.as_str().unwrap_or_default() {
        "dependency" => "等待前置交接",
        "off_shift" => "尚未到岗",
        "station" => "设备不可用",
        "physical" => "等待现场条件",
        "machine" => "自动运行",
        "collection" => "待取回",
        "handling" => "搬运或操作",
        "delivered" => "已归还",
        "queued" => "排队中",
        other => other,
    }
}

fn decision(ui: &mut egui::Ui, row: &Value) {
    ui.strong(format!("第 {} 拍的管理安排", row["tick"]));
    let plan = &row["plan"];
    if plan.is_null() {
        ui.label("本局结束");
        return;
    }
    if let Some(error) = row["reject"].as_str() {
        ui.colored_label(GOLD, format!("整批未执行  ·  {error}"));
        return;
    }
    let list = |key: &str| plan[key].as_array().map_or(&[][..], Vec::as_slice);
    ui.label(format!(
        "新开 {}    调整 {}    取消 {}",
        list("add").len(),
        list("edit").len(),
        list("cancel").len()
    ));
    for item in list("add") {
        ui.group(|ui| {
            ui.colored_label(
                MINT,
                format!(
                    "{}  ·  方案 {}",
                    item["project"].as_str().unwrap(),
                    item["id"].as_str().unwrap()
                ),
            );
            for (i, task) in item["tasks"].as_array().unwrap().iter().enumerate() {
                ui.label(format!(
                    "任务 {i}     人员 {}   →   设备 {}",
                    task["worker"], task["station"]
                ));
            }
        });
    }
    for item in list("edit") {
        ui.label(format!(
            "{} / {}    人员 {}  ·  设备 {}  ·  队位 {}",
            item["id"].as_str().unwrap(),
            item["index"],
            item["worker"],
            item["station"],
            item["position"]
        ));
    }
    for item in list("cancel") {
        ui.colored_label(GOLD, format!("取消 {}", item.as_str().unwrap()));
    }
    ui.collapsing("查看原始命令", |ui| {
        ui.monospace(serde_json::to_string_pretty(plan).unwrap());
    });
}
impl Lane {
    fn seek(&mut self, target: u64) -> Result<(), String> {
        if target < self.session.tick() {
            self.session = game(&self.record)?;
            self.visuals = VisualStateTracker::default();
        }
        while self.session.tick() < target {
            let t = self.session.tick();
            if t.is_multiple_of(20) {
                let row = &self.record["rows"][t as usize / 20];
                if self.session.observe()["cost"] != row["cost"] {
                    return Err(format!("第 {t} 拍与录制成本不一致"));
                }
                self.session.submit(&row["plan"])?;
            }
            self.session.step();
        }
        Ok(())
    }
    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        area: egui::Rect,
        tick: u64,
        now: f64,
        dt: f32,
        detail: bool,
    ) -> bool {
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 6., CARD);
        let row = &self.record["rows"][tick as usize / 20];
        let status = self.session.observe();
        let text = |point, align, label: String, color| {
            painter.text(point, align, label, FontId::proportional(15.), color);
        };
        text(
            area.left_top() + vec2(12., 16.),
            Align2::LEFT_CENTER,
            name(&self.record).into(),
            self.tint,
        );
        text(
            area.right_top() + vec2(-12., 16.),
            Align2::RIGHT_CENTER,
            story::progress(row, &status["cost"]),
            Color32::WHITE,
        );
        let mut map = area.shrink(4.);
        map.min.y += 27.;
        map.max.y -= 22.;
        if !map.is_positive() {
            return false;
        }
        painter.rect_filled(map, 2., INK);
        let view = self.session.floor();
        self.visuals.step_visuals(&view, 0., now, dt);
        let over = !ui.rect_contains_pointer(map);
        if detail
            && self
                .camera
                .update_in(ui.ctx(), map, view.room, over, true, dt)
        {
            ui.ctx().request_repaint();
        }
        let proj = self.camera.projection_in(map, view.room);
        let seated: Vec<_> = view
            .workers
            .iter()
            .filter(|w| self.session.seated(w))
            .map(|w| w.id)
            .collect();
        let campus = self.record["config"]["version"] == "operations-demo-v2";
        art::draw_scene(
            &ui.painter_at(map),
            &view,
            &self.visuals,
            &proj,
            None,
            None,
            &TasksUiState::default(),
            now,
            0.,
            campus.then_some(seated.as_slice()),
        );
        if matches!(
            self.record["label"].as_str(),
            Some("Before" | "After" | "Adapted" | "D2")
        ) || detail
        {
            let commands = row["plan"]["add"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|a| a["tasks"].as_array().into_iter().flatten())
                .chain(row["plan"]["edit"].as_array().into_iter().flatten());
            let paint = painter.with_clip_rect(map);
            for task in commands {
                if let Some(pos) = view
                    .stations
                    .iter()
                    .find(|s| task["station"] == s.id.0)
                    .map(|s| s.interaction_pos)
                {
                    paint.circle_stroke(
                        proj.cell_rect(pos.x, pos.y).center(),
                        proj.cell_px * 0.51,
                        (2., self.tint),
                    );
                }
                if let Some(pos) = view
                    .workers
                    .iter()
                    .find(|w| task["worker"] == w.id.0)
                    .map(|w| w.pos)
                {
                    paint.circle_stroke(
                        proj.cell_rect(pos.x, pos.y).center(),
                        proj.cell_px * 0.65,
                        (2., self.tint),
                    );
                }
            }
        }
        let working = status["staff"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["busy"] == true && v["walking_to_seat"] != true)
            .count();
        let active = status["stations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["busy"] == true && v["walking_to_seat"] != true)
            .count();
        text(
            area.left_bottom() + vec2(12., -13.),
            Align2::LEFT_CENTER,
            format!(
                "工作 {working}    就座 {}    设备 {active}/10    可用周转件 {}",
                seated.len(),
                status["free"]
            ),
            Color32::LIGHT_GRAY,
        );
        if !detail {
            text(
                area.right_bottom() + vec2(-12., -13.),
                Align2::RIGHT_CENTER,
                "查看详情  ›".into(),
                self.tint,
            );
            ui.interact(area, ui.id().with(name(&self.record)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        } else {
            false
        }
    }
}
pub(super) struct Viewer {
    story: Story,
    lanes: Vec<Lane>,
    tick: u64,
    end: u64,
    playing: bool,
    rate: u32,
    focus: Option<usize>,
    fraction: f64,
    last: f64,
    err: Option<String>,
    tab: usize,
}
impl Viewer {
    fn make_lanes(records: Vec<Value>) -> Result<Vec<Lane>, String> {
        let mut lanes = vec![];
        let end = records
            .first()
            .and_then(|r| r["config"]["horizon"].as_u64())
            .ok_or("缺少回放")?;
        for (record, tint) in records.into_iter().zip([BLUE, GOLD, MINT, VIOLET]) {
            if record["rows"].as_array().map(Vec::len) != Some(end as usize / 20 + 1) {
                return Err("回放不完整".into());
            }
            lanes.push(Lane {
                session: game(&record)?,
                record,
                tint,
                camera: MapCamera::default(),
                visuals: VisualStateTracker::default(),
            });
        }
        Ok(lanes)
    }
    pub(super) fn open() -> Result<Self, String> {
        let story = Story::load()?;
        let lanes = Self::make_lanes(story.records(story.chapter)?)?;
        let rate = if lanes.len() == 2 { 32 } else { 16 };
        Ok(Self {
            story,
            lanes,
            tick: 0,
            end: 960,
            playing: true,
            rate,
            focus: None,
            fraction: 0.,
            last: 0.,
            err: None,
            tab: 0,
        })
    }
    fn seek(&mut self, t: u64) {
        self.tick = t.min(self.end);
        for lane in &mut self.lanes {
            if let Err(e) = lane.seek(self.tick) {
                self.err = Some(e);
                self.playing = false;
                return;
            }
        }
        if self.tick == self.end {
            self.playing = false;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn preview(&mut self, detail: bool) {
        if !detail && let Err(e) = self.change_chapter(story::Chapter::Learn) {
            self.err = Some(e);
            return;
        }
        self.seek(360);
        self.playing = false;
        if detail {
            self.focus = Some(self.lanes.len() - 1);
            self.tab = 3;
        }
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, now: f64, hidden: bool) -> bool {
        if hidden {
            self.last = 0.;
            return false;
        }
        let dt = if self.last == 0. {
            0.
        } else {
            (now - self.last).clamp(0., 0.15)
        };
        self.last = now;
        if self.playing {
            self.fraction += dt * f64::from(self.rate);
            let steps = self.fraction.floor() as u64;
            self.fraction -= steps as f64;
            if steps > 0 {
                self.seek(self.tick + steps);
            }
            ctx.request_repaint();
        }
        let mut exit = false;
        egui::TopBottomPanel::top("challenge_clock").show(ctx, |ui| {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if self.focus.is_some() {
                    if ui.button("‹  返回对照").clicked() {
                        self.focus = None;
                    }
                } else {
                    exit = ui.button("‹  主菜单").clicked();
                }
                ui.label(
                    RichText::new("实验室经营挑战")
                        .size(21.)
                        .strong()
                        .color(MINT),
                );
                ui.label(if self.lanes[0].record["goal"] == "first" {
                    "合成项目  /  尽早首次达标"
                } else {
                    "合成项目  /  到期多交付"
                });
                ui.separator();
                if ui
                    .button(if self.playing {
                        "暂停"
                    } else if self.tick == self.end {
                        "重播"
                    } else {
                        "继续"
                    })
                    .clicked()
                {
                    if self.tick == self.end {
                        self.seek(0);
                    }
                    self.playing = !self.playing;
                }
                for r in [16, 32, 64, 256] {
                    ui.selectable_value(&mut self.rate, r, format!("{}×", r / 16));
                }
                ui.label(format!(
                    "第 {} 班   ·   {} / {} 拍",
                    (self.tick / 160 + 1).min(self.end / 160),
                    self.tick,
                    self.end
                ));
            });
            ui.add_space(6.);
            self.chapters(ui);
            if let Some(e) = &self.err {
                ui.colored_label(GOLD, e);
            }
        });
        egui::TopBottomPanel::bottom("challenge_timeline").show(ctx, |ui| {
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.button("上一决策").clicked() {
                    self.playing = false;
                    self.seek(self.tick.saturating_sub(1) / 20 * 20);
                }
                let mut cursor = self.tick / 20;
                ui.spacing_mut().slider_width = (ui.available_width() - 200.).max(65.);
                if ui
                    .add(egui::Slider::new(&mut cursor, 0..=self.end / 20).show_value(false))
                    .changed()
                {
                    self.playing = false;
                    self.seek(cursor * 20);
                }
                if ui.button("下一决策").clicked() {
                    self.playing = false;
                    self.seek((self.tick / 20 + 1) * 20);
                }
                ui.label(format!("剩余 {} 拍", self.end - self.tick));
            });
            ui.add_space(6.);
        });
        if let Some(i) = self.focus {
            let l = &self.lanes[i];
            let row = &l.record["rows"][self.tick as usize / 20];
            let obs = l.session.observe();
            egui::SidePanel::right("campaign_inspect")
                .default_width(340.)
                .show(ctx, |ui| {
                    ui.add_space(10.);
                    ui.horizontal_wrapped(|ui| {
                        for (i, t) in ["项目", "班组", "决策", "成长"].iter().enumerate() {
                            ui.selectable_value(&mut self.tab, i, *t);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                        0 => {
                            for p in row["projects"].as_array().unwrap() {
                                ui.group(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.strong(format!(
                                            "项目 {}    第 {} 版",
                                            p["id"].as_str().unwrap(),
                                            p["revision"]
                                        ));
                                        ui.colored_label(
                                            l.tint,
                                            match p["status"].as_str() {
                                                Some("achieved") => "已达标",
                                                Some("active") => "进行中",
                                                _ => "已结束",
                                            },
                                        );
                                    });
                                    for r in p["history"].as_array().unwrap() {
                                        ui.label(format!(
                                            "第 {} 拍  {}   {}",
                                            r["tick"],
                                            r["id"].as_str().unwrap(),
                                            if r["ok"] == true {
                                                "达标"
                                            } else {
                                                "未达标"
                                            }
                                        ));
                                    }
                                    for r in p["pending"].as_array().unwrap() {
                                        ui.colored_label(
                                            GOLD,
                                            format!("在途   {}", r["id"].as_str().unwrap()),
                                        );
                                    }
                                    for o in p["offers"].as_array().unwrap() {
                                        let title = format!(
                                            "{}   ·   {}    预计 {:.1}%    {} 拍",
                                            o["id"].as_str().unwrap(),
                                            o["profile"].as_str().unwrap(),
                                            100. * o["estimate"].as_f64().unwrap(),
                                            o["duration"]
                                        );
                                        let key = o["profile"].as_str().unwrap();
                                        ui.collapsing(title, |ui| {
                                            for (j, task) in l.record["profiles"][key]
                                                .as_array()
                                                .unwrap()
                                                .iter()
                                                .enumerate()
                                            {
                                                ui.label(format!(
                                                    "任务 {j}  可用设备 {}  前置 {}",
                                                    task["stations"], task["needs"]
                                                ));
                                            }
                                        });
                                    }
                                });
                            }
                        }
                        1 => {
                            for w in obs["staff"].as_array().unwrap() {
                                let state = if w["seated"] == true {
                                    "已就座"
                                } else if w["changing"].as_u64().unwrap_or(0) > 0 {
                                    "更衣中"
                                } else if w["walking_to_seat"] == true {
                                    "前往休息区"
                                } else if w["busy"] == true {
                                    "工作中"
                                } else {
                                    "待命"
                                };
                                let heading = format!(
                                    "{}   {state}   {}",
                                    w["name"].as_str().unwrap(),
                                    w["gown"].as_str().unwrap_or("")
                                );
                                ui.collapsing(heading, |ui| {
                                    for n in obs["work"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .filter(|n| n["task"]["worker"] == w["id"])
                                    {
                                        ui.label(format!(
                                            "{} / {}    {}",
                                            n["id"].as_str().unwrap(),
                                            n["index"],
                                            reason(&n["reason"])
                                        ));
                                    }
                                    ui.label(format!("队列 {}", w["queue"]));
                                });
                            }
                            ui.separator();
                            for s in obs["stations"].as_array().unwrap() {
                                ui.label(format!(
                                    "{}    {}",
                                    s["name"].as_str().unwrap(),
                                    if s["offline"] == true {
                                        "暂停"
                                    } else if s["busy"] == true {
                                        "占用"
                                    } else if !s["held_by"].is_null() {
                                        "已预订"
                                    } else {
                                        "空闲"
                                    }
                                ));
                            }
                        }
                        2 => {
                            decision(ui, row);
                            story::activity(ui,l);
                        },
                        _ => {
                            let m = &l.record["growth"];
                            if matches!(l.record["label"].as_str(),Some("Before"|"After")) {
                                ui.strong("入库取还与个人队列");
                                ui.label(self.story.data["observation"].as_str().unwrap_or_default());
                                ui.label(self.story.data["change"].as_str().unwrap_or_default());
                                ui.label("同条件对照，展示第一轮工具取舍。此处为真实试玩记录，不代表留出任务表现。");
                                ui.label(format!("程序版本    {}",&l.record["asset"].as_str().unwrap()[..10]));
                            } else if m.is_null() {
                                if matches!(l.record["label"].as_str(),Some("D2"|"Adapted")) {
                                    ui.label("冻结程序的公开案例。「AI 如何改版」展示第一位作者的六轮开发。");
                                } else {
                                    ui.label("固定对照策略，无模型开发记录。");
                                }
                            } else {
                                ui.colored_label(
                                    VIOLET,
                                    format!(
                                        "本局工具    {}",
                                        &m["selected"].as_str().unwrap()[..10]
                                    ),
                                );
                                if l.record["label"] == "Adapted" {
                                    ui.label(format!("新版任务复盘 {} 轮    技能执行 {} 次",m["versions"].as_array().map_or(0,Vec::len), m["uses"]));
                                } else if l.record["config"]["version"] == "operations-demo-v2" {
                                    ui.label(
                                        "以下为原场景的开发记录。本局使用冻结工具，未重新训练。",
                                    );
                                }
                                ui.label(format!(
                                    "本分支调用 {} 次  ·  {} tokens",
                                    m["calls"], m["tokens"]
                                ));
                                let qty = |k: &str| m["published"][k].as_u64().unwrap_or_default();
                                ui.label(format!(
                                    "工具版本 {}    技能 {}    经验 {}",
                                    qty("tool"),
                                    qty("skill"),
                                    qty("experience")
                                ));
                                ui.label(format!(
                                    "试玩 {} 次    费用上界 ¥{:.3}",
                                    m["trials"],
                                    m["charge"].as_f64().unwrap() / 1e6
                                ));
                                for (i, v) in m["versions"].as_array().unwrap().iter().enumerate() {
                                    ui.label(format!(
                                        "复盘 {}    版本 {}",
                                        i + 1,
                                        &v.as_str().unwrap()[..10]
                                    ));
                                }
                                ui.separator();
                                ui.strong("开发局记录");
                                ui.label("各次起点与随机结果可能不同。高分不代表迁移成功。");
                                for (i, trial) in
                                    m["history"].as_array().unwrap().iter().enumerate()
                                {
                                    ui.group(|ui| {
                                        let tint = if trial["version"] == m["selected"] {
                                            MINT
                                        } else {
                                            BLUE
                                        };
                                        ui.colored_label(
                                            tint,
                                            format!(
                                                "#{:02}    {}   ·   从窗口 {} 开始",
                                                i + 1,
                                                &trial["version"].as_str().unwrap()[..10],
                                                trial["index"]
                                            ),
                                        );
                                        ui.label(format!(
                                            "达标 {}/4    成本 {}    拒绝 {}",
                                            trial["count"], trial["cost"], trial["rejected"]
                                        ));
                                    });
                                }
                            }
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(INK))
            .show(ctx, |ui| {
                let rect = ui.max_rect().shrink(5.);
                if let Some(i) = self.focus {
                    self.lanes[i].draw(ui, rect, self.tick, now, dt as f32, true);
                } else if self.lanes.len() == 2 {
                    self.pair_scene(ui, rect, now, dt as f32);
                } else {
                    let size = rect.size() * 0.5;
                    for (i, l) in self.lanes.iter_mut().enumerate() {
                        let at = rect.min + vec2((i % 2) as f32 * size.x, (i / 2) as f32 * size.y);
                        if l.draw(
                            ui,
                            egui::Rect::from_min_size(at, size).shrink(3.),
                            self.tick,
                            now,
                            dt as f32,
                            false,
                        ) {
                            self.focus = Some(i);
                        }
                    }
                }
            });
        self.results(ctx);
        exit
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn campus_recording_replays_every_window() {
        let mut viewer = Viewer::open().unwrap();
        viewer.change_chapter(story::Chapter::Original).unwrap();
        assert_eq!(viewer.lanes.len(), 4);
        let mut seated = false;
        let mut change = false;
        // Changing takes fewer ticks than one decision window.
        for tick in 0..=viewer.end {
            viewer.seek(tick);
            assert!(viewer.err.is_none(), "{:?}", viewer.err);
            for lane in &viewer.lanes {
                assert_eq!(lane.record["config"]["version"], "operations-demo-v2");
                let state = lane.session.observe();
                if tick.is_multiple_of(20) {
                    let row = &lane.record["rows"][tick as usize / 20];
                    assert_eq!(row["cost"], state["cost"]);
                    assert_eq!(row["tick"], state["tick"]);
                }
                for w in state["staff"].as_array().unwrap() {
                    seated |= w["seated"] == true;
                    change |= w["changing"].as_u64().unwrap() > 0;
                }
            }
        }
        assert!(seated, "no actual seating in playback");
        assert!(change, "no changing-room dwell in playback");
    }
    #[test]
    fn replay_agrees_with_campaign() {
        let mut v = Viewer::open().unwrap();
        v.seek(v.end);
        assert!(v.err.is_none(), "{:?}", v.err);
        for l in &v.lanes {
            assert_eq!(l.session.observe()["cost"], l.record["summary"]["cost"]);
        }
        v.seek(40);
        v.seek(260);
        assert!(v.err.is_none());
    }
}
