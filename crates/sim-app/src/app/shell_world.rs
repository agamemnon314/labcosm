use super::input::InputRouter;
use super::world_canvas::{CanvasViewport, WorldCanvas};
use super::*;
use eframe::egui::{Align2, Key};

impl PdLabApp {
    pub(super) fn show_world(&mut self, ctx: &egui::Context, now: f64) {
        if self.save_shortcut(ctx) {
            return;
        }
        let Some(s) = self.active.as_mut() else {
            self.page = Page::Main;
            return;
        };
        let view = s.world.view();
        s.harvest_feedback(None, &view, now);
        s.notices.update(&view, now);
        let viewport = MapCamera::world_viewport(ctx.screen_rect());
        s.camera.fit_if_needed(viewport, view.room);
        let popup = s.interaction.panel.is_some();
        if !popup && InputRouter::key(ctx, Key::Space) {
            s.dispatch_world_action(&view, HudAction::TogglePause, now);
        }
        if !popup && InputRouter::key(ctx, Key::H) {
            s.interaction.moving = None;
            s.camera.pan_tool = !s.camera.pan_tool;
        }
        let (mut over, menu, fit) = self.observation.tools(ctx, s, &view);
        let mut actions = Vec::new();
        if fit {
            actions.push(HudAction::ResetCamera);
        }
        over |= Self::clock(s, ctx, &view, self.developer, &mut actions);
        over |= s.roster_bar(ctx, &view, now, &mut actions);
        if self.developer {
            over |= s.devtools(ctx, &view, &mut actions);
        }
        over |= s.inspector(ctx, &view, self.generation, now);
        over |= s.message_bar(ctx, &view);
        over |= s.context_panel(ctx, &view, self.generation, now);
        over |= self.observation.window(ctx, s, &view, now, &mut actions);
        over |= self.observation.legend(ctx, s, &view, viewport, over);
        if menu {
            s.interaction.clear();
            s.last_time_secs = None;
            self.page = Page::Menu;
            return;
        }
        let dropdown = shield_dropdown(ctx);
        let blocked = self.input.blocks_map(ctx, over || dropdown);
        Self::map_frame(
            s,
            ctx,
            &view,
            viewport,
            blocked,
            self.generation,
            self.observation.cleanliness,
        );
        for action in actions {
            let subject = match &action {
                HudAction::EnqueueManualCheck | HudAction::EnqueueAutonomousCheck => {
                    self.active.as_ref().and_then(|s| s.selected.clone())
                }
                HudAction::EnqueueSampleProcess(_, id, _) => Some(SelectedTarget::Sample(*id)),
                HudAction::EnqueueRoomSanitize(id) => Some(SelectedTarget::Room(*id)),
                HudAction::ApplyIntervention(
                    sim_core::WorldIntervention::FaultStation { station_id }
                    | sim_core::WorldIntervention::SetStationSupply { station_id, .. },
                ) => Some(SelectedTarget::Station(*station_id)),
                _ => None,
            };
            self.dispatch(ctx, &view, action, now);
            if self.page != Page::World {
                break;
            }
            if let Some(s) = &mut self.active {
                s.harvest_feedback(subject, &view, now);
            }
        }
    }

    fn map_frame(
        s: &mut Session,
        ctx: &egui::Context,
        view: &WorldView,
        viewport: egui::Rect,
        blocked: bool,
        generation: u64,
        cleanliness: bool,
    ) {
        let now = ctx.input(|i| i.time);
        let popup = s.interaction.panel.is_some();
        let canvas = WorldCanvas {
            view,
            visuals: &s.visuals,
            selected: s.selected.clone(),
            tasks: &s.tasks_ui,
            now,
            subtick: s.world.subtick_progress(),
        };
        let space = CanvasViewport::Simulation {
            viewport,
            over_hud: blocked,
        };
        let selection = s.selected.as_ref();
        let moving = s.interaction.moving;
        let drag = s.interaction.selection_box(
            ctx,
            blocked,
            !s.camera.pan_tool && moving.is_none(),
            viewport,
        );
        let hit =
            canvas.show_with_input(ctx, &mut s.camera, space, drag, popup, |p, proj, cell| {
                if let Some((issued, id)) = moving
                    && issued == generation
                {
                    let action = sim_core::PhysicalAction::MoveWorker {
                        worker_id: id,
                        destination: cell,
                    };
                    let hint = match s.world.check_action(&action) {
                        Ok(()) => "左键前往",
                        Err(_) => "无法前往",
                    };
                    let rect = proj.cell_rect(cell.x, cell.y);
                    p.rect_stroke(rect, 0., (2., theme::INFO_BLUE));
                    p.text(
                        rect.right_top(),
                        egui::Align2::LEFT_BOTTOM,
                        hint,
                        egui::FontId::proportional(15.),
                        theme::TEXT_PRIMARY,
                    );
                }
            });
        let proj = s.camera.projection_in(viewport, view.room);
        if cleanliness {
            let p = ctx
                .layer_painter(egui::LayerId::background())
                .with_clip_rect(viewport);
            crate::art::cleanliness::draw(&p, &proj, view);
        }
        if let Some(sel) = selection
            && !matches!(sel, SelectedTarget::Worker(_) | SelectedTarget::Station(_))
        {
            sel.draw_map_selection(
                &ctx.layer_painter(egui::LayerId::background()),
                view,
                &s.visuals,
                &proj,
            );
        }
        if let Some(hit) = hit {
            let target = s.interaction.moving.map(|(_, w)| SelectedTarget::Worker(w));
            s.map_input(hit, view, generation, now);
            s.harvest_feedback(target, view, now);
        }
    }

    fn clock(
        s: &mut Session,
        ctx: &egui::Context,
        view: &WorldView,
        developer: bool,
        actions: &mut Vec<HudAction>,
    ) -> bool {
        let area = egui::Area::new("lab_clock".into())
            .anchor(Align2::RIGHT_BOTTOM, [-6., -41.])
            .movable(false)
            .show(ctx, |ui| {
                if s.interaction.panel.is_some() {
                    ui.disable();
                }
                egui::Frame::popup(ui.style())
                    .inner_margin(6.)
                    .show(ui, |ui| {
                        ui.set_width(176.);
                        ui.spacing_mut().item_spacing = egui::vec2(2., 3.);
                        if developer {
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(s.open_drawer.is_some(), "开发工具")
                                    .clicked()
                                {
                                    s.open_drawer = if s.open_drawer.is_some() {
                                        None
                                    } else {
                                        Some(MainDrawer::Dispatch)
                                    };
                                }
                                ui.colored_label(
                                    theme::AMBER_BRIGHT,
                                    if s.demo_script_enabled {
                                        "演示脚本已启用"
                                    } else {
                                        "开发模式"
                                    },
                                );
                            });
                        }
                        let paused = s.world.is_paused();
                        ui.horizontal(|ui| {
                            ui.strong(format!("第 {} 拍", view.now_tick.0));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.colored_label(
                                        if paused {
                                            theme::AMBER_BRIGHT
                                        } else {
                                            theme::WORK_EMERALD
                                        },
                                        if paused { "已暂停" } else { "运行中" },
                                    );
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [53., 25.],
                                    egui::Button::new(if paused { "开始" } else { "暂停" }),
                                )
                                .on_hover_text("空格  开始或暂停")
                                .clicked()
                            {
                                actions.push(HudAction::TogglePause);
                            }
                            for speed in [1, 2, 5] {
                                if ui
                                    .add_sized(
                                        [38., 25.],
                                        egui::Button::new(format!("{speed}×"))
                                            .selected(s.speed_multiplier == speed),
                                    )
                                    .clicked()
                                {
                                    actions.push(HudAction::SetSpeed(speed));
                                }
                            }
                        });
                    });
            });
        ctx.pointer_hover_pos()
            .is_some_and(|p| area.response.rect.contains(p))
    }

    pub(super) fn dispatch(
        &mut self,
        ctx: &egui::Context,
        view: &WorldView,
        action: HudAction,
        now: f64,
    ) {
        let Some(s) = &mut self.active else { return };
        match action {
            HudAction::SelectPreset(p) => {
                let candidate = p
                    .try_load_scenario()
                    .map_err(|e| e.to_string())
                    .and_then(|scene| Session::build(p, scene, p.label().into(), now))
                    .map(|mut next| {
                        next.demo_script_enabled = p.supports_demo();
                        next
                    });
                self.stage_candidate(candidate, true);
            }
            HudAction::MaintenanceFixture => {
                self.stage_candidate(Self::maintenance_fixture(now), false);
            }
            HudAction::ResetWorld => {
                let candidate = Session::build(s.preset, s.scenario.clone(), s.name.clone(), now)
                    .map(|mut next| {
                        next.demo_script_enabled = s.demo_script_enabled;
                        next
                    });
                self.stage_candidate(candidate, true);
            }
            action => s.dispatch_world_action(view, action, now),
        }
        ctx.request_repaint();
    }
}

// egui closes a dropdown on an outside click. Keep the same click off the toolbar,
// other modeless windows, and the map, including when the popup is closing.
pub(super) fn shield_dropdown(ctx: &egui::Context) -> bool {
    let open = ctx.memory(|m| {
        m.any_popup_open()
            || m.layer_ids()
                .any(|layer| layer.order == egui::Order::Foreground && m.areas().is_visible(&layer))
    });
    if open {
        let area = egui::Area::new("world_dropdown_backdrop".into())
            .order(egui::Order::Middle)
            .fixed_pos(ctx.screen_rect().min)
            .movable(false)
            .show(ctx, |ui| {
                ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click_and_drag());
            });
        ctx.move_to_top(area.response.layer_id);
    }
    open
}
