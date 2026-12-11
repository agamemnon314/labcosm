mod canvas;
mod document;
use document::DraftIntent;
pub(super) use document::LAYOUT_FORMAT;
mod layout;
mod panel;
mod pilot_plant;
pub(crate) use pilot_plant::pilot_plant;
mod storage;
#[cfg(test)]
mod tests;

use crate::camera::MapCamera;
use crate::tween::VisualStateTracker;
use eframe::egui;
use sim_core::{EquipmentArchetype, GridPos, RoomId, RoomView, ScenarioDef, StationId, WorldView};
use std::collections::VecDeque;

pub(crate) const FIVE_SUITE: &str =
    include_str!("../../../../../scenarios/maps/five_suite_lab.json");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Pan,
    Inspect,
    Furnish,
    Move,
    Place,
    Wall,
    Door,
    Erase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MapAction {
    Stay,
    Back,
    #[cfg(not(target_arch = "wasm32"))]
    Quit,
    Run,
}

pub(super) struct MapEditor {
    plan: ScenarioDef,
    view: WorldView,
    visuals: VisualStateTracker,
    history: VecDeque<ScenarioDef>,
    tool: Tool,
    kind: EquipmentArchetype,
    furniture_kind: sim_core::FurnitureKind,
    selected: Option<StationId>,
    cell: Option<GridPos>,
    name: String,
    status: String,
    error: bool,
    dirty: bool,
    #[cfg(target_arch = "wasm32")]
    unload_guard: Option<storage::DirtyDraftGuard>,
    baseline: ScenarioDef,
    intent: Option<DraftIntent>,
    hint: Option<canvas::PreviewHint>,
    camera: MapCamera,
    viewport: Option<egui::Rect>,
    transfer: Option<String>,
    choosing_layout: bool,
}

impl MapEditor {
    pub(super) fn builtin() -> Self {
        Self::from_plan(pilot_plant())
    }

    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(super) fn combined() -> Self {
        Self::from_plan(serde_json::from_str(FIVE_SUITE).expect("five suite scenario"))
    }

    fn from_plan(plan: ScenarioDef) -> Self {
        let view = layout::preview(&plan).expect("valid five suite layout");
        let mut visuals = VisualStateTracker::default();
        visuals.reset_from_view(&view, 0.0, false);
        Self {
            baseline: plan.clone(),
            intent: None,
            hint: None,
            plan,
            view,
            visuals,
            history: VecDeque::new(),
            tool: Tool::Inspect,
            kind: EquipmentArchetype::Bioreactor,
            furniture_kind: sim_core::FurnitureKind::Chair,
            selected: None,
            cell: None,
            name: String::new(),
            status: String::new(),
            error: false,
            dirty: false,
            #[cfg(target_arch = "wasm32")]
            unload_guard: None,
            camera: MapCamera::default(),
            viewport: None,
            transfer: None,
            choosing_layout: false,
        }
    }

    pub(super) fn open() -> Self {
        let mut editor = Self::builtin();
        let loaded = storage::load().and_then(|stored| {
            if let Some(json) = stored {
                editor.import(&json)?;
                editor.baseline = editor.plan.clone();
                editor.history.clear();
                editor.set_dirty(false);
            }
            Ok(())
        });
        if let Err(e) = loaded {
            editor.message(Err(format!("读取保存的布局失败：{e}")));
        }
        editor
    }

    pub(super) fn scenario(&self) -> &ScenarioDef {
        &self.plan
    }

    pub(super) fn run_error(&mut self, error: String) {
        self.message(Err(error));
    }

    fn message(&mut self, result: Result<&str, String>) {
        self.error = result.is_err();
        self.status = match result {
            Ok(s) => s.into(),
            Err(e) => e,
        };
    }

    fn replace(&mut self, plan: ScenarioDef) -> Result<(), String> {
        if self.plan == plan {
            return Ok(());
        }
        let view = layout::preview(&plan)?;
        if self.history.len() == 48 {
            self.history.pop_front();
        }
        self.history
            .push_back(std::mem::replace(&mut self.plan, plan));
        self.refresh_preview(view);
        Ok(())
    }

    fn import(&mut self, json: &str) -> Result<(), String> {
        let plan = document::decode(json)?;
        self.replace(plan)?;
        self.reset_view();
        Ok(())
    }

    fn undo(&mut self) {
        if let Some(plan) = self.history.pop_back() {
            let view = layout::preview(&plan).expect("previously validated layout");
            self.plan = plan;
            self.refresh_preview(view);
            self.message(Ok("已撤销"));
        }
    }

    fn refresh_preview(&mut self, view: WorldView) {
        self.visuals.reset_from_view(&view, 0.0, false);
        self.view = view;
        self.set_dirty(self.plan != self.baseline);
        self.select(self.cell);
    }

    fn reset_view(&mut self) {
        self.camera.fit_next_frame();
        self.select(None);
    }

    fn select(&mut self, cell: Option<GridPos>) {
        self.hint = None;
        self.cell = cell.filter(|&p| self.plan.room.contains(p));
        self.selected = self.cell.and_then(|p| layout::station_at(&self.view, p));
        self.name = if let Some(id) = self.selected {
            layout::stations(&self.plan)
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
        } else {
            self.room().map(|r| r.name.clone())
        }
        .unwrap_or_default();
    }

    fn room(&self) -> Option<&RoomView> {
        self.cell.and_then(|p| self.view.room_at(p))
    }

    fn select_room(&mut self, id: RoomId) {
        let cell = self
            .plan
            .room_zones
            .iter()
            .find(|z| z.id == id)
            .map(|z| z.seed_pos)
            .or_else(|| {
                self.view
                    .rooms
                    .iter()
                    .find(|r| r.id == id)
                    .and_then(|r| r.cells.first().copied())
            });
        self.select(cell);
        self.tool = Tool::Inspect;
    }

    pub(super) fn focus_room(&mut self, id: RoomId) {
        let Some(room) = self.view.rooms.iter().find(|r| r.id == id) else {
            return;
        };
        let Some(&first) = room.cells.first() else {
            return;
        };
        let (mut min, mut max) = (first, first);
        for c in &room.cells {
            min.x = min.x.min(c.x);
            min.y = min.y.min(c.y);
            max.x = max.x.max(c.x);
            max.y = max.y.max(c.y);
        }
        let bounds = self.plan.room;
        self.camera.reset_instant();
        self.camera.zoom = (bounds.width as f32 / (max.x - min.x + 4) as f32)
            .min(bounds.height as f32 / (max.y - min.y + 4) as f32)
            .clamp(1.0, MapCamera::MAX_ZOOM);
        self.camera.pan_cells = egui::vec2(
            (min.x + max.x + 1) as f32 - bounds.width as f32,
            (min.y + max.y + 1) as f32 - bounds.height as f32,
        ) * 0.5;
    }

    fn furniture_at(&self, cell: Option<GridPos>) -> Option<sim_core::Furnishing> {
        let cell = cell?;
        self.view.room_at(cell)?.furnishing_at(cell).copied()
    }

    fn proposal(&self, cell: GridPos) -> Result<Option<ScenarioDef>, String> {
        if self.tool == Tool::Inspect || self.tool == Tool::Pan {
            return Ok(None);
        }
        let mut next = self.plan.clone();
        match self.tool {
            Tool::Inspect | Tool::Pan => unreachable!("handled above"),
            Tool::Furnish => {
                let room = self.view.room_at(cell).ok_or("请选择房间内的地格")?;
                layout::add_furnishing(
                    &mut next,
                    room,
                    sim_core::Furnishing {
                        kind: self.furniture_kind,
                        pos: cell,
                        size: sim_core::FootprintSize::ONE,
                    },
                )?;
            }
            Tool::Move if let Some(mut f) = self.furniture_at(self.cell) => {
                let room = self.view.room_at(cell).ok_or("请选择房间内的地格")?;
                layout::remove_furnishing(&mut next, f);
                f.pos = cell;
                layout::add_furnishing(&mut next, room, f)?;
            }
            Tool::Move if self.selected.is_none() => {
                if layout::station_at(&self.view, cell).is_some()
                    || self.furniture_at(Some(cell)).is_some()
                {
                    return Ok(None);
                }
                return Err("先点击要移动的设备或家具".into());
            }
            Tool::Move => layout::translate(&mut next, self.selected.expect("selected"), cell)?,
            Tool::Place => {
                layout::place(&mut next, cell, self.kind)?;
            }
            Tool::Wall => layout::wall(&mut next, cell),
            Tool::Door => layout::door(&mut next, cell)?,
            Tool::Erase => {
                if let Some(id) = layout::station_at(&self.view, cell) {
                    layout::remove_station(&mut next, id)?;
                } else if let Some(f) = self.furniture_at(Some(cell)) {
                    layout::remove_furnishing(&mut next, f);
                } else {
                    next.obstacles.retain(|p| *p != cell);
                    next.doors.retain(|d| d.pos != cell);
                }
            }
        }
        Ok(Some(next))
    }

    fn click(&mut self, cell: GridPos) -> Result<(), String> {
        if self.tool == Tool::Pan {
            return Ok(());
        }
        let Some(next) = self.proposal(cell)? else {
            self.select(Some(cell));
            return Ok(());
        };
        self.replace(next)?;
        self.select(Some(cell));
        if self.tool == Tool::Move {
            self.tool = Tool::Inspect;
        }
        Ok(())
    }

    fn rename(&mut self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("名称不能为空".into());
        }
        let mut next = self.plan.clone();
        if let Some(id) = self.selected {
            layout::station_mut(&mut next, id)?.name = name.into();
        } else {
            let room = self.room().ok_or("请选择房间内的地格")?;
            layout::name_room(&mut next, room.id, self.cell.ok_or("请选择房间")?, name)?;
        }
        self.replace(next)
    }

    pub(super) fn cancel_tool(&mut self) -> bool {
        let active = self.tool != Tool::Inspect;
        self.tool = Tool::Inspect;
        self.camera.pan_tool = false;
        self.camera.cancel_drag();
        self.hint = None;
        active
    }

    pub(super) fn cancel_overlay(&mut self) -> bool {
        self.intent.take().is_some()
            || self.transfer.take().is_some()
            || std::mem::take(&mut self.choosing_layout)
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        active: Option<(&ScenarioDef, &str)>,
    ) -> MapAction {
        if self.intent.is_some() || self.transfer.is_some() || self.choosing_layout {
            self.draw_backdrop(ctx);
        }
        if self.intent.is_some() {
            return self.confirm_layout(ctx);
        }
        if self.transfer.is_some() {
            self.transfer_dialog(ctx);
            return MapAction::Stay;
        }
        if self.choosing_layout {
            self.layout_picker(ctx);
            return MapAction::Stay;
        }
        let action = self.header(ctx, active.is_some());
        self.sidebar(ctx, active);
        if self.intent.is_none()
            && self.transfer.is_none()
            && !self.choosing_layout
            && action == MapAction::Stay
        {
            self.canvas(ctx);
        }
        action
    }
}
