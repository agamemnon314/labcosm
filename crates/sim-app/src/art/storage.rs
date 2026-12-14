use super::containers::{
    draw_container_glyph, draw_container_glyph_protected, storage_condition_accent,
};
use crate::camera::CameraProjection;
use crate::theme::{
    AMBER_BRIGHT, DANGER_RED, INFO_BLUE, NAMEPLATE_BG, OK_GREEN, TEXT_PRIMARY, WALL_OUTLINE,
    WARN_YELLOW, WORK_EMERALD,
};
use crate::tween::Rot4;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    ContainerKind, GridPos, ReagentLedgerView, StorageCondition, StorageSlotView,
    TypedReagentLedgerView, WorldView,
};

pub(super) fn draw_interaction_mat(
    painter: &egui::Painter,
    cell_rect: Rect,
    footprint: GridPos,
    interaction: GridPos,
) {
    let dir = Rot4::from_delta(footprint.x - interaction.x, footprint.y - interaction.y)
        .unwrap_or(Rot4::North)
        .as_unit_vec();
    let mat = cell_rect.shrink(cell_rect.width() * 0.10_f32);

    painter.rect_filled(
        mat,
        Rounding::same(5.0),
        Color32::from_rgba_unmultiplied(32, 42, 54, 178),
    );
    painter.rect_stroke(
        mat,
        Rounding::same(5.0),
        Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 130)),
    );

    let corner_len = (mat.width() * 0.16_f32).max(5.0_f32);
    let c_stroke = Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(125, 211, 252, 160));
    for (corner, dx, dy) in [
        (mat.left_top(), corner_len, corner_len),
        (mat.right_top(), -corner_len, corner_len),
        (mat.left_bottom(), corner_len, -corner_len),
        (mat.right_bottom(), -corner_len, -corner_len),
    ] {
        painter.line_segment([corner, corner + Vec2::new(dx, 0.0)], c_stroke);
        painter.line_segment([corner, corner + Vec2::new(0.0, dy)], c_stroke);
    }

    let tip = mat.center() + dir * (mat.height() * 0.34_f32);
    let perp = Vec2::new(-dir.y, dir.x);
    let arm = mat.width() * 0.12_f32;
    let chev_stroke = Stroke::new(1.8_f32, Color32::from_rgba_unmultiplied(96, 198, 248, 180));
    painter.line_segment([tip, tip - dir * arm + perp * arm], chev_stroke);
    painter.line_segment([tip, tip - dir * arm - perp * arm], chev_stroke);
}

pub(super) fn draw_path_chevron(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32) {
    let delta = to - from;
    let len = delta.length();
    if len < 14.0_f32 {
        return;
    }
    let dir = delta / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let mid = from + delta * 0.55_f32;
    let wing = 4.5_f32;
    let stroke = Stroke::new(
        2.0_f32,
        Color32::from_rgb(248, 250, 252).gamma_multiply(0.85_f32),
    );
    painter.line_segment(
        [mid + dir * 2.5_f32, mid - dir * 3.0_f32 + perp * wing],
        stroke,
    );
    painter.line_segment(
        [mid + dir * 2.5_f32, mid - dir * 3.0_f32 - perp * wing],
        stroke,
    );
    let _ = color;
}

/// The fixture stays put while its contents travel. Keep the case in the
/// same rectangle used by map_targets, even when the shelf is only 12 px wide.
struct Cabinet {
    shell: Rect,
    recess: Rect,
    case: Option<Rect>,
}

impl Cabinet {
    fn layout(cell: Rect, occupied: bool) -> Self {
        let shell = super::part(cell, 0.055, 0.012, 0.89, 0.95);
        let recess = super::part(cell, 0.15, 0.285, 0.70, 0.385);
        let case = occupied.then(|| super::containers::case_rect(cell.center(), cell.width()));
        Self {
            shell,
            recess,
            case,
        }
    }

    fn draw(&self, p: &egui::Painter, accent: Color32, highlight: bool) {
        use super::part;
        let r = self.shell;
        let u = r.width();
        let edge = (u * 0.035).clamp(0.8, 1.8);
        let ink = Color32::from_rgb(23, 56, 79);
        let steel = Color32::from_rgb(144, 181, 200);
        let enamel = Color32::from_rgb(241, 251, 255);
        let bay = self.recess;
        // Raised top, shaded right return, and a projecting shelf over the drawer.
        p.rect_filled(
            r.translate(Vec2::new(0.045, 0.048) * u),
            u * 0.06,
            Color32::from_black_alpha(62),
        );
        p.rect_filled(r, u * 0.06, steel);
        p.rect_filled(part(r, 0., 0., 1., 0.20), u * 0.04, enamel);
        p.rect_filled(
            part(r, 0., 0.18, 0.92, 0.76),
            0.,
            Color32::from_rgb(197, 222, 233),
        );
        p.rect_filled(part(r, 0., 0.14, 1., 0.115), 0., ink);
        p.rect_filled(part(r, 0.09, 0.15, 0.34, 0.085), 0., accent);
        p.rect_filled(bay, 0., Color32::from_rgb(28, 61, 85));
        p.rect_filled(
            part(bay, 0.055, 0.13, 0.89, 0.79),
            0.,
            Color32::from_rgb(68, 106, 131),
        );
        if let Some(case) = self.case {
            p.rect_filled(part(bay, 0.10, 0.84, 0.8, 0.15), 0., enamel);
            super::containers::draw_case(p, case, true);
        }
        p.rect_filled(part(r, 0.025, 0.695, 0.94, 0.065), 0., Color32::WHITE);
        p.rect_filled(
            part(r, 0.045, 0.76, 0.88, 0.18),
            0.,
            Color32::from_rgb(29, 121, 161),
        );
        p.rect_filled(part(r, 0.32, 0.775, 0.34, 0.055), 0., ink);
        if u >= 21. {
            p.rect_filled(part(r, 0.11, 0.052, 0.78, 0.033), 0., steel);
            for i in 0..3 {
                p.rect_filled(
                    part(r, 0.10 + i as f32 * 0.065, 0.815, 0.027, 0.085),
                    0.,
                    ink,
                );
            }
            p.rect_filled(
                part(r, 0.755, 0.15, 0.14, 0.072),
                0.,
                if self.case.is_some() {
                    Color32::from_rgb(92, 255, 220)
                } else {
                    steel
                },
            );
        }
        p.rect_stroke(r, u * 0.06, (edge, ink));
        if highlight {
            p.rect_stroke(r.shrink(edge), u * 0.04, (edge, accent));
        }
    }
}

#[test]
fn case_on_shelf_matches_pick_target() {
    for u in [9., 14., 40., 96.] {
        let cell = Rect::from_min_size(egui::pos2(18., 22.), Vec2::splat(u));
        let empty = Cabinet::layout(cell, false);
        let full = Cabinet::layout(cell, true);
        assert_eq!(empty.shell, full.shell);
        assert!(cell.contains_rect(full.shell));
        assert!(full.shell.contains_rect(full.recess));
        assert!(empty.case.is_none());
        let case = full.case.unwrap();
        assert!(full.recess.contains_rect(case));
        assert_eq!(case, super::containers::case_rect(cell.center(), u));
    }
}

pub(super) fn draw_storage_slot(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    slot: &StorageSlotView,
) {
    let cell_r = proj.cell_rect(slot.pos.x, slot.pos.y);
    let cell = cell_r.width();
    let cabinet = Cabinet::layout(cell_r, slot.occupant.is_some());
    let rack = cabinet.shell;

    if proj.diagnostics {
        let inter_c = proj
            .cell_rect(slot.interaction_pos.x, slot.interaction_pos.y)
            .center();
        painter.circle_stroke(
            inter_c,
            cell * 0.14_f32,
            Stroke::new(1.1_f32, INFO_BLUE.gamma_multiply(0.38_f32)),
        );
    }
    let (cond_border, cond_tag) = storage_condition_accent(slot.storage_condition);
    let room_power_lost = slot.room_supplied
        && view.room_at(slot.pos).is_some_and(|rm| {
            view.room_capabilities
                .iter()
                .any(|c| c.room == rm.id && !c.supplied && c.reserve_left == 0)
        });
    let effective_border = if room_power_lost {
        DANGER_RED
    } else {
        cond_border
    };
    cabinet.draw(
        painter,
        effective_border,
        room_power_lost || slot.storage_condition != StorageCondition::Ambient,
    );
    let sample = slot
        .occupant
        .and_then(|id| view.samples.iter().find(|s| s.id == id));
    if proj.diagnostics
        && let Some(s) = sample
        && let Some(item_rect) = cabinet.case
    {
        draw_container_glyph_protected(
            painter,
            item_rect.translate(Vec2::X * cell * 0.48),
            s.container,
            s.storage_condition,
            s.container_protection,
        );
    }
    let compromised = sample.is_some_and(|s| s.thermally_compromised);
    if proj.diagnostics || compromised {
        let (text, color) = match slot.occupant {
            Some(id) if compromised => (format!("失活 {id}"), DANGER_RED),
            Some(id) => (format!("{id}"), AMBER_BRIGHT),
            None => (format!("空 {}", slot.id), TEXT_PRIMARY),
        };
        let label = painter.layout_no_wrap(text, FontId::proportional(9.), color);
        let r = Rect::from_center_size(
            Pos2::new(rack.center().x, rack.top() - 8.5),
            label.size() + Vec2::new(6., 3.),
        );
        painter.rect_filled(r, 2., NAMEPLATE_BG);
        painter.galley(r.center() - label.size() * 0.5, label, color);
    }
    let tag_txt = if room_power_lost {
        Some(("房供失效", DANGER_RED))
    } else if slot.room_supplied {
        Some((cond_tag.map_or("房供", |_| "房供4°"), cond_border))
    } else {
        cond_tag.map(|t| (t, cond_border))
    };
    if (proj.diagnostics || room_power_lost)
        && let Some((temp, col)) = tag_txt
    {
        let label = painter.layout_no_wrap(temp.to_owned(), FontId::proportional(9.), col);
        let r = Rect::from_center_size(
            Pos2::new(rack.center().x, rack.bottom() + 4.),
            label.size() + Vec2::new(6., 3.),
        );
        painter.rect_filled(r, 2., NAMEPLATE_BG);
        painter.galley(r.center() - label.size() * 0.5, label, col);
    }
}

pub(super) fn draw_reagent_cabinet(
    painter: &egui::Painter,
    proj: &CameraProjection,
    reagent: &ReagentLedgerView,
) {
    let total = reagent.total_received;
    let label = format!("试剂 {}/{}", reagent.in_stock, total);
    draw_cabinet_box(
        painter,
        proj,
        reagent.stock_pos,
        reagent.interaction_pos,
        reagent.in_stock,
        reagent.reserved_in_stock,
        reagent.reservable == 0,
        ContainerKind::StandardTube,
        StorageCondition::Ambient,
        &label,
    );
}

pub(super) fn draw_typed_reagent_cabinet(
    painter: &egui::Painter,
    proj: &CameraProjection,
    reagent: &TypedReagentLedgerView,
) {
    let total = reagent
        .total_received
        .saturating_add(reagent.total_produced);
    let label = format!("{} {}/{}", reagent.id, reagent.in_stock, total);
    draw_cabinet_box(
        painter,
        proj,
        reagent.stock_pos,
        reagent.interaction_pos,
        reagent.in_stock,
        reagent.reserved_in_stock,
        reagent.reservable == 0,
        reagent.container,
        reagent.storage_condition,
        &label,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_cabinet_box(
    painter: &egui::Painter,
    proj: &CameraProjection,
    stock_pos: GridPos,
    interaction_pos: GridPos,
    in_stock: u32,
    reserved_in_stock: u32,
    depleted: bool,
    container: ContainerKind,
    cond: StorageCondition,
    badge_label: &str,
) {
    let cell_r = proj.cell_rect(stock_pos.x, stock_pos.y);
    let cell = cell_r.width();
    let cab = cell_r.shrink(cell * 0.09_f32);
    let (cond_border, cond_tag) = storage_condition_accent(cond);

    let inter_c = proj
        .cell_rect(interaction_pos.x, interaction_pos.y)
        .center();
    painter.circle_stroke(
        inter_c,
        cell * 0.15_f32,
        Stroke::new(1.2_f32, WORK_EMERALD.gamma_multiply(0.42_f32)),
    );

    painter.rect_filled(
        cab.translate(Vec2::new(cell * 0.04_f32, cell * 0.06_f32)),
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 90),
    );
    painter.rect_filled(cab, Rounding::same(4.0), Color32::from_rgb(32, 48, 56));
    let rim = if depleted {
        DANGER_RED
    } else if !cond.is_default() {
        cond_border
    } else {
        WORK_EMERALD
    };
    painter.rect_stroke(cab, Rounding::same(4.0), Stroke::new(1.6_f32, rim));

    let shelf = cab.shrink(cell * 0.10_f32);
    painter.rect_filled(shelf, Rounding::same(2.5), Color32::from_rgb(15, 25, 32));

    let shown = in_stock.min(6) as usize;
    for i in 0..shown {
        let col_idx = (i % 3) as f32;
        let row_idx = (i / 3) as f32;
        let bx = shelf.left() + shelf.width() * (0.24_f32 + col_idx * 0.26_f32);
        let by = shelf.top() + shelf.height() * (0.34_f32 + row_idx * 0.36_f32);
        let item_rect = Rect::from_center_size(
            Pos2::new(bx, by),
            Vec2::new(cell * 0.20_f32, cell * 0.20_f32),
        );
        let reserved = (i as u32) < reserved_in_stock;
        if container == ContainerKind::StandardTube {
            let bottle = Rect::from_center_size(
                Pos2::new(bx, by),
                Vec2::new(cell * 0.11_f32, cell * 0.18_f32),
            );
            painter.rect_filled(
                bottle,
                Rounding::same(2.0),
                if reserved { WARN_YELLOW } else { WORK_EMERALD },
            );
            painter.rect_stroke(
                bottle,
                Rounding::same(2.0),
                Stroke::new(0.8_f32, WALL_OUTLINE),
            );
        } else {
            draw_container_glyph(painter, item_rect, container, cond);
            if reserved {
                painter.rect_stroke(
                    item_rect,
                    Rounding::same(2.0),
                    Stroke::new(1.0_f32, WARN_YELLOW),
                );
            }
        }
    }
    if in_stock == 0 {
        painter.text(
            shelf.center(),
            egui::Align2::CENTER_CENTER,
            "缺料",
            FontId::proportional(9.5),
            DANGER_RED,
        );
    }

    let badge_rect = Rect::from_center_size(
        Pos2::new(cab.center().x, cab.top() - 8.5_f32),
        Vec2::new(cell * 0.94_f32, 13.0_f32),
    );
    painter.rect_filled(badge_rect, Rounding::same(2.0), NAMEPLATE_BG);
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        badge_label,
        FontId::proportional(8.8),
        if depleted { DANGER_RED } else { OK_GREEN },
    );
    if let Some(temp) = cond_tag {
        painter.text(
            Pos2::new(cab.right() - 2.0_f32, cab.bottom() - 2.0_f32),
            egui::Align2::RIGHT_BOTTOM,
            temp,
            FontId::monospace(8.0),
            cond_border,
        );
    }
}
