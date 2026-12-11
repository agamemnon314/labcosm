use super::input::InputRouter;
use super::world_canvas::{CanvasViewport, WorldCanvas};
use super::*;
use eframe::egui::{Key, RichText};

impl PdLabApp {
    pub(super) fn show_world(&mut self, ctx: &egui::Context, now: f64) {
        let Some(s) = self.active.as_mut() else {
            self.page = Page::Main;
            return;
        };
        let view = s.world.view();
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
        let (actions, over, menu) = Self::controls(
            s,
            ctx,
            &view,
            viewport,
            now,
            self.developer,
            self.generation,
        );
        if menu {
            s.interaction.clear();
            s.last_time_secs = None;
            self.page = Page::Menu;
            return;
        }
        let blocked = self
            .input
            .blocks_map(ctx, over || ctx.memory(|m| m.any_popup_open()));
        let canvas = WorldCanvas {
            view: &view,
            visuals: &s.visuals,
            selected: s.selected.as_ref().and_then(SelectedTarget::portrait),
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
        let drag = s
            .interaction
            .drag_origin(ctx, blocked, !s.camera.pan_tool && moving.is_none());
        let hit =
            canvas.show_with_input(ctx, &mut s.camera, space, drag, popup, |p, proj, cell| {
                if let Some((generation, id)) = moving
                    && generation == self.generation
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
        if let Some(sel) = selection
            && sel.portrait().is_none()
        {
            let painter = ctx.layer_painter(egui::LayerId::background());
            if let SelectedTarget::Workers(ids) = sel {
                for w in view.workers.iter().filter(|w| ids.contains(&w.id)) {
                    painter.circle_stroke(
                        crate::art::worker_screen_center(&view, &s.visuals, &proj, w),
                        proj.cell_px * 0.37,
                        (2., theme::INFO_BLUE),
                    );
                }
            } else if let Some(p) = sel.position(&view, false) {
                painter.rect_stroke(proj.cell_rect(p.x, p.y), 3., (2., theme::INFO_BLUE));
            }
        }
        if let Some(hit) = hit {
            s.map_input(hit, &view, self.generation, now);
        }
        for action in actions {
            self.dispatch(ctx, &view, action, now);
            if self.page != Page::World {
                break;
            }
        }
    }

    fn controls(
        s: &mut Session,
        ctx: &egui::Context,
        view: &WorldView,
        viewport: egui::Rect,
        now: f64,
        developer: bool,
        generation: u64,
    ) -> (Vec<HudAction>, bool, bool) {
        let mut actions = Vec::new();
        let mut over;
        let menu;
        if developer && let Some(selected) = s.selected.as_ref().and_then(SelectedTarget::portrait)
        {
            let mouse_cell = ctx.pointer_hover_pos().and_then(|p| {
                s.camera
                    .projection_in(viewport, view.room)
                    .screen_to_grid(p)
            });
            let out = hud::render_rimworld_hud(
                ctx,
                view,
                &s.visuals,
                s.preset,
                s.demo_script_enabled,
                selected,
                &mut s.open_drawer,
                &mut s.tasks_ui,
                s.speed_multiplier,
                mouse_cell,
                now,
                s.world.subtick_progress(),
                s.camera.zoom,
                s.saved_snapshot_json.is_some(),
            );
            actions = out.actions;
            let badge = egui::Area::new("dev_badge".into())
                .anchor(egui::Align2::RIGHT_TOP, [-12.0, 61.0])
                .show(ctx, |ui| ui.button("开发模式 · 会话菜单").clicked());
            menu = badge.inner;
            over = out.pointer_over_hud
                || ctx
                    .pointer_hover_pos()
                    .is_some_and(|p| badge.response.rect.contains(p));
        } else {
            let (bar_over, clicked) = Self::toolbar(s, ctx, view, developer, &mut actions);
            menu = clicked;
            over = bar_over;
        }
        let inspector = s.inspector(ctx, view, generation, now);
        let feedback = s.message_bar(ctx, view);
        let context = s.context_panel(ctx, view, generation, now);
        over |= inspector || feedback || context;
        (actions, over, menu)
    }
    fn toolbar(
        s: &mut Session,
        ctx: &egui::Context,
        view: &WorldView,
        developer: bool,
        actions: &mut Vec<HudAction>,
    ) -> (bool, bool) {
        let mut menu = false;
        let bar = egui::TopBottomPanel::top("world_bar").show(ctx, |ui| {
            if s.interaction.panel.is_some() {
                ui.disable();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&s.name).strong().size(18.0));
                if developer {
                    ui.colored_label(theme::AMBER_BRIGHT, "开发模式");
                    hud::developer_presets(ui, view, s.preset, actions);
                    if s.preset.supports_demo()
                        && ui
                            .button(if s.demo_script_enabled {
                                "关闭演示脚本"
                            } else {
                                "开启演示脚本"
                            })
                            .clicked()
                    {
                        actions.push(HudAction::ToggleDemoScript);
                    }
                }
                if s.demo_script_enabled {
                    ui.label("演示脚本已启用");
                }
                ui.separator();
                ui.label(format!("第 {} 拍", view.now_tick.0));
                let (state, button) = if s.world.is_paused() {
                    ("已暂停", "开始运行")
                } else {
                    ("运行中", "暂停")
                };
                ui.label(state);
                if ui.button(button).clicked() {
                    actions.push(HudAction::TogglePause);
                }
                for speed in [1, 2, 5] {
                    if ui
                        .selectable_label(s.speed_multiplier == speed, format!("{speed}×"))
                        .clicked()
                    {
                        actions.push(HudAction::SetSpeed(speed));
                    }
                }
                ui.separator();
                if ui.selectable_label(s.camera.pan_tool, "平移 [H]").clicked() {
                    s.interaction.moving = None;
                    s.camera.pan_tool = !s.camera.pan_tool;
                }
                if ui.button("适应全图").clicked() {
                    actions.push(HudAction::ResetCamera);
                }
                menu = ui.button("会话菜单").clicked();
            });
        });
        let over = ctx
            .pointer_hover_pos()
            .is_some_and(|p| bar.response.rect.contains(p));
        (over, menu)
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
            HudAction::ResetWorld => {
                let candidate = Session::build(s.preset, s.scenario.clone(), s.name.clone(), now)
                    .map(|mut next| {
                        next.demo_script_enabled = s.demo_script_enabled;
                        next
                    });
                self.stage_candidate(candidate, true);
            }
            HudAction::QuickLoadSnapshot => {
                let Some(json) = s.saved_snapshot_json.as_deref() else {
                    return;
                };
                let build = Session::build(s.preset, s.scenario.clone(), s.name.clone(), now)
                    .and_then(|mut next| {
                        next.world
                            .try_replace_from_snapshot_json(json)
                            .map_err(|e| e.to_string())?;
                        next.world.set_paused(true);
                        next.demo_script_enabled = s.demo_script_enabled;
                        next.visuals.reset_from_view(&next.world.view(), now, false);
                        Ok(next)
                    });
                self.stage_candidate(build, true);
            }
            HudAction::OpenFacilityMap => {
                self.editor.get_or_insert_with(maps::MapEditor::open);
                self.page = Page::Editor;
            }
            HudAction::QuitApp => self.request(Destination::Quit),
            action => s.dispatch_world_action(view, action, now),
        }
        ctx.request_repaint();
    }
}
