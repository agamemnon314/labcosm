use super::worker_screen_center;
use crate::camera::CameraProjection;
use crate::tween::{SelectedTarget, VisualStateTracker};
use eframe::egui::Pos2;
use sim_core::{GridPos, WorldView};

#[must_use]
pub fn hit_test_entity(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    click_pos: Pos2,
) -> Option<SelectedTarget> {
    let radius = proj.cell_px * 0.36_f32;
    for w_view in &view.workers {
        let screen_pos = worker_screen_center(view, visuals, proj, w_view);
        if screen_pos.distance(click_pos) <= radius {
            return Some(SelectedTarget::Worker(w_view.id));
        }
    }
    for st in &view.stations {
        let station_rect = proj.footprint_rect(st.footprint_pos, st.footprint_size);
        if station_rect.contains(click_pos) {
            return Some(SelectedTarget::Station(st.id));
        }
    }
    None
}

pub(crate) fn map_targets(
    view: &WorldView,
    visuals: &VisualStateTracker,
    proj: &CameraProjection,
    pointer: Pos2,
    cell: GridPos,
) -> Vec<crate::app::selection::SelectedTarget> {
    use crate::app::selection::SelectedTarget as Target;
    let mut targets = Vec::new();
    for w in &view.workers {
        if worker_screen_center(view, visuals, proj, w).distance(pointer) <= proj.cell_px * 0.36 {
            targets.push(Target::Worker(w.id));
        }
    }
    for st in &view.stations {
        if proj
            .footprint_rect(st.footprint_pos, st.footprint_size)
            .contains(pointer)
        {
            targets.push(Target::Station(st.id));
        }
    }
    for slot in view.storage_slots.iter().filter(|s| s.pos == cell) {
        let r = proj.cell_rect(cell.x, cell.y);
        let item = eframe::egui::Rect::from_center_size(
            r.center(),
            eframe::egui::vec2(0.44, 0.40) * proj.cell_px,
        );
        if let Some(id) = slot.occupant
            && item.contains(pointer)
        {
            targets.push(Target::Sample(id));
        }
        targets.push(Target::Slot(slot.id));
    }
    if let Some(d) = view.doors.iter().find(|d| d.pos == cell) {
        targets.push(Target::Door(d.id));
    }
    targets
}

#[must_use]
pub fn hover_cell_summary(view: &WorldView, cell: GridPos) -> String {
    let mut parts = vec![format!("({}, {}) 洁净地面", cell.x, cell.y)];
    if view.obstacles.contains(&cell) {
        parts[0] = format!("({}, {}) 洁净隔断墙体 (不可通行)", cell.x, cell.y);
    } else if let Some(door) = view.doors.iter().find(|d| d.pos == cell) {
        let state = if door.is_open { "开启" } else { "关闭" };
        parts[0] = format!(
            "({}, {}) {} {} [{} {}t · {state}]",
            cell.x,
            cell.y,
            door.id,
            door.name,
            door.kind.label_cn(),
            door.traversal_ticks
        );
    } else if let Some(rm) = view.room_at(cell) {
        let pct = f32::from(rm.cleanliness_permille) * 0.1_f32;
        if rm.min_cleanliness_permille > 0 {
            let req = f32::from(rm.min_cleanliness_permille) * 0.1_f32;
            parts[0] = format!(
                "({}, {}) {} {} (洁净 {pct:.1}%/阈值 {req:.0}%)",
                cell.x, cell.y, rm.id, rm.name
            );
        } else {
            parts[0] = format!(
                "({}, {}) {} {} ({})",
                cell.x,
                cell.y,
                rm.id,
                rm.name,
                rm.kind.label_cn()
            );
        }
    }
    let furniture = view.room_at(cell).and_then(|r| r.furnishing_at(cell));
    if let Some(f) = furniture {
        parts.push(f.kind.label_cn().to_owned());
    }
    for st in &view.stations {
        if st.contains_footprint_cell(cell) {
            let sz = st.footprint_size;
            parts.push(format!(
                "{} [{} {}×{}]",
                st.name,
                st.archetype.label_cn(),
                sz.width,
                sz.height
            ));
        } else if st.has_interaction_spot(cell) {
            parts.push(format!("{} 操作位", st.name));
        }
    }
    describe_storage(view, cell, &mut parts);
    for w in &view.workers {
        if w.pos == cell {
            let state = if w.gowning_ticks_left > 0 {
                format!("更衣缓冲余 {}t", w.gowning_ticks_left)
            } else if w.airlock_ticks_left > 0 {
                format!("气闸缓冲余 {}t", w.airlock_ticks_left)
            } else if w.recovering_fatigue {
                format!("疲劳休整中 ({}%)", w.fatigue_permille / 10)
            } else if w.moving {
                "移动中".to_owned()
            } else if w.busy {
                "操作中".to_owned()
            } else if !w.on_duty {
                "休班".to_owned()
            } else {
                "空闲".to_owned()
            };
            if w.has_ergonomics || !w.gown.is_default() {
                parts.push(format!(
                    "{} {} ({state} · {} · 疲劳 {}%)",
                    w.id,
                    w.name,
                    w.gown.short_cn(),
                    w.fatigue_permille / 10
                ));
            } else {
                parts.push(format!("{} {} ({state})", w.id, w.name));
            }
        }
    }
    parts.join(" · ")
}

fn describe_storage(view: &WorldView, cell: GridPos, parts: &mut Vec<String>) {
    for slot in &view.storage_slots {
        if cell == slot.pos {
            parts.push(format!("{} ({})", slot.name, slot.id));
        } else if cell == slot.interaction_pos {
            parts.push(format!("{} 取放位", slot.name));
        }
    }
    if !view.reagent_catalog.is_empty() {
        for r in &view.reagent_catalog {
            if cell == r.stock_pos || cell == r.interaction_pos {
                let total = r.total_received.saturating_add(r.total_produced);
                parts.push(format!("{} (库 {}/{})", r.name, r.in_stock, total));
            }
        }
    } else if let Some(r) = &view.reagent
        && (cell == r.stock_pos || cell == r.interaction_pos)
    {
        parts.push(format!("{} ({}/{})", r.name, r.in_stock, r.total_received));
    }
}
