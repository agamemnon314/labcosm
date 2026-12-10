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

pub(super) fn draw_interaction_mat_and_stool(
    painter: &egui::Painter,
    cell_rect: Rect,
    footprint: GridPos,
    interaction: GridPos,
    draw_stool: bool,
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

    if !draw_stool {
        return;
    }
    let stool_center = cell_rect.center() - dir * (cell_rect.width() * 0.22_f32);
    let stool_r = cell_rect.width() * 0.13_f32;
    painter.circle_filled(
        stool_center + Vec2::new(2.0_f32, 2.5_f32),
        stool_r,
        Color32::from_rgba_unmultiplied(10, 14, 20, 75),
    );
    painter.circle_filled(stool_center, stool_r, Color32::from_rgb(48, 60, 74));
    painter.circle_stroke(
        stool_center,
        stool_r,
        Stroke::new(1.2_f32, Color32::from_rgb(138, 154, 170)),
    );
    painter.circle_filled(
        stool_center - dir * (stool_r * 0.3_f32),
        stool_r * 0.45_f32,
        Color32::from_rgb(70, 86, 102),
    );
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

pub(super) fn draw_storage_slot(
    painter: &egui::Painter,
    proj: &CameraProjection,
    view: &WorldView,
    slot: &StorageSlotView,
) {
    let cell_r = proj.cell_rect(slot.pos.x, slot.pos.y);
    let cell = cell_r.width();
    let rack = cell_r.shrink(cell * 0.12_f32);

    let inter_c = proj
        .cell_rect(slot.interaction_pos.x, slot.interaction_pos.y)
        .center();
    painter.circle_stroke(
        inter_c,
        cell * 0.14_f32,
        Stroke::new(1.1_f32, INFO_BLUE.gamma_multiply(0.38_f32)),
    );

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
    painter.rect_filled(
        rack.translate(Vec2::new(cell * 0.04_f32, cell * 0.06_f32)),
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(8, 12, 18, 85),
    );
    painter.rect_filled(rack, Rounding::same(4.0), Color32::from_rgb(42, 52, 64));
    painter.rect_stroke(
        rack,
        Rounding::same(4.0),
        Stroke::new(1.5_f32, effective_border),
    );
    let bay = rack.shrink(cell * 0.10_f32);
    painter.rect_filled(bay, Rounding::same(3.0), Color32::from_rgb(20, 29, 40));

    if let Some(sample_id) = slot.occupant {
        let smp_opt = view.samples.iter().find(|s| s.id == sample_id);
        let (kind, s_cond, prot) = smp_opt.map_or(
            (ContainerKind::StandardTube, slot.storage_condition, None),
            |s| (s.container, s.storage_condition, s.container_protection),
        );
        let item_rect =
            Rect::from_center_size(bay.center(), Vec2::new(cell * 0.44_f32, cell * 0.40_f32));
        draw_container_glyph_protected(painter, item_rect, kind, s_cond, prot);
        let lbl_pos = Pos2::new(rack.center().x, rack.top() - 8.5_f32);
        let lbl_bg = Rect::from_center_size(lbl_pos, Vec2::new(cell * 0.62_f32, 13.0_f32));
        painter.rect_filled(lbl_bg, Rounding::same(2.0), NAMEPLATE_BG);
        let compromised = smp_opt.is_some_and(|s| s.thermally_compromised);
        painter.text(
            lbl_pos,
            egui::Align2::CENTER_CENTER,
            if compromised {
                format!("失活 {sample_id}")
            } else {
                format!("{sample_id}")
            },
            FontId::proportional(9.0),
            if compromised {
                DANGER_RED
            } else {
                AMBER_BRIGHT
            },
        );
    } else {
        let lbl_pos = Pos2::new(rack.center().x, rack.top() - 8.5_f32);
        let lbl_bg = Rect::from_center_size(lbl_pos, Vec2::new(cell * 0.72_f32, 13.0_f32));
        painter.rect_filled(lbl_bg, Rounding::same(2.0), NAMEPLATE_BG);
        painter.text(
            lbl_pos,
            egui::Align2::CENTER_CENTER,
            format!("空 {}", slot.id),
            FontId::proportional(8.5),
            TEXT_PRIMARY,
        );
    }
    let tag_txt = if room_power_lost {
        Some(("房供失效", DANGER_RED))
    } else if slot.room_supplied {
        Some((cond_tag.map_or("房供", |_| "房供4°"), cond_border))
    } else {
        cond_tag.map(|t| (t, cond_border))
    };
    if let Some((temp, col)) = tag_txt {
        let t_pos = Pos2::new(rack.right() - 2.0_f32, rack.bottom() - 2.0_f32);
        painter.text(
            t_pos,
            egui::Align2::RIGHT_BOTTOM,
            temp,
            FontId::monospace(8.0),
            col,
        );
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
