//! Exhibition only. Neither the management desk nor its sensor feed is used here.
use super::{MapCamera, TasksUiState, VisualStateTracker, WorldView, egui};
use crate::{art, camera::CameraProjection};
use egui::{Align2, Color32, FontId, RichText, vec2};
use sim_operations::LabTour;

const MINT: Color32 = Color32::from_rgb(124, 226, 203);
const GOLD: Color32 = Color32::from_rgb(255, 207, 115);
const INK: Color32 = Color32::from_rgb(15, 30, 38);

pub(super) struct Spectator {
    session: LabTour,
    camera: MapCamera,
    visuals: VisualStateTracker,
    last: Option<f64>,
    fraction: f32,
    speed: u32,
    running: bool,
    log: bool,
    labels: bool,
    error: Option<String>,
}

impl Spectator {
    pub(super) fn open() -> Result<Self, String> {
        Ok(Self {
            session: LabTour::open()?,
            camera: MapCamera::default(),
            visuals: VisualStateTracker::default(),
            last: None,
            fraction: 0.,
            speed: 8,
            running: true,
            log: false,
            labels: true,
            error: None,
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn seek_for_smoke(&mut self, tick: u64) {
        self.running = false;
        for _ in 0..tick {
            self.session.step().unwrap();
        }
    }

    fn step(&mut self) {
        if let Err(err) = self.session.step() {
            self.error = Some(err);
            self.running = false;
        }
        if self.session.finished() {
            self.running = false;
        }
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, now: f64, hidden: bool) -> bool {
        let elapsed = self
            .last
            .replace(now)
            .map_or(0., |v| (now - v).clamp(0., 0.15) as f32);
        if hidden {
            self.last = None;
            return false;
        }
        if self.running {
            self.fraction += elapsed * self.speed as f32;
            while self.fraction >= 1. && self.running {
                self.step();
                self.fraction -= 1.;
            }
        }
        let mut exit = false;
        egui::TopBottomPanel::top("lab10_controls").show(ctx, |ui| {
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                exit = ui.button("返回主菜单").clicked();
                ui.label(RichText::new("十人实验室").size(21.).strong().color(MINT));
                ui.label("虚构工单演示");
                ui.separator();
                if self.session.finished() || self.error.is_some() {
                    if ui.button("重新观看").clicked() {
                        match Self::open() {
                            Ok(fresh) => *self = fresh,
                            Err(e) => self.error = Some(e),
                        }
                    }
                } else {
                    if ui
                        .button(if self.running { "暂停" } else { "继续" })
                        .clicked()
                    {
                        self.running = !self.running;
                    }
                    if ui.button("单步").clicked() {
                        self.running = false;
                        self.fraction = 0.;
                        self.step();
                    }
                }
                for speed in [4, 8, 24, 64] {
                    ui.selectable_value(&mut self.speed, speed, format!("{speed} 拍/秒"));
                }
                if ui.button("全景").clicked() {
                    self.camera.reset_instant();
                }
                ui.toggle_value(&mut self.labels, "标注");
                ui.toggle_value(&mut self.log, "回执记录");
            });
            ui.add_space(5.);
        });
        let status = self.session.observe();
        let reports = status["reports"].as_array().unwrap();
        let delivered = self.session.deliveries().count();
        let on_time = self
            .session
            .deliveries()
            .filter(|(_, at, due)| at <= due)
            .count();
        egui::TopBottomPanel::bottom("lab10_status").show(ctx, |ui| {
            ui.add_space(7.);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MINT, format!("第 {} 拍", status["tick"]));
                if self.session.finished() {
                    ui.label("已结束");
                }
                ui.label(format!("项目交付 {delivered}    按时 {on_time}"));
                ui.separator();
                if let Some(r) = reports.last() {
                    ui.colored_label(if r["ok"] == true { MINT } else { GOLD }, receipt(r));
                } else {
                    ui.label("等待首份回执");
                }
                if let Some(err) = &self.error {
                    ui.colored_label(GOLD, err);
                }
                ui.weak("滚轮缩放 · 拖动地图");
            });
            ui.add_space(7.);
        });
        if self.log {
            egui::Window::new("已送达的回执")
                .open(&mut self.log)
                .default_width(316.)
                .vscroll(true)
                .show(ctx, |ui| {
                    for (name, at, due) in self.session.deliveries() {
                        ui.colored_label(
                            if at <= due { MINT } else { GOLD },
                            format!("{name}   第 {at} 拍   截止 {due}"),
                        );
                    }
                    ui.separator();
                    for r in reports.iter().rev() {
                        ui.label(receipt(r));
                    }
                });
        }
        let mut view = self.session.floor();
        view.paused = !self.running;
        let dt = if self.running { elapsed } else { 0. };
        self.visuals
            .step_visuals(&view, self.fraction.min(1.), now, dt);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(INK))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                let over_ui = !ui.rect_contains_pointer(area);
                if self
                    .camera
                    .update_in(ctx, area, view.room, over_ui, true, elapsed)
                {
                    ctx.request_repaint();
                }
                let proj = self.camera.projection_in(area, view.room);
                let painter = ui.painter_at(area);
                art::draw_world(
                    &painter,
                    &view,
                    &self.visuals,
                    &proj,
                    None,
                    None,
                    &TasksUiState::default(),
                    now,
                    self.fraction.min(1.),
                );
                if self.labels {
                    self.annotate(&painter, &view, &proj);
                }
            });
        if self.running {
            ctx.request_repaint();
        }
        exit
    }

    fn annotate(&self, p: &egui::Painter, view: &WorldView, proj: &CameraProjection) {
        let tag = |at, text: &str, color| {
            let font = FontId::proportional((proj.cell_px * 0.52).clamp(12., 18.));
            let galley = p.layout_no_wrap(text.into(), font, color);
            let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
            p.rect_filled(rect.expand2(vec2(5., 2.)), 4., INK);
            p.galley(rect.min, galley, color);
        };
        for room in &view.rooms {
            if !view
                .stations
                .iter()
                .any(|s| room.cells.contains(&s.footprint_pos))
            {
                continue;
            }
            let Some(min) = room.cells.iter().map(|c| c.x).min() else {
                continue;
            };
            let max = room.cells.iter().map(|c| c.x).max().unwrap();
            let row = room.cells.iter().map(|c| c.y);
            let first = row.clone().min().unwrap();
            let y = if first == 0 {
                first
            } else {
                row.max().unwrap()
            };
            let at = vec2((min + max + 1) as f32 / 2., y as f32 + 0.5);
            tag(proj.world_to_screen(at), &room.name, MINT);
        }
        for worker in &view.workers {
            if let Some(pawn) = self.visuals.pawn(worker.id)
                && let Some(id) = worker.carried_sample
                && let Some(item) = view.samples.iter().find(|s| s.id == id)
            {
                let at = proj.world_to_screen(pawn.tweened_pos - vec2(0., 0.94));
                tag(at, &item.name, GOLD);
            }
        }
    }
}

fn receipt(r: &serde_json::Value) -> String {
    let state = if r["ok"] == true {
        "通过"
    } else {
        "未通过"
    };
    format!(
        "第 {} 拍   {}   {state}",
        r["tick"],
        r["id"].as_str().unwrap()
    )
}
