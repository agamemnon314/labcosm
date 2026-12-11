use super::{
    SelectedTarget as Target, Session,
    command_provider::{Draft, move_option, options},
};
use eframe::egui::Pos2;
use sim_core::{WorkerId, WorldView};

#[derive(Default)]
pub(super) struct Interaction {
    pub panel: Option<Context>,
    pub box_origin: Option<Pos2>,
    pub moving: Option<(u64, WorkerId)>,
    pub inspector_actor: Option<WorkerId>,
    pub feedback: String,
}

pub(super) struct Context {
    pub anchor: Pos2,
    pub candidates: Vec<Target>,
    pub target: Option<Target>,
    pub actor: Option<WorkerId>,
    pub drafts: Vec<Draft>,
    pub selecting: bool,
    pub shift: bool,
}

pub(super) struct SelectionBox {
    pub bounds: eframe::egui::Rect,
    pub released: bool,
}

impl Interaction {
    pub fn selection_box(
        &mut self,
        ctx: &eframe::egui::Context,
        blocked: bool,
        enabled: bool,
        viewport: eframe::egui::Rect,
    ) -> Option<SelectionBox> {
        use eframe::egui::{Event, PointerButton, Rect};
        ctx.input(|input| {
            if !enabled || !input.focused {
                self.box_origin = None;
                return None;
            }
            let mut result = None;
            for event in &input.events {
                match *event {
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        pos,
                        pressed: true,
                        ..
                    } => {
                        self.box_origin = (!blocked && viewport.contains(pos)).then_some(pos);
                    }
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        pos,
                        pressed: false,
                        ..
                    } => {
                        if let Some(start) = self.box_origin.take()
                            && !blocked
                            && viewport.contains(pos)
                            && start.distance(pos) > 6.0
                        {
                            result = Some(SelectionBox {
                                bounds: Rect::from_two_pos(start, pos),
                                released: true,
                            });
                        }
                    }
                    Event::PointerGone | Event::WindowFocused(false) => {
                        self.box_origin = None;
                        result = None;
                    }
                    _ => {}
                }
            }
            if let Some(start) = self.box_origin
                && let Some(pos) = input.pointer.interact_pos()
                && !blocked
                && start.distance(pos) > 6.0
            {
                result = Some(SelectionBox {
                    bounds: Rect::from_two_pos(start, pos),
                    released: false,
                });
            }
            result
        })
    }
    pub fn clear(&mut self) {
        self.panel = None;
        self.moving = None;
        self.box_origin = None;
        self.inspector_actor = None;
    }
}

impl Session {
    pub(super) fn select(&mut self, target: Option<Target>, shift: bool, now: f64) {
        self.interaction.clear();
        self.selected = if let Some(Target::Worker(id)) = target
            && shift
        {
            let mut ids = self
                .selected
                .as_ref()
                .map(Target::worker_ids)
                .unwrap_or_default();
            if ids.contains(&id) {
                ids.retain(|old| *old != id)
            } else {
                ids.push(id)
            }
            Target::workers(ids)
        } else {
            target
        };
        self.visuals.notify_selected(now);
    }

    pub(super) fn open_context(
        &mut self,
        v: &WorldView,
        generation: u64,
        anchor: Pos2,
        candidates: Vec<Target>,
        selecting: bool,
        shift: bool,
    ) {
        let actor = self.selected.as_ref().and_then(Target::worker);
        let target = if let [target] = candidates.as_slice() {
            Some(target.clone())
        } else {
            None
        };
        let drafts = target
            .as_ref()
            .map(|t| options(v, &self.world, generation, actor, t))
            .unwrap_or_default();
        self.interaction.panel = Some(Context {
            anchor,
            candidates,
            target,
            actor,
            drafts,
            selecting,
            shift,
        });
    }

    pub(super) fn submit_draft(&mut self, draft: Draft, generation: u64) {
        let v = self.world.view();
        let feedback = match draft.check(&self.world, &v, generation) {
            Err(e) => format!("未受理 · {e}"),
            Ok(()) => {
                let outcome = self.world.apply_command(draft.command);
                Self::command_toast(outcome).0
            }
        };
        self.interaction.feedback =
            format!("第 {} 拍 · {} · {feedback}", v.now_tick.0, draft.title);
        self.interaction.panel = None;
    }
}

impl Session {
    pub(super) fn map_input(
        &mut self,
        gesture: super::world_canvas::MapGesture,
        v: &WorldView,
        generation: u64,
        now: f64,
    ) {
        use super::world_canvas::MapGesture;
        let hit = match gesture {
            MapGesture::Click(click) => click,
            MapGesture::Background { secondary } => {
                if secondary {
                    self.interaction.moving = None;
                    self.camera.pan_tool = false;
                    self.camera.cancel_drag();
                } else if self.interaction.moving.is_none() && !self.camera.pan_tool {
                    self.select(None, false, now);
                }
                return;
            }
            MapGesture::SelectWorkers { mut ids, shift } => {
                if shift && let Some(target) = &self.selected {
                    ids.extend(target.worker_ids());
                }
                self.select(Target::workers(ids), false, now);
                return;
            }
        };
        if hit.secondary && (self.interaction.moving.take().is_some() || self.camera.pan_tool) {
            self.camera.pan_tool = false;
            self.camera.cancel_drag();
            return;
        }
        if self.camera.pan_tool {
            return;
        }
        if let Some((g, id)) = self.interaction.moving {
            let Some(d) = move_option(v, g, id, &Target::Cell(hit.cell)) else {
                return;
            };
            let valid = d.check(&self.world, v, generation).is_ok();
            self.submit_draft(d, generation);
            if valid || g != generation {
                self.interaction.moving = None;
            }
            return;
        }
        if hit.secondary {
            let mut targets = hit.targets;
            if targets.is_empty() {
                targets.push(Target::Cell(hit.cell));
            }
            self.open_context(v, generation, hit.pos, targets, false, false);
        } else if hit.targets.len() > 1 {
            self.open_context(v, generation, hit.pos, hit.targets, true, hit.shift);
        } else {
            self.select(hit.targets.into_iter().next(), hit.shift, now);
        }
    }
}
