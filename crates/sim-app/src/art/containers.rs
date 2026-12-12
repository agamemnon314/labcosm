use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, NAMEPLATE_BG, WALL_OUTLINE, WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{ContainerKind, ProtectionSource, StorageCondition, WorkerView, WorldView};

pub(crate) fn storage_condition_accent(cond: StorageCondition) -> (Color32, Option<&'static str>) {
    match cond {
        StorageCondition::Ambient => (Color32::from_rgb(106, 126, 146), None),
        StorageCondition::Cold4C => (Color32::from_rgb(72, 198, 242), Some("4°C")),
        StorageCondition::FrozenMinus80 => (Color32::from_rgb(129, 140, 248), Some("-80°")),
    }
}

pub(crate) fn draw_container_glyph_protected(
    painter: &egui::Painter,
    rect: Rect,
    kind: ContainerKind,
    cond: StorageCondition,
    container_protection: Option<StorageCondition>,
) {
    if let Some(prot) = container_protection {
        let (frost, _) = storage_condition_accent(prot);
        let jacket = rect.expand(1.6_f32);
        painter.rect_filled(
            jacket,
            Rounding::same(3.2_f32),
            Color32::from_rgba_unmultiplied(16, 44, 64, 110),
        );
        painter.rect_stroke(jacket, Rounding::same(3.2_f32), Stroke::new(1.2_f32, frost));
    }
    draw_container_glyph(painter, rect, kind, cond);
    if let Some(prot) = container_protection {
        let (frost, _) = storage_condition_accent(prot);
        painter.text(
            Pos2::new(rect.left() + 1.0_f32, rect.top() + 1.0_f32),
            egui::Align2::LEFT_TOP,
            "保",
            FontId::proportional((rect.width() * 0.36_f32).clamp(6.5_f32, 9.0_f32)),
            frost,
        );
    }
}

pub(crate) fn draw_container_glyph(
    painter: &egui::Painter,
    rect: Rect,
    kind: ContainerKind,
    cond: StorageCondition,
) {
    match kind {
        ContainerKind::StandardTube => draw_standard_tube(painter, rect),
        ContainerKind::CryoVial => draw_cryo_vial(painter, rect),
        ContainerKind::WellPlate96 => draw_well_plate_96(painter, rect),
        ContainerKind::MediaCarboy => draw_media_carboy(painter, rect),
        ContainerKind::EluateBag => draw_eluate_bag(painter, rect),
    }
    if !cond.is_default() {
        let (frost, _) = storage_condition_accent(cond);
        let tick = Pos2::new(rect.right() - 2.0_f32, rect.top() + 2.0_f32);
        painter.circle_filled(
            tick,
            (rect.width() * 0.14_f32).clamp(1.6_f32, 3.0_f32),
            frost,
        );
    }
}

fn draw_standard_tube(painter: &egui::Painter, rect: Rect) {
    let w = (rect.width() * 0.44_f32).max(4.0_f32);
    let h = (rect.height() * 0.86_f32).max(7.0_f32);
    let tube = Rect::from_center_size(rect.center(), Vec2::new(w, h));
    painter.rect_filled(tube, Rounding::same(w * 0.38_f32), AUTO_CYAN);
    let cap = Rect::from_min_max(
        tube.left_top(),
        Pos2::new(tube.right(), tube.top() + (h * 0.24_f32).max(2.0_f32)),
    );
    painter.rect_filled(cap, Rounding::same(1.5_f32), AMBER_BRIGHT);
    painter.rect_stroke(
        tube,
        Rounding::same(w * 0.38_f32),
        Stroke::new(0.9_f32, WALL_OUTLINE),
    );
}

fn draw_cryo_vial(painter: &egui::Painter, rect: Rect) {
    let w = (rect.width() * 0.48_f32).max(4.5_f32);
    let h = (rect.height() * 0.72_f32).max(6.0_f32);
    let vial = Rect::from_center_size(rect.center(), Vec2::new(w, h));
    painter.rect_filled(
        vial,
        Rounding::same(2.0_f32),
        Color32::from_rgb(129, 140, 248),
    );
    let cap = Rect::from_min_max(
        Pos2::new(vial.left() - 0.8_f32, vial.top()),
        Pos2::new(
            vial.right() + 0.8_f32,
            vial.top() + (h * 0.30_f32).max(2.2_f32),
        ),
    );
    painter.rect_filled(
        cap,
        Rounding::same(1.5_f32),
        Color32::from_rgb(224, 231, 255),
    );
    let frost_y = vial.center().y + h * 0.12_f32;
    painter.line_segment(
        [
            Pos2::new(vial.left() + 1.0, frost_y),
            Pos2::new(vial.right() - 1.0, frost_y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(191, 219, 254)),
    );
    painter.rect_stroke(
        vial,
        Rounding::same(2.0_f32),
        Stroke::new(0.9_f32, WALL_OUTLINE),
    );
}

fn draw_well_plate_96(painter: &egui::Painter, rect: Rect) {
    let w = (rect.width() * 0.88_f32).max(8.0_f32);
    let h = (rect.height() * 0.62_f32).max(6.0_f32);
    let plate = Rect::from_center_size(rect.center(), Vec2::new(w, h));
    painter.rect_filled(
        plate,
        Rounding::same(2.0_f32),
        Color32::from_rgb(218, 232, 244),
    );
    painter.rect_stroke(
        plate,
        Rounding::same(2.0_f32),
        Stroke::new(1.0_f32, Color32::from_rgb(48, 76, 102)),
    );
    let inner = plate.shrink(1.8_f32);
    let cols = 4usize;
    let rows = 3usize;
    let r = (inner.width() / 11.0_f32)
        .min(inner.height() / 8.5_f32)
        .max(0.8_f32);
    for row in 0..rows {
        for col in 0..cols {
            let cx = inner.left() + inner.width() * ((col as f32 + 0.5_f32) / cols as f32);
            let cy = inner.top() + inner.height() * ((row as f32 + 0.5_f32) / rows as f32);
            let well_col = if (row + col) % 2 == 0 {
                AUTO_CYAN
            } else {
                WORK_EMERALD
            };
            painter.circle_filled(Pos2::new(cx, cy), r, well_col);
        }
    }
}

fn draw_media_carboy(painter: &egui::Painter, rect: Rect) {
    let w = (rect.width() * 0.72_f32).max(6.5_f32);
    let h = (rect.height() * 0.78_f32).max(7.5_f32);
    let body = Rect::from_center_size(
        rect.center() + Vec2::new(0.0, h * 0.08_f32),
        Vec2::new(w, h * 0.82_f32),
    );
    painter.rect_filled(
        body,
        Rounding::same(3.0_f32),
        Color32::from_rgb(206, 236, 244),
    );
    let broth = Rect::from_min_max(
        Pos2::new(body.left() + 1.5_f32, body.center().y - h * 0.05_f32),
        Pos2::new(body.right() - 1.5_f32, body.bottom() - 1.5_f32),
    );
    painter.rect_filled(broth, Rounding::same(2.0_f32), WORK_EMERALD);
    let neck = Rect::from_center_size(
        Pos2::new(body.center().x, body.top() - h * 0.09_f32),
        Vec2::new(w * 0.44_f32, h * 0.20_f32),
    );
    painter.rect_filled(
        neck,
        Rounding::same(1.5_f32),
        Color32::from_rgb(56, 189, 248),
    );
    painter.rect_stroke(
        body,
        Rounding::same(3.0_f32),
        Stroke::new(1.0_f32, WALL_OUTLINE),
    );
}

fn draw_eluate_bag(painter: &egui::Painter, rect: Rect) {
    let w = (rect.width() * 0.68_f32).max(6.0_f32);
    let h = (rect.height() * 0.80_f32).max(7.0_f32);
    let bag = Rect::from_center_size(rect.center(), Vec2::new(w, h));
    painter.rect_filled(
        bag,
        Rounding::same(3.2_f32),
        Color32::from_rgb(220, 238, 246),
    );
    let fill = Rect::from_min_max(
        Pos2::new(bag.left() + 1.5_f32, bag.center().y - h * 0.08_f32),
        Pos2::new(bag.right() - 1.5_f32, bag.bottom() - 2.0_f32),
    );
    painter.rect_filled(
        fill,
        Rounding::same(2.0_f32),
        Color32::from_rgb(250, 204, 21),
    );
    painter.line_segment(
        [
            Pos2::new(bag.left() + 1.0, bag.top()),
            Pos2::new(bag.right() - 1.0, bag.top()),
        ],
        Stroke::new(1.8_f32, Color32::from_rgb(71, 85, 105)),
    );
    for dx in [-w * 0.22_f32, w * 0.22_f32] {
        painter.line_segment(
            [
                Pos2::new(bag.center().x + dx, bag.bottom()),
                Pos2::new(bag.center().x + dx, bag.bottom() + 2.5_f32),
            ],
            Stroke::new(1.3_f32, AUTO_CYAN),
        );
    }
    painter.rect_stroke(
        bag,
        Rounding::same(3.2_f32),
        Stroke::new(1.0_f32, WALL_OUTLINE),
    );
}

pub(super) fn case_rect(center: Pos2, cell: f32) -> Rect {
    Rect::from_center_size(center, Vec2::new(0.34, 0.25) * cell)
}

pub(super) fn draw_case(p: &egui::Painter, r: Rect, sample: bool) {
    let color = if sample {
        Color32::from_rgb(213, 68, 46)
    } else {
        WORK_EMERALD
    };
    let h = r.height();
    p.rect_filled(r, h * 0.11, color);
    p.rect_stroke(r, h * 0.11, ((h * 0.10).max(0.8), WALL_OUTLINE));
    p.line_segment(
        [
            r.lerp_inside(Vec2::new(0.1, 0.25)),
            r.lerp_inside(Vec2::new(0.9, 0.25)),
        ],
        (h * 0.09, Color32::from_white_alpha(102)),
    );
    let label = Rect::from_center_size(
        r.center() + Vec2::Y * h * 0.08,
        r.size() * Vec2::new(0.52, 0.23),
    );
    p.rect_filled(label, 0., Color32::from_rgb(250, 234, 203));
}

pub(super) fn draw_carry_tray(
    painter: &egui::Painter,
    pos: Pos2,
    cell: f32,
    view: &WorldView,
    worker: &WorkerView,
    diagnostics: bool,
) {
    let has_samples = !worker.carried_samples.is_empty();
    let total_reagent: u32 = if worker.carried_reagents.is_empty() {
        worker.carried_reagent
    } else {
        worker.carried_reagents.values().copied().sum()
    };
    if !has_samples && total_reagent == 0 {
        return;
    }

    let case = case_rect(pos, cell);
    draw_case(painter, case, has_samples);
    if !diagnostics {
        return;
    }

    let scale = cell / 72.;
    let item_count = worker.carried_samples.len() + usize::from(total_reagent > 0);
    let tray_w = (12.0_f32 + item_count.min(3) as f32 * 5.0_f32) * scale;
    let tray_r = Rect::from_center_size(
        pos + Vec2::new(23., -12.) * scale,
        Vec2::new(tray_w, 12.0_f32 * scale),
    );
    painter.rect_filled(
        tray_r,
        Rounding::same(2.5_f32),
        Color32::from_rgb(76, 92, 110),
    );
    painter.rect_stroke(
        tray_r,
        Rounding::same(2.5_f32),
        Stroke::new(1.1_f32, Color32::from_rgb(186, 206, 224)),
    );

    let mut slot_rects = Vec::new();
    let shown_samples = worker.carried_samples.len().min(3);
    for (idx, &sid) in worker.carried_samples.iter().take(3).enumerate() {
        let frac = (idx as f32 + 0.5_f32) / (item_count.min(3) as f32).max(1.0_f32);
        let cx = tray_r.left() + tray_r.width() * frac;
        let item_r = Rect::from_center_size(
            Pos2::new(cx, tray_r.center().y - 1.5_f32 * scale),
            Vec2::new(9.5_f32 * scale, 10.5_f32 * scale),
        );
        let (kind, cond, prot) = view.samples.iter().find(|s| s.id == sid).map_or(
            (ContainerKind::StandardTube, StorageCondition::Ambient, None),
            |s| (s.container, s.storage_condition, s.container_protection),
        );
        slot_rects.push((item_r, kind, cond, prot));
    }
    for (r, kind, cond, prot) in slot_rects {
        draw_container_glyph_protected(painter, r, kind, cond, prot);
    }
    if total_reagent > 0 && shown_samples < 3 {
        let cx = if shown_samples == 0 {
            tray_r.center().x
        } else {
            tray_r.right() - 4.5_f32 * scale
        };
        let r_rect = Rect::from_center_size(
            Pos2::new(cx, tray_r.center().y - 1.0_f32 * scale),
            Vec2::new(6.0_f32 * scale, 9.0_f32 * scale),
        );
        painter.rect_filled(r_rect, Rounding::same(2.0_f32), WORK_EMERALD);
        painter.rect_stroke(
            r_rect,
            Rounding::same(2.0_f32),
            Stroke::new(0.9_f32, WALL_OUTLINE),
        );
    }
    if item_count >= 2 {
        let badge = Pos2::new(tray_r.right() + 1.0_f32, tray_r.top() - 2.0_f32);
        painter.text(
            badge,
            egui::Align2::CENTER_CENTER,
            format!("×{item_count}"),
            FontId::monospace(8.5_f32 * scale.max(0.85_f32)),
            AMBER_BRIGHT,
        );
    }
    draw_carry_tray_thermal_pill(painter, tray_r, scale, view, worker);
}

fn draw_carry_tray_thermal_pill(
    painter: &egui::Painter,
    tray_r: Rect,
    scale: f32,
    view: &WorldView,
    worker: &WorkerView,
) {
    if let Some((smp, max)) = worker.carried_samples.iter().find_map(|sid| {
        view.samples
            .iter()
            .find(|s| s.id == *sid)
            .and_then(|s| s.max_ambient_exposure_ticks.map(|m| (s, m)))
    }) {
        let self_protected = smp.container_protection.is_some()
            || matches!(smp.protection, Some((ProtectionSource::Container, _)));
        let col = if smp.thermally_compromised {
            DANGER_RED
        } else if self_protected {
            WORK_EMERALD
        } else if smp.ambient_exposure_ticks.saturating_mul(100) >= max.saturating_mul(65) {
            WARN_YELLOW
        } else {
            AUTO_CYAN
        };
        let label = if smp.thermally_compromised {
            "温敏失活!".to_owned()
        } else if self_protected {
            "保温自护".to_owned()
        } else {
            format!("冷链 {}/{max}t", smp.ambient_exposure_ticks)
        };
        let pill = Rect::from_center_size(
            Pos2::new(tray_r.center().x, tray_r.bottom() + 7.5_f32 * scale),
            Vec2::new((54.0_f32 * scale).max(46.0_f32), 13.0_f32),
        );
        painter.rect_filled(pill, Rounding::same(3.0_f32), NAMEPLATE_BG);
        painter.rect_stroke(pill, Rounding::same(3.0_f32), Stroke::new(1.0_f32, col));
        painter.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(8.8_f32),
            col,
        );
    }
}
