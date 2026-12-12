use super::{SelectedTarget, Session, shell_management::worker_status};
use eframe::egui::{self, Align2, Color32, Rect, Stroke, vec2};
use sim_core::{WorkerRole, WorkerView, WorldView};

#[derive(Default, PartialEq, Clone, Copy)]
pub(super) enum Roster {
    #[default]
    Closed,
    All,
    Role(WorkerRole),
    Waiting,
}

fn waiting(view: &WorldView, w: &WorkerView) -> bool {
    w.recovery.is_some() || view.wait_queue.iter().any(|r| r.worker_id == w.id)
}

impl Roster {
    pub(super) fn close(&mut self) -> bool {
        std::mem::take(self) != Self::Closed
    }

    fn toggle(&mut self, ui: &mut egui::Ui, mode: Self, label: &str, count: usize) {
        let text = egui::RichText::new(format!("{label}  {count}"))
            .color(if *self == mode { COPPER } else { IVORY })
            .size(13.);
        if ui.selectable_label(*self == mode, text).clicked() {
            *self = if *self == mode { Self::Closed } else { mode };
        }
    }
}

const IVORY: Color32 = Color32::from_rgb(246, 230, 196);
const COPPER: Color32 = Color32::from_rgb(236, 170, 97);

impl Session {
    pub(super) fn roster_bar(&mut self, ctx: &egui::Context, view: &WorldView, now: f64) -> bool {
        if view.workers.len() < 2 {
            return false;
        }
        let mut groups: Vec<(WorkerRole, usize)> = vec![];
        for w in &view.workers {
            if let Some(g) = groups.iter_mut().find(|g| g.0 == w.role) {
                g.1 += 1;
            } else {
                groups.push((w.role, 1));
            }
        }
        let width = (ctx.screen_rect().width() - 338.).clamp(280., 738.);
        let area = egui::Area::new("personnel-strip".into())
            .anchor(Align2::CENTER_TOP, [0., 34.])
            .default_size(vec2(width + 16., ctx.screen_rect().height() * 0.45))
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(21, 43, 46))
                    .rounding(5.)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(134, 118, 92)))
                    .inner_margin(6.)
                    .show(ui, |ui| {
                        if self.interaction.panel.is_some() || self.interaction.moving.is_some() {
                            ui.disable();
                        }
                        ui.spacing_mut().item_spacing = vec2(3., 4.);
                        ui.spacing_mut().button_padding.x = 3.;
                        ui.set_width(width);
                        ui.horizontal_wrapped(|ui| {
                            self.roster
                                .toggle(ui, Roster::All, "全员", view.workers.len());
                            ui.separator();
                            for &(role, count) in &groups {
                                self.roster
                                    .toggle(ui, Roster::Role(role), role.label_cn(), count);
                            }
                            ui.separator();
                            self.roster.toggle(
                                ui,
                                Roster::Waiting,
                                "等待",
                                view.workers.iter().filter(|w| waiting(view, w)).count(),
                            );
                        });
                        if self.roster == Roster::Closed {
                            return;
                        }
                        ui.separator();
                        let filter = self.roster;
                        let members = view
                            .workers
                            .iter()
                            .filter(|w| match filter {
                                Roster::Role(r) => w.role == r,
                                Roster::Waiting => waiting(view, w),
                                _ => true,
                            })
                            .collect::<Vec<_>>();
                        if members.is_empty() {
                            ui.label("暂无排队或等待恢复的人员");
                        }
                        egui::ScrollArea::vertical()
                            .min_scrolled_height(175.)
                            .max_height(ctx.screen_rect().height() * 0.34)
                            .show(ui, |ui| {
                                let cols = (width / 34.).floor() as usize;
                                let tile = (width / cols as f32 - 2.).min(46.);
                                for row in members.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 1.;
                                        for &w in row {
                                            self.person(ui, view, w, tile, now);
                                        }
                                    });
                                }
                            });
                    });
            });
        ctx.pointer_hover_pos()
            .is_some_and(|p| area.response.rect.contains(p))
    }

    fn person(&mut self, ui: &mut egui::Ui, v: &WorldView, w: &WorkerView, width: f32, now: f64) {
        let (r, res) = ui.allocate_exact_size(vec2(width, width + 15.), egui::Sense::click());
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|s| s.worker_ids().contains(&w.id));
        let p = ui.painter();
        let face = Rect::from_min_size(r.min, vec2(width, width)).shrink(1.);
        crate::art::people::portrait(p, face, w);
        if selected || res.hovered() {
            p.rect_stroke(face, 3., (1.6, COPPER));
        }
        if waiting(v, w) {
            p.circle_filled(face.right_top() + vec2(-5., 5.), 3., COPPER);
        }
        let name: String = w
            .name
            .chars()
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        p.text(
            r.center_bottom(),
            Align2::CENTER_BOTTOM,
            name,
            egui::FontId::proportional(10.),
            IVORY,
        );
        if res.clicked() {
            self.select(
                Some(SelectedTarget::Worker(w.id)),
                ui.input(|i| i.modifiers.shift),
                now,
            );
        }
        if res.double_clicked() {
            self.camera.focus_grid_pos(w.pos, v.room);
            self.camera.zoom = 2.2;
            self.roster.close();
        }
        let state = if waiting(v, w) {
            "等待"
        } else {
            worker_status(w)
        };
        res.on_hover_text(format!(
            "{} · {} · {}\n单击选择，双击定位",
            w.name,
            state,
            v.room_at(w.pos).map_or("门口", |r| r.name.as_str())
        ));
    }
}
