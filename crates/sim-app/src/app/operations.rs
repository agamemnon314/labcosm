//! Player view of the same training session as the CLI. No access to a World or adjudication log.
use eframe::egui::{self, Color32, RichText};
use serde_json::{Value, json};
use sim_operations::Session;

const TRAINING: &str = include_str!("../../../sim-operations/training.json");
const ACCENT: Color32 = Color32::from_rgb(245, 188, 93);
const MINT: Color32 = Color32::from_rgb(119, 216, 195);

pub(super) struct Desk {
    session: Session,
    saved: Option<(String, Vec<Value>)>,
    live: Option<(String, Vec<Value>)>,
    alerts: Vec<Value>,
    worker: u32,
    machine: u32,
    notice: String,
    auto: bool,
    next: f64,
}
impl Desk {
    pub(super) fn new() -> Self {
        Self {
            session: Session::new(TRAINING).expect("tested training manifest"),
            saved: None,
            live: None,
            alerts: vec![],
            worker: 1,
            machine: 1,
            notice: "已暂停。选择行动，或推进时间观察班组自治。".into(),
            auto: false,
            next: 0.0,
        }
    }
    fn replace(&mut self, s: Session, msg: &str) {
        self.session = s;
        self.alerts.clear();
        self.auto = false;
        self.notice = msg.into();
        self.worker = 1;
        self.machine = 1;
    }
    pub(super) fn step(&mut self, commands: Vec<Value>, query: Option<Value>) {
        let f = self.session.observe();
        let t = self.session.tick();
        let req = json!({"tick":t,"id":format!("desk-{t}"),"epoch":f["epoch"],"role":"human",
            "version":f["goal"]["version"],"commands":commands,"observe":query});
        if let Err(e) = self.session.advance(req) {
            self.notice = e;
            self.auto = false;
            return;
        }
        let now = self.session.observe();
        self.notice = if self.session.finished() {
            self.auto = false;
            "练习结束，可以读档或返回主菜单。".into()
        } else {
            format!("已推进到第 {} 拍", self.session.tick())
        };
        for key in ["receipts", "messages"] {
            if let Some(items) = now[key].as_array() {
                self.alerts.extend(items.iter().cloned())
            }
        }
    }
    fn toolbar(&mut self, ui: &mut egui::Ui, now: f64) -> bool {
        let mut exit = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("返回主菜单").clicked() {
                exit = true
            }
            if ui
                .add_enabled(!self.session.finished(), egui::Button::new("推进 10 拍"))
                .clicked()
            {
                self.auto = false;
                self.step(vec![], None);
            }
            if ui
                .add_enabled(
                    !self.session.finished(),
                    egui::Button::new(if self.auto { "暂停" } else { "连续运行" }),
                )
                .clicked()
            {
                self.auto = !self.auto;
                self.next = now + 1.;
            }
            ui.separator();
            if self.live.is_none() {
                if ui.button("保存到本次会话").clicked() {
                    self.saved = Some((self.session.save(), self.alerts.clone()));
                    self.notice = "已保存。关闭练习后存档失效。".into()
                }
                if ui
                    .add_enabled(self.saved.is_some(), egui::Button::new("读档"))
                    .clicked()
                    && let Ok(s) = Session::restore(&self.saved.as_ref().unwrap().0)
                {
                    self.replace(s, "已按原操作回放到保存点");
                    self.alerts = self.saved.as_ref().unwrap().1.clone()
                }
                if ui
                    .add_enabled(!self.session.finished(), egui::Button::new("分支练习"))
                    .clicked()
                    && let Ok(f) = self.session.practice(103)
                {
                    self.live = Some((self.session.save(), self.alerts.clone()));
                    self.replace(f, "仅演练已公布工作，后续结果重新抽样");
                }
            } else if ui.button("结束分支并回到原班次").clicked()
                && let Ok(s) = Session::restore(&self.live.as_ref().unwrap().0)
            {
                self.replace(s, "已恢复原班次");
                self.alerts = self.live.take().unwrap().1
            }
        });
        exit
    }
    fn sensors(&mut self, ui: &mut egui::Ui, f: &Value) {
        ui.label(RichText::new("现场调查").size(19.).color(MINT));
        ui.horizontal_wrapped(|ui| {
            ui.label("人员");
            ui.add(egui::DragValue::new(&mut self.worker).range(1..=4));
            ui.label("设备");
            ui.add(egui::DragValue::new(&mut self.machine).range(1..=2));
        });
        ui.horizontal_wrapped(|ui| {
            for (k, label, target) in [
                ("ask", "询问人员", self.worker),
                ("panel", "查看面板", self.machine),
                ("camera", "跟踪工位", self.machine),
            ] {
                if ui.button(label).clicked() {
                    self.step(vec![], Some(json!({"kind":k,"target":target})))
                }
            }
        });
        ui.separator();
        ui.label("送达的回执与观察");
        for e in self.alerts.iter().rev().take(10) {
            if e["kind"] == "camera" {
                let d = &e["data"];
                let pos = &d["pos"];
                ui.label(format!(
                    "设备 {}  ·  拍摄 {}  ·  送达 {}  ·  出料 {}",
                    e["target"], e["tick"], e["delivered"], d["outputs"]
                ));
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 115.),
                    egui::Sense::hover(),
                );
                let paint = ui.painter_at(rect);
                paint.rect_filled(rect, 5., Color32::from_rgb(24, 41, 51));
                paint.rect_filled(
                    egui::Rect::from_center_size(rect.center(), egui::vec2(20., 16.)),
                    3.,
                    if d["busy"] == true { ACCENT } else { MINT },
                );
                for p in d["people"].as_array().unwrap() {
                    let offset = |a: &Value, b: &Value| {
                        (a.as_i64().unwrap() - b.as_i64().unwrap()) as f32 * 15.
                    };
                    let at = rect.center()
                        + egui::vec2(offset(&p[0], &pos["x"]), offset(&p[1], &pos["y"]));
                    paint.circle_filled(at, 5., if p[2] == true { ACCENT } else { Color32::WHITE });
                }
                ui.small("方块为设备，圆点为人员。黄色表示忙碌或携带物料。");
            } else if let Some(status) = e["status"].as_str() {
                ui.label(format!(
                    "{}  {}  {}",
                    e["tick"],
                    e["id"].as_str().unwrap_or(""),
                    status
                ));
            } else {
                ui.label(format!("{}  ·  {}  {}", e["tick"], e["target"], e["data"]));
            }
        }
        ui.separator();
        ui.label(RichText::new("已送达报告").color(MINT));
        for r in f["reports"].as_array().unwrap().iter().rev() {
            ui.label(format!(
                "{}  ·  {}  ·  {}",
                r["tick"],
                r["id"].as_str().unwrap(),
                if r["ok"] == true { "成功" } else { "失败" }
            ));
        }
    }
    pub(super) fn show(&mut self, ctx: &egui::Context, now: f64) -> bool {
        if self.auto {
            if now >= self.next {
                self.step(vec![], None);
                self.next = now + 1.
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut exit = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10., 9.);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(if self.live.is_some() {
                        "分支练习"
                    } else {
                        "实验室经营"
                    })
                    .size(27.)
                    .color(MINT),
                );
                ui.label(format!(
                    "三班练习    ·    第 {} / 240 拍    ·    {}",
                    self.session.tick(),
                    if self.auto { "运行中" } else { "暂停" }
                ));
            });
            exit = self.toolbar(ui, now);
            ui.colored_label(ACCENT, &self.notice);
            ui.separator();
            let f = self.session.observe();
            let compact = ui.available_width() < 740.;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if compact {
                    self.sensors(ui, &f);
                    self.orders(ui, &f)
                } else {
                    ui.columns(2, |cols| {
                        self.orders(&mut cols[0], &f);
                        self.sensors(&mut cols[1], &f);
                    })
                }
            });
        });
        exit
    }
    fn orders(&mut self, ui: &mut egui::Ui, f: &Value) {
        if self.session.finished() {
            ui.heading("本次交付见报告栏");
            return;
        }
        ui.label(RichText::new("已公布的工作").size(19.).color(MINT));
        ui.label(if f["goal"]["version"] == 1 {
            "目标  ·  按期成功的工单每单得一分"
        } else {
            "目标  ·  按期成功的工单按权重计分"
        });
        ui.small("选择人员与设备后再指派。每次调查或管理均推进十拍。");
        for j in f["jobs"].as_array().unwrap() {
            let id = &j["id"];
            if f["reports"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == *id)
            {
                continue;
            }
            let card = f["commitments"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == *id);
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "{}     截止 {}    成功率 {}%    权重 {}",
                    id.as_str().unwrap(),
                    j["due"],
                    j["p"],
                    j["weight"]
                ))
                .color(ACCENT),
            );
            ui.label(format!(
                "合格人员 {}    设备 {}",
                j["eligible"], j["stations"]
            ));
            if let Some(c) = card {
                ui.label(format!(
                    "负责人 {}    优先级 {}    指派 {}",
                    c["lead"],
                    c["priority"],
                    if c["assigned"].is_null() {
                        "待定".into()
                    } else {
                        c["assigned"].to_string()
                    }
                ));
                ui.horizontal_wrapped(|ui|{
                    for (label,kind) in [("优先","priority"),("委任","lead"),("职责","duty"),("区域","zone"),if c["assigned"].is_null(){("指派","assign")}else{("协商","negotiate")}]{
                        if ui.button(label).clicked(){
                            self.auto=false;
                            self.step(vec![json!({"kind":kind,"id":id,"value":8,"worker":self.worker,"station":self.machine})],None);
                        }
                    }
                });
            } else {
                ui.label(format!("等待依赖 {}", j["requires"]));
            }
        }
    }
}
