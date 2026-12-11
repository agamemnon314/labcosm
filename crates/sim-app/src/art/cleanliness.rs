use crate::{camera::CameraProjection, theme};
use eframe::egui;
use sim_core::{RoomView, RoomZoneKind, WorldView};

pub(crate) fn reading(room: Option<&RoomView>) -> Option<(u16, u16, bool)> {
    room.filter(|r| r.kind != RoomZoneKind::Unmapped).map(|r| {
        (
            r.cleanliness_permille,
            r.min_cleanliness_permille,
            r.cleanliness_permille >= r.min_cleanliness_permille,
        )
    })
}

pub(crate) fn draw(p: &egui::Painter, proj: &CameraProjection, view: &WorldView) {
    for room in &view.rooms {
        let Some((_, _, meets)) = reading(Some(room)) else {
            continue;
        };
        let color = if !meets {
            theme::WARN_YELLOW
        } else {
            theme::OK_GREEN
        };
        for cell in &room.cells {
            let r = proj.cell_rect(cell.x, cell.y);
            if !p.clip_rect().intersects(r) {
                continue;
            }
            // A short floor mark leaves object silhouettes, labels and selection edges visible.
            let inset = (r.width() * 0.09).max(1.);
            let start = r.left_bottom() + egui::vec2(inset, -inset);
            let len = (r.width() * 0.31).max(2.);
            let stroke = egui::Stroke::new((r.width() * 0.075).clamp(1., 4.), color);
            p.line_segment([start, start + egui::vec2(len, 0.)], stroke);
            if !meets {
                p.line_segment([start, start + egui::vec2(0., -len)], stroke);
            }
        }
    }
}
