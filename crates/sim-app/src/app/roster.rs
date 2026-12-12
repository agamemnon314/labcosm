use super::{HudAction, SelectedTarget, Session, shell_management::worker_status};
use crate::tween::waiting;
use eframe::egui::{self, Align2, Color32, Rect, vec2};
use sim_core::{WorkerRole, WorkerView, WorldView};

#[derive(Default, PartialEq, Clone, Copy)]
pub(super) enum Roster {
    #[default]
    Closed,
    All,
    Role(WorkerRole),
    Waiting,
}

impl Roster {
    pub(super) fn close(&mut self) -> bool {
        std::mem::take(self) != Self::Closed
    }

    fn label(self) -> &'static str {
        match self {
            Self::Closed | Self::All => "全员",
            Self::Role(r) => r.label_cn(),
            Self::Waiting => "等待",
        }
    }

    fn includes(self, v: &WorldView, w: &WorkerView) -> bool {
        match self {
            Self::Closed | Self::All => true,
            Self::Role(r) => w.role == r,
            Self::Waiting => waiting(v, w),
        }
    }
}

/// One group per lab. Last rows are centred independently.
#[derive(Debug)]
struct Layout {
    columns: usize,
    scale: f32,
}
impl Layout {
    fn fit(width: f32, n: usize) -> Self {
        let room = (width - 520.).max(width * 0.48).max(1.);
        let mut scale = 1.;
        loop {
            let columns = (room / (72. * scale)).floor().max(1.) as usize;
            let rows = if scale > 0.58 {
                1
            } else if scale > 0.42 {
                2
            } else {
                3
            };
            if n <= columns * rows || scale <= 0.32 {
                return Self { columns, scale };
            }
            scale *= 0.95;
        }
    }
}

impl Session {
    fn roster_filter(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        actions: &mut Vec<HudAction>,
    ) -> bool {
        let a = egui::Area::new("staff_filter".into())
            .anchor(Align2::LEFT_TOP, [12., 7.])
            .movable(false)
            .show(ctx, |ui| {
                if self.interaction.panel.is_some() || self.interaction.moving.is_some() {
                    ui.disable();
                }
                let top = ui.next_widget_position();
                ui.painter().rect_filled(
                    Rect::from_min_size(top - vec2(5., 4.), vec2(212., 32.)),
                    2.,
                    crate::theme::NAMEPLATE_BG,
                );
                ui.set_width(198.);
                ui.horizontal(|ui| {
                    let paused = self.world.is_paused();
                    let (label, color) = if paused {
                        ("已暂停", crate::theme::AMBER_BRIGHT)
                    } else {
                        ("运行中", crate::theme::WORK_EMERALD)
                    };
                    if ui
                        .button(egui::RichText::new(label).color(color))
                        .on_hover_text("空格  开始或暂停")
                        .clicked()
                    {
                        actions.push(HudAction::TogglePause);
                    }
                    ui.add(
                        egui::Label::new(egui::RichText::new(&self.name).size(15.).strong())
                            .truncate(),
                    )
                    .on_hover_text(&self.name);
                });
                let count = |filter: Roster| {
                    view.workers
                        .iter()
                        .filter(|w| filter.includes(view, w))
                        .count()
                };
                let label = |mode: Roster| format!("{}  {}", mode.label(), count(mode));
                egui::ComboBox::from_id_salt("filter_role")
                    .width(140.)
                    .selected_text(label(self.roster))
                    .show_ui(ui, |ui| {
                        let mut modes = vec![Roster::All];
                        for w in &view.workers {
                            let mode = Roster::Role(w.role);
                            if !modes.contains(&mode) {
                                modes.push(mode);
                            }
                        }
                        modes.push(Roster::Waiting);
                        for mode in modes {
                            ui.selectable_value(&mut self.roster, mode, label(mode));
                        }
                    });
            });
        ctx.pointer_hover_pos()
            .is_some_and(|p| a.response.rect.contains(p))
    }

    pub(super) fn roster_bar(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        now: f64,
        actions: &mut Vec<HudAction>,
    ) -> bool {
        let over = self.roster_filter(ctx, view, actions);
        let members: Vec<_> = view
            .workers
            .iter()
            .filter(|w| self.roster.includes(view, w))
            .collect();
        if members.is_empty() {
            return over;
        }
        let Layout { columns, scale } = Layout::fit(ctx.screen_rect().width(), members.len());
        let tile = 48. * scale;
        let pitch = 72. * scale;
        let row_height = (80. * scale).max(tile + 12.);
        let width = columns.min(members.len()) as f32 * pitch;
        let rows = members.len().div_ceil(columns);
        let height = rows.min(3) as f32 * row_height;
        let a = egui::Area::new("personnel-strip".into())
            .anchor(Align2::CENTER_TOP, [0., 12.])
            .movable(false)
            .default_size(vec2(width, height))
            .show(ctx, |ui| {
                if self.interaction.panel.is_some() || self.interaction.moving.is_some() {
                    ui.disable();
                }
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.;
                ui.set_height(height);
                let mut show = |ui: &mut egui::Ui, range: std::ops::Range<usize>| {
                    for row in range {
                        let from = row * columns;
                        let chunk = &members[from..members.len().min(from + columns)];
                        let (line, _) =
                            ui.allocate_exact_size(vec2(width, row_height), egui::Sense::hover());
                        let start = line.center().x - pitch * chunk.len() as f32 / 2.;
                        for (col, w) in chunk.iter().enumerate() {
                            let r = Rect::from_min_size(
                                egui::pos2(start + col as f32 * pitch, line.top()),
                                vec2(pitch, tile + 11.),
                            );
                            self.person(ui, view, w, r, now);
                        }
                    }
                };
                if rows <= 3 {
                    show(ui, 0..rows);
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .show_rows(ui, row_height, rows, show);
                }
            });
        over || ctx
            .pointer_hover_pos()
            .is_some_and(|p| a.response.rect.contains(p))
    }

    fn person(&mut self, ui: &mut egui::Ui, v: &WorldView, w: &WorkerView, r: Rect, now: f64) {
        let res = ui.interact(r, ui.id().with(w.id), egui::Sense::click());
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|s| s.worker_ids().contains(&w.id));
        let p = ui.painter();
        let size = (r.width() - 3.).min(r.height() - 5.);
        let face = Rect::from_center_size(r.center_top() + vec2(0., size / 2.), vec2(size, size));
        self.portraits.draw(p, face, w);
        if selected || res.hovered() {
            p.rect_stroke(
                face.expand(1.),
                0.,
                (
                    1.8,
                    if selected {
                        Color32::WHITE
                    } else {
                        crate::theme::AMBER_BRIGHT
                    },
                ),
            );
        }
        let cargo = !w.carried_samples.is_empty();
        let wait = waiting(v, w);
        if wait || cargo || w.busy {
            let side = (size * 0.29).clamp(7., 12.);
            let marker =
                Rect::from_min_size(face.left_bottom() - vec2(0., side + 6.), vec2(side, side));
            let color = if wait {
                crate::theme::AMBER_BRIGHT
            } else if cargo {
                Color32::from_rgb(213, 70, 42)
            } else {
                crate::theme::WORK_EMERALD
            };
            p.rect_filled(marker, 1., color);
            p.rect_stroke(marker, 1., (1., Color32::BLACK));
            let delta = if wait {
                vec2(0., side * 0.27)
            } else {
                vec2(side * 0.25, 0.)
            };
            p.line_segment(
                [marker.center() - delta, marker.center() + delta],
                (
                    1.5,
                    if cargo && !wait {
                        Color32::WHITE
                    } else {
                        Color32::BLACK
                    },
                ),
            );
        }
        let len = if r.width() < 39. { 2 } else { 3 };
        let short: String = w
            .name
            .chars()
            .skip(w.name.chars().count().saturating_sub(len))
            .collect();
        let caption =
            Rect::from_center_size(r.center_bottom() - vec2(0., 5.), vec2(size + 1., 12.));
        p.rect_filled(caption, 0., Color32::from_black_alpha(204));
        p.text(
            caption.center(),
            Align2::CENTER_CENTER,
            short,
            egui::FontId::proportional(11.),
            if selected {
                crate::theme::AMBER_BRIGHT
            } else {
                Color32::WHITE
            },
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
#[test]
fn roster_wraps_single_lab_without_hiding_sixty_workers() {
    for (width, n, columns, rows) in [
        (1440., 60, 30, 2),
        (1280., 60, 25, 3),
        (1920., 60, 34, 2),
        (1280., 1, 1, 1),
    ] {
        let l = Layout::fit(width, n);
        assert_eq!((l.columns.min(n), n.div_ceil(l.columns)), (columns, rows));
        assert!(l.columns.min(n) as f32 * 72. * l.scale <= width - 520.);
    }
    assert_eq!(Layout::fit(1280., 1).scale, 1.);
}

#[test]
fn resizing_keeps_last_portrait_clickable_without_advancing() {
    use super::ScenarioPreset;
    use egui::{Event, PointerButton};
    let preset = ScenarioPreset::NightShift;
    let mut s = Session::build(preset, preset.load_scenario(), "班组".into(), 0.).unwrap();
    let view = s.world.view();
    let ctx = egui::Context::default();
    let pos = egui::pos2(775., 89.);
    let mut frame = |size, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            s.roster_bar(ctx, &view, 0., &mut Vec::new());
        });
    };
    let small = vec2(1280., 720.);
    frame(vec2(1440., 900.), vec![]);
    frame(small, vec![]);
    frame(small, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            small,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    assert_eq!(s.selected.unwrap().worker_ids(), [view.workers[59].id]);
    assert!(s.world.is_paused());
    assert_eq!(s.world.now_tick().0, 0);
}

#[test]
fn portrait_tracks_clothing_and_ignores_cargo() {
    use super::ScenarioPreset;
    use sim_core::CleanroomGown;
    let preset = ScenarioPreset::NightShift;
    let mut s = Session::build(preset, preset.load_scenario(), "班组".into(), 0.).unwrap();
    let mut worker = s.world.view().workers.remove(0);
    let ctx = egui::Context::default();
    let mut draw = |w: &WorkerView| {
        ctx.run(Default::default(), |ctx| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(48., 48.));
            s.portraits.draw(&ctx.debug_painter(), rect, w);
        })
        .shapes
        .into_iter()
        .map(|s| s.shape)
        .collect::<Vec<_>>()
    };
    worker.gown = CleanroomGown::LabCoat;
    let first = draw(&worker);
    assert!(!first.is_empty());
    assert!(!worker.carried_samples.is_empty());
    worker.carried_samples.clear();
    assert_eq!(first, draw(&worker));
    worker.gown = CleanroomGown::SterileSuitB;
    assert_ne!(first, draw(&worker));
    worker.gown = CleanroomGown::LabCoat;
    assert_eq!(first, draw(&worker));
}
