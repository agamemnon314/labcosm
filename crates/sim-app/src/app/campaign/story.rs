//! Presentation only. Every lane runs Campaign; changing a chapter replaces the
//! whole cohort. Neither the evidence strip nor the score sheet owns a clock.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Chapter {
    Original,
    Learn,
    Duel,
    Race,
    Setback,
    Gain,
    Authors(usize, usize),
}

impl Chapter {
    fn caption(self) -> &'static str {
        match self {
            Self::Original => "原版四路",
            Self::Learn => "01   搬迁实验",
            Self::Duel => "02   迁移复赛",
            Self::Race => "03   四路挑战",
            Self::Setback => "失利复盘",
            Self::Gain => "多交付案例",
            Self::Authors(..) => "三位作者",
        }
    }
    fn pair(self) -> bool {
        matches!(
            self,
            Self::Learn | Self::Duel | Self::Setback | Self::Gain | Self::Authors(..)
        )
    }
}

pub(super) struct Story {
    pub data: Value,
    pub chapter: Chapter,
    results: bool,
    workshop: bool,
}
impl Story {
    pub fn load() -> Result<Self, String> {
        let data: Value = serde_json::from_str(include_str!("../../../campaign_story.json"))
            .map_err(|e| e.to_string())?;
        if data["format"] != 1
            || !matches!(
                data["status"].as_str(),
                Some("pending" | "overall" | "E3" | "unproven" | "exploratory")
            )
        {
            return Err("未知实验记录".into());
        }
        let chapter = if matches!(data["status"].as_str(), Some("overall" | "E3")) {
            Chapter::Learn
        } else {
            Chapter::Original
        };
        Ok(Self {
            data,
            chapter,
            results: false,
            workshop: false,
        })
    }
    fn available(&self, c: Chapter) -> bool {
        match c {
            Chapter::Duel | Chapter::Race => self.data["final"].is_object(),
            Chapter::Setback => self.data["setback"].is_array(),
            Chapter::Gain => self.data["gain"].is_array(),
            Chapter::Authors(a, j) => self.data["authors"][a][j]["replay"].is_array(),
            _ => true,
        }
    }
    pub fn records(&self, chapter: Chapter) -> Result<Vec<Value>, String> {
        let mut base: Vec<Value> = serde_json::from_str(include_str!("../../../campaign.json"))
            .map_err(|e| e.to_string())?;
        if base.len() != 4 || !self.available(chapter) {
            return Err("缺少经营回放".into());
        }
        let records = match chapter {
            Chapter::Original => base,
            Chapter::Authors(a, j) => self.data["authors"][a][j]["replay"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            Chapter::Gain => self.data["gain"].as_array().cloned().unwrap_or_default(),
            Chapter::Learn => self.data["learning"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            Chapter::Setback => self.data["setback"].as_array().cloned().unwrap_or_default(),
            Chapter::Duel => vec![base.remove(3), self.data["final"].clone()],
            Chapter::Race => {
                base[3] = self.data["final"].clone();
                base
            }
        };
        if records.len() != if chapter.pair() { 2 } else { 4 }
            || records.iter().any(|v| {
                v["config"] != records[0]["config"]
                    || v["goal"] != records[0]["goal"]
                    || v["config"]["version"] != "operations-demo-v2"
                    || v["config"]["horizon"] != 960
                    || v["rows"].as_array().is_none_or(|r| {
                        r.len() != 49 || r.iter().enumerate().any(|(i, x)| x["tick"] != i * 20)
                    })
                    || v["rows"][48]["cost"] != v["summary"]["cost"]
                    || v["rows"][48]["count"] != v["summary"]["count"]
            })
        {
            return Err("对照组场景、进度或终局不一致".into());
        }
        Ok(records)
    }

    fn verdict(&self) -> &'static str {
        match self.data["status"].as_str() {
            Some("overall") => "试玩版整体交付有改善",
            Some("E3") => "仅在复杂环境复验出优势",
            Some("exploratory") => "探索性对照   ·   服务指纹有变化",
            Some("unproven") => "尚未证实稳定提升",
            _ => "开发局精选   ·   盲测未完成",
        }
    }

    fn show_workshop(&mut self, ctx: &egui::Context) {
        let mut show = self.workshop;
        egui::Window::new("AI 如何改版")
            .open(&mut show)
            .default_size(vec2(640., 570.))
            .vscroll(true)
            .show(ctx, |ui| self.workshop_content(ui));
        self.workshop = show;
    }

    fn workshop_content(&self, ui: &mut egui::Ui) {
        let Some(steps) = self.data["steps"].as_array() else {
            return;
        };
        ui.strong("搬到新场地后，第一位 AI 作者连续接手六轮任务");
        ui.label("旧工具 → 试玩 → 查找现场证据 → 编写程序 → 同条件再试 → 选择版本");
        ui.add_space(4.);
        egui::Grid::new("campus_growth")
            .striped(true)
            .min_col_width(55.)
            .show(ui, |ui| {
                for k in [
                    "任务",
                    "目标",
                    "试玩",
                    "编写工具",
                    "选择",
                    "版本",
                    "调用",
                    "费用上界",
                ] {
                    ui.strong(k);
                }
                ui.end_row();
                for row in steps {
                    ui.label(format!("第 {} 轮", row["review"]));
                    ui.label(if row["goal"] == "count" {
                        "多交付"
                    } else {
                        "早达标"
                    });
                    ui.label(format!("{} 局", row["trials"]));
                    let tools = row["published"]["tool"].as_u64().unwrap_or_default();
                    ui.label(format!("{tools} 份"));
                    let choice = match row["change"].as_str() {
                        Some("change") => "改版",
                        Some("rollback") => "回退",
                        _ => "保留",
                    };
                    ui.colored_label(MINT, choice);
                    ui.label(
                        row["version"]
                            .as_str()
                            .and_then(|s| s.get(..8))
                            .unwrap_or("—"),
                    );
                    ui.label(format!("{} 次", row["calls"]));
                    ui.label(format!(
                        "¥ {:.3}",
                        row["charge"].as_f64().unwrap_or_default() / 1e6
                    ));
                    ui.end_row();
                }
            });
        ui.separator();
        ui.strong("六轮中的主要改动   ·   据程序和开发记录整理");
        for step in steps {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MINT, format!("第 {} 轮", step["review"]));
                ui.label(step["caption"].as_str().unwrap_or_default());
            });
        }
        ui.separator();
        ui.colored_label(GOLD, "第一轮的取舍   ·   同一条件下重新试玩两版");
        for key in ["observation", "change"] {
            ui.label(self.data[key].as_str().unwrap_or_default());
        }
        ui.separator();
        let n = |k: &str| {
            steps
                .iter()
                .map(|v| v[k].as_u64().unwrap_or_default())
                .sum::<u64>()
        };
        let count = |k: &str, v: &str| {
            steps
                .iter()
                .map(|r| r[k][v].as_u64().unwrap_or_default())
                .sum::<u64>()
        };
        ui.label(format!(
            "发布经验 {} 条   /   跨轮取回经验 {} 次   /   新技能 {} 份   /   实际执行 {} 次",
            count("published", "experience"),
            count("retrieved", "experience"),
            count("published", "skill"),
            n("uses")
        ));
        ui.label(format!(
            "相机取图 {} 次   /   累计 {} tokens",
            n("photos"),
            n("tokens")
        ));
        ui.weak("检索按每轮去重。执行不代表带来收益，迁移效果请看盲测。");
    }
    fn show_results(&mut self, ctx: &egui::Context) {
        let mut show = self.results;
        egui::Window::new("陌生任务  /  盲测成绩")
            .open(&mut show)
            .default_size(vec2(680., 654.))
            .vscroll(true)
            .show(ctx, |ui| {
                ui.heading(self.verdict());
                let blind = &self.data["blind"];
                ui.label(format!(
                    "主试验 {} 局   ·   20 个留出种子   ·   3 位 AI 作者",
                    blind["rows"]
                ));
                if self.data["status"] == "exploratory" {
                    let interrupted = &self.data["interruption"];
                    let cost = interrupted["charge"].as_f64().unwrap_or_default() / 1e6;
                    let bill = self.data["development"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                        .filter_map(|r| r["charge"].as_f64())
                        .sum::<f64>()
                        / 1e6;
                    ui.label("模型名相同。服务指纹变化后，静态组从原始工具重新开发。");
                    ui.label(format!(
                        "费用上界 ¥{:.2}，含中断 {} 次调用 ¥{cost:.2}。未做确认性复验。",
                        bill + cost,
                        interrupted["calls"]
                    ));
                }
                ui.separator();
                ui.colored_label(
                    MINT,
                    "两种经营目标分别计分    ·    每局平均值，未达标首达记 961 拍",
                );
                egui::ScrollArea::horizontal()
                    .id_salt("campus_results")
                    .show(ui, |ui| {
                        egui::Grid::new("both_goals")
                            .striped(true)
                            .min_col_width(71.)
                            .show(ui, |ui| {
                                for k in [
                                    "管理方式",
                                    "多交付",
                                    "首达拍",
                                    "成本",
                                    "早达标",
                                    "达标数",
                                    "成本",
                                ] {
                                    ui.strong(k);
                                }
                                ui.end_row();
                                for (k, title) in [
                                    ("A", "默认派工"),
                                    ("B", "按推荐"),
                                    ("C", "滚动规划"),
                                    ("old", "旧工具"),
                                    ("static", "静态开发"),
                                    ("play", "试玩改进"),
                                ] {
                                    ui.label(title);
                                    for (g, keys) in [
                                        ("count", ["count", "first", "cost"]),
                                        ("first", ["first", "count", "cost"]),
                                    ] {
                                        let row = &blind["means"][format!("{g}/{k}")];
                                        for (index, key) in keys.iter().enumerate() {
                                            let x = row[*key].as_f64().unwrap_or_default();
                                            if index == 0 {
                                                let unit = if g == "count" { "个" } else { "拍" };
                                                ui.colored_label(MINT, format!("{x:.2} {unit}"));
                                            } else {
                                                ui.label(format!("{x:.2}"));
                                            }
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                if self.data["development"].is_object() {
                    ui.separator();
                    ui.colored_label(MINT, "各作者到期达标数   /   4 个项目");
                    for i in 1..=3 {
                        let counts = ["old", "static", "play"].map(|key| {
                            blind["author_counts"][format!("{i}-{key}")]
                                .as_f64()
                                .unwrap_or_default()
                        });
                        let dev = &self.data["development"][format!("{i}-static")];
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "作者 {i}     旧工具 {:.2}    静态 {:.2}    试玩 {:.2}",
                                counts[0], counts[1], counts[2]
                            ));
                            if dev["budget_stop"] == true {
                                ui.colored_label(GOLD, "静态第六轮已部署，预算不足以继续总结");
                            }
                        });
                    }
                }
                ui.separator();
                let reference=blind["means"]["count/C"]["cost"].as_f64().unwrap_or_default();
                if reference>0. && let Some(cost)=blind["means"]["count/play"]["cost"].as_f64() {
                    ui.colored_label(MINT,format!(
                        "到期目标    试玩版相对滚动规划的游戏成本变化    {:+.1}%",
                        (cost/reference-1.)*100.
                    ));
                }
                if let Some(rejected)=blind["rejected"].as_object() {
                    let total=|s:&str|rejected.iter().filter(|(k,_)|k.starts_with(s)).filter_map(|(_,n)|n.as_u64()).sum::<u64>();
                    ui.label(format!("每组 540 局中被拒的决策窗口    旧工具 {}    静态 {}    试玩 {}",
                        total("old/"),total("static/"),total("play/")));
                    if let (Some(stock),Some(edit))=(rejected.get("old/inventory"),rejected.get("play/unavailable")) {
                        ui.label(format!("旧工具有 {stock} 次周转件不足，试玩版有 {edit} 次改派目标不存在或已开工。"));
                    }
                }
                ui.strong("试玩版到期交付增量   ·   95% 区间");
                for (k, caption) in [("old", "旧工具"), ("static", "静态开发"), ("C", "滚动规划")]
                {
                    let r = &blind["comparisons"][format!("count/all/{k}")];
                    let num = |v: &Value| v.as_f64().unwrap_or_default();
                    ui.label(format!(
                        "相对{caption}     {:+.3}     [{:+.3}, {:+.3}]",
                        num(&r["mean"]),
                        num(&r["ci"][0]),
                        num(&r["ci"][1])
                    ));
                }
                if blind["replication"].is_object() {
                    ui.strong("复杂环境 E3   ·   另 20 个种子，720 局复验");
                    for (k, caption) in [("old", "旧工具"), ("static", "静态开发")] {
                        let r = &blind["replication"][k];
                        ui.label(format!(
                            "相对{caption}    {:+.3}    [{:+.3}, {:+.3}]",
                            r["mean"].as_f64().unwrap_or_default(),
                            r["ci"][0].as_f64().unwrap_or_default(),
                            r["ci"][1].as_f64().unwrap_or_default()
                        ));
                    }
                }
                ui.weak("按种子配对重抽。结论仅限本游戏、这批作者和设施条件。");
            });
        self.results = show;
    }
}

fn different_commands(a: &Value, b: &Value) -> bool {
    ["add", "edit", "cancel"].iter().any(|k| {
        a["plan"][*k]
            .as_array()
            .into_iter()
            .flatten()
            .ne(b["plan"][*k].as_array().into_iter().flatten())
    })
}

fn first_hit(row: &Value) -> String {
    row["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| p["history"].as_array().into_iter().flatten())
        .filter(|e| e["ok"] == true)
        .filter_map(|e| e["tick"].as_u64())
        .min()
        .map_or_else(|| "—".to_string(), |n| n.to_string())
}

pub(super) fn progress(row: &Value, cost: &Value) -> String {
    format!(
        "达标 {}/4    首达 {}    成本 {cost}",
        row["count"],
        first_hit(row)
    )
}

fn order(s: &Value, first: bool) -> (i64, i64, i64) {
    let n = |k: &str| s[k].as_i64().unwrap_or_default();
    if first {
        (n("first"), -n("count"), n("cost"))
    } else {
        (-n("count"), n("unachieved"), n("cost"))
    }
}

impl Viewer {
    pub(super) fn change_chapter(&mut self, c: Chapter) -> Result<(), String> {
        let records = self.story.records(c)?;
        let next = Self::make_lanes(records)?;
        self.lanes = next;
        self.story.chapter = c;
        self.story.results = false;
        self.story.workshop = false;
        self.focus = None;
        self.tab = 0;
        self.tick = 0;
        self.fraction = 0.;
        self.last = 0.;
        self.err = None;
        self.playing = true;
        self.rate = if c.pair() { 32 } else { 16 };
        Ok(())
    }

    pub(super) fn chapters(&mut self, ui: &mut egui::Ui) {
        use Chapter::*;
        ui.horizontal_wrapped(|ui| {
            let authors = match self.story.chapter {
                current @ Authors(..) => current,
                _ => Authors(1, 2),
            };
            for c in [Learn, Duel, Race, Gain, Setback, Original, authors] {
                if self.story.available(c)
                    && ui
                        .selectable_label(c == self.story.chapter, c.caption())
                        .clicked()
                    && let Err(e) = self.change_chapter(c)
                {
                    self.err = Some(e);
                    self.playing = false;
                }
            }
            if ui.button("AI 如何改版").clicked() {
                self.playing = false;
                self.story.workshop = true;
                self.story.results = false;
            }
            if self.story.data["blind"].is_object() && ui.button("盲测成绩").clicked() {
                self.playing = false;
                self.story.results = true;
                self.story.workshop = false;
            }
            ui.colored_label(GOLD, self.story.verdict());
        });
        let c = self.story.chapter;
        if c.pair() && self.focus.is_none() {
            let data = &self.story.data;
            let at = match c {
                Learn => data["divergence"].as_u64(),
                Duel => data["comparison"].as_u64(),
                _ => self.lanes[0].record["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(self.lanes[1].record["rows"].as_array().unwrap())
                    .find(|(a, b)| different_commands(a, b))
                    .and_then(|(a, _)| a["tick"].as_u64()),
            };
            ui.horizontal_wrapped(|ui| {
                if let Some(t) = at {
                    if ui.button(format!("首次分歧   第 {t} 拍")).clicked() {
                        self.playing = false;
                        self.seek(t);
                    }
                } else {
                    ui.label("两版生效命令相同");
                }
                let diagnostic = if let Authors(author, case) = c {
                    let mut next=c;
                    ui.label("公开精选");
                    for a in 0..3 {
                        if ui.selectable_label(a==author,format!("作者 {}",a+1)).clicked() {
                            next=Authors(a,case);
                        }
                    }
                    for id in [2,7] {
                        let seed=&self.story.data["authors"][author][id]["seed"];
                        if ui.selectable_label(id==case,format!("第 {seed} 局")).clicked() {
                            next=Authors(author,id);
                        }
                    }
                    if next!=c {
                        // Preserve the shared clock when comparing authors on the same game.
                        let (tick,playing,rate)=(self.tick,self.playing,self.rate);
                        if let Err(e)=self.change_chapter(next) {
                            self.err=Some(e);
                            self.playing=false;
                        } else if matches!(next,Authors(_,id) if id==case) {
                            self.rate=rate;
                            self.seek(tick);
                            self.playing=playing && self.err.is_none();
                        }
                        return;
                    }
                    &self.story.data["authors"][author]
                } else {
                    ui.label(if c == Learn {
                        "第 1 轮复盘   ·   试玩 2 / 3   ·   同一组随机条件"
                    } else if c == Duel {
                        "公开复赛   ·   相同开局与外部目标"
                    } else {
                        "公开精选   ·   第 72–83 局中首个同方向案例"
                    });
                    &self.story.data["public_cases"]
                };
                if c!=Learn && let Some(cases)=diagnostic.as_array() {
                    let more = cases.iter().filter(|r| r["after"]["count"].as_i64()>r["before"]["count"].as_i64()).count();
                    let less = cases.iter().filter(|r| r["after"]["count"].as_i64()<r["before"]["count"].as_i64()).count();
                    let total = |k:&str| cases.iter().filter_map(|r| r[k]["count"].as_u64()).sum::<u64>();
                    let before=total("before");
                    let after=total("after");
                    if !matches!(c,Authors(..)){
                        ui.label(format!("第 {} 局",self.lanes[0].record["config"]["seed"]));
                    }
                    ui.label(format!("{} 局合计 {before} → {after}    /    多交 {more} 局，少交 {less} 局，持平 {} 局",cases.len(),cases.len()-more-less));
                }
                if ui.button("查看终局").clicked() {
                    self.seek(self.end);
                }
            });
        }
        if self.tick == self.end && self.focus.is_none() {
            let first = self.lanes[0].record["goal"] == "first";
            let mut ranking: Vec<_> = self
                .lanes
                .iter()
                .map(|l| (order(&l.record["summary"], first), name(&l.record)))
                .collect();
            ranking.sort_by_key(|(k, _)| *k);
            let mut s = String::new();
            for (i, (k, title)) in ranking.iter().enumerate() {
                if i > 0 {
                    s.push_str(if *k == ranking[i - 1].0 {
                        "  =  "
                    } else {
                        "  ›  "
                    });
                }
                s.push_str(title);
            }
            ui.colored_label(MINT, format!("终局    {s}"));
            ui.label(if first {
                "先比首达时间，再比交付数、成本。"
            } else {
                "先比交付数，再比累计未达标时间、成本。"
            });
        }
    }

    pub(super) fn pair_scene(&mut self, ui: &mut egui::Ui, rect: egui::Rect, now: f64, dt: f32) {
        let stacked = rect.width() < 790.;
        let space = if stacked {
            vec2(rect.width(), rect.height() / 2.)
        } else {
            vec2(rect.width() / 2., rect.height())
        };
        let story = &self.story;
        let tall = space.y > 300.;
        let band = if tall {
            if story.chapter == Chapter::Learn {
                93.
            } else {
                66.
            }
        } else {
            0.
        };
        for (i, l) in self.lanes.iter_mut().enumerate() {
            let offset = if stacked {
                vec2(0., space.y)
            } else {
                vec2(space.x, 0.)
            };
            let area = egui::Rect::from_min_size(rect.min + offset * i as f32, space).shrink(4.);
            let mut map = area;
            map.max.y -= band;
            if l.draw(ui, map, self.tick, now, dt, false) {
                self.focus = Some(i);
                self.tab = 2;
            }
            if !tall {
                continue;
            }
            let mut card = area;
            card.min.y = map.max.y + 5.;
            ui.painter().rect_filled(card, 6., CARD);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card.shrink(9.)), |ui| {
                ui.set_clip_rect(card);
                let k = self.tick as usize / 20;
                let rows = l.record["rows"].as_array().unwrap();
                let last = rows[..=k].iter().rev().find(|row| {
                    ["add", "edit", "cancel"]
                        .iter()
                        .any(|key| row["plan"][*key].as_array().is_some_and(|v| !v.is_empty()))
                });
                if let Some(r) = last {
                    let n = |key: &str| r["plan"][key].as_array().map_or(0, Vec::len);
                    ui.colored_label(
                        l.tint,
                        format!(
                            "第 {} 拍    新开 {}   调整 {}   取消 {}",
                            r["tick"],
                            n("add"),
                            n("edit"),
                            n("cancel")
                        ),
                    );
                } else {
                    ui.label("尚无生效安排");
                }
                if story.chapter == Chapter::Learn {
                    if self.tick == self.end {
                        let lanes = &story.data["learning"];
                        let delta = |key: &str| {
                            lanes[1]["summary"][key].as_i64().unwrap_or_default()
                                - lanes[0]["summary"][key].as_i64().unwrap_or_default()
                        };
                        if i == 0 {
                            ui.label(format!(
                                "首达时间变化 {:+} 拍    /    成本变化 {:+} 点",
                                delta("first"),
                                delta("cost")
                            ));
                        } else {
                            ui.label(format!(
                                "交付变化 {:+} 个项目。AI 保留了这个版本继续试玩。",
                                delta("count")
                            ));
                        }
                    } else {
                        ui.label(
                            story.data[if i == 0 { "observation" } else { "change" }]
                                .as_str()
                                .unwrap_or_default(),
                        );
                    }
                }
                ui.label(facts(l, self.tick));
            });
        }
    }
    pub(super) fn results(&mut self, ctx: &egui::Context) {
        self.story.show_results(ctx);
        self.story.show_workshop(ctx);
    }
}

// A fact is visible only once the host's frame has delivered it.
fn facts(lane: &Lane, tick: u64) -> String {
    let rows = lane.record["rows"].as_array().unwrap();
    let frame = &rows[tick as usize / 20];
    let reported = frame["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|p| p["history"].as_array().into_iter().flatten());
    let latest = reported.max_by_key(|r| r["tick"].as_u64());
    let wait = &lane.session.observe()["stats"]["blocked"]["dependency"];
    let waiting = wait.as_u64().unwrap_or_default();
    if let Some(e) = latest {
        format!(
            "最新反馈   第 {} 拍  {} {}    /    前置等待累计 {waiting} 人拍",
            e["tick"],
            e["id"].as_str().unwrap_or_default(),
            if e["ok"] == true {
                "达标"
            } else {
                "未达标"
            }
        )
    } else {
        format!("等待首份报告    /    前置等待累计 {waiting} 人拍")
    }
}

pub(super) fn activity(ui: &mut egui::Ui, lane: &Lane) {
    ui.separator();
    ui.strong("最近的现场记录");
    let mut count = 0;
    for e in lane.session.actions().iter().rev().take(36) {
        let action = &e["action"];
        let key = action["kind"].as_str().unwrap_or_default();
        let task = e["id"].as_str().unwrap_or_default();
        let worker = action["worker_id"]
            .as_u64()
            .map_or_else(String::new, |n| format!("{n} 号  "));
        let what = match key {
            "move_worker" => format!(
                "走向 ({}, {})",
                action["destination"]["x"], action["destination"]["y"]
            ),
            "pickup_sample" => "取件".into(),
            "load_chamber" => format!("装入设备 {}", action["station_id"]),
            "take_from_run" => "设备取回".into(),
            "place_sample" => "送回柜位".into(),
            _ if e["returned"].is_number() => format!("归还周转件 {}", e["returned"]),
            _ if e.get("recall").is_some() => "召回".into(),
            _ if e.get("seat").is_some() => "前往休息区".into(),
            _ => continue,
        };
        ui.label(format!("第 {} 拍    {task}    {worker}{what}", e["tick"]));
        count += 1;
    }
    if count == 0 {
        ui.label("暂无动作");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_chapter_requires_both_comparisons() {
        let story = Story::load().unwrap();
        let blind = &story.data["blind"];
        let proof = if blind.is_null() {
            "pending"
        } else {
            assert_eq!(blind["rows"], 4320);
            if story.data["interruption"].is_object() {
                assert_eq!(story.data["status"], "exploratory");
                assert!(blind["replication"].is_null());
                assert_eq!(story.data["development"].as_object().unwrap().len(), 6);
                assert_eq!(blind["author_counts"].as_object().unwrap().len(), 9);
                for r in story.data["development"].as_object().unwrap().values() {
                    let expected = if r["budget_stop"] == true { 5 } else { 6 };
                    assert_eq!(r["reviews"], expected);
                }
                assert!(story.chapter == Chapter::Original);
                return;
            }
            let better = |group: &str| {
                ["old", "static"].into_iter().all(|k| {
                    blind["comparisons"][format!("count/{group}/{k}")]["ci"][0]
                        .as_f64()
                        .unwrap()
                        > 0.
                })
            };
            if better("all") {
                assert!(blind["replication"].is_null());
                "overall"
            } else if better("E3") {
                let limits =
                    ["old", "static"].map(|k| blind["replication"][k]["ci"][0].as_f64().unwrap());
                if limits.iter().all(|x| *x > 0.) {
                    "E3"
                } else {
                    "unproven"
                }
            } else {
                assert!(blind["replication"].is_null());
                "unproven"
            }
        };
        assert_eq!(story.data["status"], proof);
        let expected = if matches!(proof, "overall" | "E3") {
            Chapter::Learn
        } else {
            Chapter::Original
        };
        assert!(story.chapter == expected);
    }

    #[test]
    fn story_replays_all_windows() {
        let mut viewer = Viewer::open().unwrap();
        assert!(!different_commands(
            &serde_json::json!({"plan":{"tick":0}}),
            &serde_json::json!({"plan":{"tick":0,"add":[],"edit":[],"cancel":[]}})
        ));
        for c in [
            Chapter::Learn,
            Chapter::Original,
            Chapter::Duel,
            Chapter::Race,
            Chapter::Setback,
            Chapter::Gain,
            Chapter::Authors(0, 2),
            Chapter::Authors(1, 2),
            Chapter::Authors(2, 2),
            Chapter::Authors(0, 7),
            Chapter::Authors(1, 7),
            Chapter::Authors(2, 7),
        ] {
            if !viewer.story.available(c) {
                continue;
            }
            viewer.change_chapter(c).unwrap();
            for t in (0..=960).step_by(20) {
                viewer.seek(t);
                assert!(viewer.err.is_none(), "{:?}", viewer.err);
                for l in &viewer.lanes {
                    assert_eq!(
                        l.record["rows"][t as usize / 20]["cost"],
                        l.session.observe()["cost"]
                    );
                }
            }
            viewer.seek(40);
            assert!(viewer.err.is_none());
        }
        viewer.change_chapter(Chapter::Learn).unwrap();
        assert_eq!(viewer.lanes.len(), 2);
        let mut bad = viewer.story.data.clone();
        bad["learning"][1]["config"]["seed"] = serde_json::json!(0);
        viewer.story.data = bad;
        assert!(viewer.change_chapter(Chapter::Learn).is_err());
    }
}
