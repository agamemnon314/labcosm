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

impl Interaction {
    pub fn drag_origin(
        &mut self,
        ctx: &eframe::egui::Context,
        blocked: bool,
        enabled: bool,
    ) -> Option<Pos2> {
        ctx.input(|i| {
            if !enabled
                || !i.focused
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        eframe::egui::Event::PointerGone
                            | eframe::egui::Event::WindowFocused(false)
                    )
                })
            {
                self.box_origin = None;
            } else if !blocked && i.pointer.primary_pressed() {
                self.box_origin = i.pointer.press_origin().or(i.pointer.interact_pos());
            }
            if i.pointer.primary_released() {
                self.box_origin.take()
            } else {
                self.box_origin
            }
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
        hit: super::world_canvas::MapClick,
        v: &WorldView,
        generation: u64,
        now: f64,
    ) {
        if hit.secondary && (self.interaction.moving.take().is_some() || self.camera.pan_tool) {
            self.camera.pan_tool = false;
            self.camera.cancel_drag();
            return;
        }
        if self.camera.pan_tool {
            return;
        }
        if let Some((g, id)) = self.interaction.moving {
            if hit.boxed.is_some() {
                return;
            }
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
        if let Some(mut ids) = hit.boxed {
            if hit.shift
                && let Some(selection) = &self.selected
            {
                ids.extend(selection.worker_ids());
            }
            self.select(Target::workers(ids), false, now);
        } else if hit.secondary {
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
