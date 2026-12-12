//! Read-only desktop comparison of two scored shift traces.
#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    desktop::run()
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Stroke, Ui, pos2, vec2};
    use serde::Deserialize;
    use serde_json::Value;

    #[derive(Deserialize)]
    struct Pair {
        name: String,
        horizon: u64,
        first: Option<u64>,
        first_execution: Option<u64>,
        runs: [Run; 2],
    }
    #[derive(Deserialize)]
    struct Run {
        label: String,
        score: Value,
        trace: Value,
    }
    struct Compare {
        pairs: Vec<Pair>,
        index: usize,
        tick: u64,
        audit: bool,
    }
    const MINT: Color32 = Color32::from_rgb(89, 211, 178);
    const SKY: Color32 = Color32::from_rgb(112, 177, 254);
    const AMBER: Color32 = Color32::from_rgb(255, 188, 109);

    fn rows(v: &Value) -> &[Value] {
        v.as_array().map_or(&[], Vec::as_slice)
    }
    fn number(v: &Value) -> String {
        v.as_u64().map_or_else(|| "—".into(), |t| t.to_string())
    }

    fn lane(ui: &mut Ui, row: &Value, tick: u64, horizon: u64) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), egui::Sense::hover());
        let left = r.left() + 90.;
        let x = |t: u64| left + (r.right() - left - 16.) * t as f32 / horizon as f32;
        let painter = ui.painter();
        let y = r.center().y;
        let text = |pos, align, txt: String, color| {
            painter.text(pos, align, txt, FontId::proportional(14.), color)
        };
        text(
            pos2(r.left(), y),
            Align2::LEFT_CENTER,
            row["id"].as_str().unwrap_or("?").into(),
            Color32::WHITE,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(left, y - 10.), pos2(x(horizon), y + 10.)),
            3.,
            Color32::from_gray(48),
        );
        for j in rows(&row["jobs"]) {
            let a = j["start"].as_u64().unwrap_or(0);
            let b = j["release"].as_u64().unwrap_or(horizon);
            let bar = Rect::from_min_max(pos2(x(a), y - 10.), pos2(x(b), y + 10.));
            painter.rect_filled(
                bar,
                3.,
                if j["terminal"] == "stopped" {
                    AMBER
                } else if j["worker"] == 1 {
                    MINT
                } else {
                    SKY
                },
            );
            let description = format!(
                "{}    负责人 P{}    执行 P{}    设备 S{}    第 {}–{} 拍",
                j["step"].as_str().unwrap_or(""),
                number(&j["lead"]),
                j["worker"],
                j["station"],
                a,
                b
            );
            if ui.rect_contains_pointer(bar) {
                egui::show_tooltip_at_pointer(
                    ui.ctx(),
                    ui.layer_id(),
                    ui.id().with(("job", j["job"].as_u64())),
                    |ui| {
                        ui.label(description);
                    },
                );
            }
            if bar.width() > 58. {
                text(
                    bar.center(),
                    Align2::CENTER_CENTER,
                    format!("P{} · S{}", j["worker"], j["station"]),
                    Color32::BLACK,
                );
            }
        }
        if let Some(due) = row["due"].as_u64() {
            painter.line_segment(
                [pos2(x(due), y - 15.), pos2(x(due), y + 15.)],
                Stroke::new(2_f32, AMBER),
            );
        }
        if let Some(time) = row["time"].as_u64() {
            painter.circle_filled(pos2(x(time), y), 4., Color32::WHITE);
        }
        painter.line_segment(
            [pos2(x(tick), y - 18.), pos2(x(tick), y + 18.)],
            Stroke::new(1_f32, SKY),
        );
    }

    fn display(ui: &mut Ui, run: &Run, tick: u64, horizon: u64, audit: bool) {
        ui.add_space(12.);
        ui.label(RichText::new(&run.label).size(20.).strong());
        ui.add_space(6.);
        if audit {
            let s = &run.score;
            ui.label(
                RichText::new(format!(
                    "总工期  {} 拍       按期交付  {} / {}",
                    number(&s["makespan"]),
                    s["on_time"],
                    s["total"]
                ))
                .size(18.)
                .color(MINT),
            );
            ui.add_space(8.);
            for row in rows(&s["rows"]) {
                lane(ui, row, tick, horizon);
            }
            ui.add_space(6.);
            let v2 = run.trace["version"] == "shift-v2";
            egui::Grid::new("deliveries")
                .striped(true)
                .spacing([18., 6.])
                .show(ui, |ui| {
                    ui.label("工作");
                    if v2 {
                        ui.label("负责人");
                    }
                    for h in ["完工", "释放", "交付", "交期", "结果"] {
                        ui.label(h);
                    }
                    ui.end_row();
                    for row in rows(&s["rows"]) {
                        ui.label(row["id"].as_str().unwrap_or("?"));
                        if v2 {
                            ui.strong(format!("P{}", number(&row["lead"])));
                        }
                        ui.label(number(&row["physical"]));
                        ui.label(number(
                            &rows(&row["jobs"])
                                .iter()
                                .max_by_key(|j| j["release"].as_u64())
                                .unwrap_or(&Value::Null)["release"],
                        ));
                        ui.strong(number(&row["delivery"]));
                        ui.label(number(&row["due"]));
                        let (color, status) = if row["on_time"] == true {
                            (MINT, "按期")
                        } else if row["delivery"].is_null() {
                            (AMBER, "未交付")
                        } else {
                            (AMBER, "延迟")
                        };
                        ui.colored_label(color, status);
                        ui.end_row();
                    }
                });
            ui.add_space(12.);
            ui.separator();
        }
        ui.add_space(6.);
        ui.label(RichText::new(format!("第 {tick} 拍")).color(SKY).strong());
        let frame = rows(&run.trace["frames"])
            .iter()
            .find(|v| v["observation"]["tick"] == tick);
        if let Some(f) = frame {
            let works = rows(&f["observation"]["work"])
                .iter()
                .filter_map(|w| w["definition"]["id"].as_str().or(w["id"].as_str()))
                .collect::<Vec<_>>();
            ui.label(format!("管理端已知工作   {}", works.join(" / ")));
            for d in rows(&run.trace["ranking"])
                .iter()
                .filter(|r| r["tick"] == tick)
            {
                let scores = rows(&d["candidates"])
                    .iter()
                    .zip(rows(&d["scores"]))
                    .map(|(a, s)| {
                        let name = a["worker"]
                            .as_u64()
                            .map_or_else(|| "暂缓".to_string(), |id| format!("P{id}"));
                        format!(
                            "{}{}  {:.2}",
                            if *a == d["selected"] { "选中 " } else { "" },
                            name,
                            s.as_f64().unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>();
                ui.colored_label(
                    SKY,
                    format!(
                        "{}     {}",
                        d["experiment"].as_str().unwrap_or(""),
                        scores.join("     ")
                    ),
                );
            }
            for a in rows(&f["reply"]["actions"]) {
                let id = a["id"].as_str().unwrap_or("?");
                let p = &a["worker"];
                match a["kind"].as_str() {
                    Some("assign") => ui.label(format!("分配   {id} 交给 P{p}")),
                    Some("start") => {
                        ui.label(format!("启动   P{p} 在 S{} 执行 {id}", a["station"]))
                    }
                    Some("wait") => ui.label(format!("等待   P{p} 等到第 {} 拍", a["until"])),
                    Some("stop") => ui.label(format!("请求停止   {id}")),
                    _ => ui.label(a.to_string()),
                };
            }
            if audit && !rows(&f["results"]).is_empty() {
                ui.collapsing("管理回执", |ui| {
                    ui.label(f["results"].to_string());
                });
            }
            if !audit {
                ui.monospace(serde_json::to_string_pretty(&f["observation"]).unwrap());
            }
        } else if !audit {
            ui.label("该拍没有管理端观察记录。");
        }
        if audit {
            if run.trace["version"] == "shift-v2" {
                for f in rows(&run.trace["facts"])
                    .iter()
                    .filter(|f| f["tick"] == tick)
                {
                    let k = f["kind"].as_str().unwrap_or("");
                    let data = &f["data"];
                    let id = f["step"].as_str().or(f["id"].as_str()).unwrap_or("");
                    let detail = match k {
                        "start" => format!(
                            "开工    执行 P{}    设备 S{}",
                            data["worker"], data["station"]
                        ),
                        "ask" | "accept" | "decline" | "expired" | "stale" => {
                            let status = match k {
                                "ask" => "请求协助",
                                "accept" => "接受",
                                "decline" => "拒绝",
                                "expired" => "过期",
                                _ => "失效",
                            };
                            format!(
                                "{status}    P{} → P{}   第 {} 次",
                                data["from"], data["to"], data["generation"]
                            )
                        }
                        "physical" => "物理完成".into(),
                        "release" => "资源已释放".into(),
                        "delivery" => "交付确认".into(),
                        "assign" => "已分配".into(),
                        "stopped" => "已停止".into(),
                        "window_failed" => "超出时窗".into(),
                        _ => k.to_string(),
                    };
                    ui.colored_label(
                        MINT,
                        format!("{id}    负责人 P{}    {detail}", number(&f["lead"])),
                    );
                }
            }
            for event in rows(&run.trace["decisions"])
                .iter()
                .filter(|e| e["tick"] == tick)
            {
                if let Some(action) = event["intent"]["Work"]
                    .as_array()
                    .or(event["intent"]["work"].as_array())
                {
                    ui.label(format!(
                        "P{} 选择  {}  /  S{}",
                        event["worker"],
                        action[0].as_str().unwrap_or("?"),
                        action[1]
                    ));
                } else if let Some(wait) = event["intent"]["wait"].as_array() {
                    ui.label(format!(
                        "P{} 等待 S{}    预计第 {} 拍可用",
                        event["worker"], wait[1], wait[2]
                    ));
                } else if event["outcome"]["Ok"]["status"] == "accepted" {
                    continue;
                } else if event["intent"] == "Wait" {
                    ui.label(format!("P{} 本拍没有新提议", event["worker"]));
                } else if let Some(id) = event["arrival"].as_str() {
                    ui.colored_label(AMBER, format!("工作进入现场   {id}"));
                } else if event["outcome"]["status"] == "accepted" {
                    ui.colored_label(
                        MINT,
                        format!(
                            "已开工   {}  ·  作业 {}",
                            event["id"].as_str().unwrap_or("?"),
                            event["outcome"]["job_id"]
                        ),
                    );
                } else if event["outcome"]["status"] == "rejected" {
                    ui.colored_label(
                        AMBER,
                        format!("请求被拒绝   {}", event["outcome"]["reason"]["code"]),
                    );
                } else {
                    ui.label(event.to_string());
                }
                if !rows(&event["options"]).is_empty() {
                    ui.collapsing(format!("P{} 的选择依据", event["worker"]), |ui| {
                        for option in rows(&event["options"]) {
                            let id = option["id"]
                                .as_str()
                                .or(option["step"].as_str())
                                .unwrap_or("");
                            if option["score"].is_number() {
                                ui.label(format!(
                                    "{id}  ·  S{}  ·  路程 {}  ·  等待 {}  ·  余量 {}  ·  评分 {}",
                                    option["station"],
                                    number(&option["walk"]),
                                    number(&option["wait"]),
                                    option["slack"],
                                    option["score"]
                                ));
                            } else {
                                ui.label(option.to_string());
                            }
                        }
                    });
                }
            }
        }
    }

    impl eframe::App for Compare {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            if let Some(path) = std::env::var_os("LABCOSM_REVIEW_PNG") {
                ctx.request_repaint();
                if ctx.cumulative_pass_nr() == 5 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                }
                if let Some(image) = ctx.input(|i| {
                    i.events.iter().find_map(|ev| match ev {
                        egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                }) {
                    let file = std::fs::File::create(path).expect("create review capture");
                    let mut png =
                        png::Encoder::new(file, image.width() as u32, image.height() as u32);
                    png.set_color(png::ColorType::Rgba);
                    png.write_header()
                        .unwrap()
                        .write_image_data(image.as_raw())
                        .unwrap();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(24.)).show(ctx,|ui|{
        ui.label(RichText::new("LABCOSM    /    AUTONOMOUS LAB").color(SKY).size(13.));
        ui.add_space(4.);
        ui.heading(RichText::new("班次复盘").size(27.));
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui|{
            for (i,p) in self.pairs.iter().enumerate(){
                if ui.selectable_label(self.index==i,&p.name).clicked(){self.index=i;self.tick=p.first.unwrap_or(0);}
            }
        });
        let pair=&self.pairs[self.index];
        ui.add_space(8.);
        ui.horizontal(|ui|{
            ui.selectable_value(&mut self.audit,true,"事后核对");
            ui.selectable_value(&mut self.audit,false,"当时管理端可见");
            ui.separator();
            if self.audit && let Some(first)=pair.first && ui.button(format!("首处分歧 · 第 {first} 拍")).clicked(){self.tick=first;}
            if self.audit && let Some(t)=pair.first_execution && ui.button(format!("执行分歧 · 第 {t} 拍")).clicked(){self.tick=t;}
            ui.add(egui::Slider::new(&mut self.tick,0..=pair.horizon).text("拍"));
        });
        if self.audit{ui.small("色条表示实际占用      橙线标记交期      白点标记业务交付      蓝线标记所选时刻");}
        ui.add_space(6.);
        ui.separator();
        egui::ScrollArea::vertical().show(ui,|ui|{
            ui.columns(2,|cols|for (i,run) in pair.runs.iter().enumerate(){
                cols[i].push_id(i,|ui|display(ui,run,self.tick,pair.horizon,self.audit));
            });
        });
    });
        }
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let file = std::env::args().nth(1).ok_or("expected comparison.json")?;
        let pairs: Vec<Pair> = serde_json::from_reader(std::fs::File::open(file)?)?;
        if pairs.is_empty()
            || pairs.iter().any(|p| {
                p.horizon == 0
                    || p.runs.iter().any(|r| {
                        !matches!(r.trace["version"].as_str(), Some("shift-v1" | "shift-v2"))
                            || r.trace["case"] != r.score["case"]
                            || r.trace["horizon"] != p.horizon
                            || r.score["evidence"] != "delivery"
                    })
                    || p.runs[0].trace["case"] != p.runs[1].trace["case"]
            })
        {
            return Err("incompatible traces".into());
        }
        let tick = pairs[0].first.unwrap_or(0);
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1120., 740.])
                .with_min_inner_size([880., 540.]),
            ..Default::default()
        };
        eframe::run_native(
            "Labcosm | Shift comparison",
            options,
            Box::new(move |cc| {
                sim_app::theme::configure_fonts_and_style(&cc.egui_ctx, None);
                Ok(Box::new(Compare {
                    pairs,
                    index: 0,
                    tick,
                    audit: true,
                }))
            }),
        )?;
        Ok(())
    }
}
