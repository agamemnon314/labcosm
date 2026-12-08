use crate::theme::{W1_TEAL, W2_CORAL, WORK_EMERALD};
use eframe::egui::Color32;
use sim_core::WorkerId;

pub(super) const WARN_YELLOW_BG_SOLID: Color32 = Color32::from_rgb(56, 38, 12);

#[derive(Copy, Clone, Debug)]
pub(super) struct WorkerPalette {
    pub trim: Color32,
    pub coat: Color32,
    pub hair: Color32,
    pub skin: Color32,
    pub accent_glow: Color32,
}

pub(super) fn palette_for(worker_id: WorkerId) -> WorkerPalette {
    match (worker_id.0.saturating_sub(1)) % 4 {
        0 => WorkerPalette {
            trim: Color32::from_rgb(22, 146, 174),
            coat: Color32::from_rgb(241, 247, 252),
            hair: Color32::from_rgb(42, 48, 60),
            skin: Color32::from_rgb(235, 196, 166),
            accent_glow: W1_TEAL,
        },
        1 => WorkerPalette {
            trim: Color32::from_rgb(228, 108, 40),
            coat: Color32::from_rgb(248, 241, 232),
            hair: Color32::from_rgb(138, 62, 34),
            skin: Color32::from_rgb(238, 198, 168),
            accent_glow: W2_CORAL,
        },
        2 => WorkerPalette {
            trim: Color32::from_rgb(38, 168, 112),
            coat: Color32::from_rgb(238, 248, 243),
            hair: Color32::from_rgb(64, 44, 34),
            skin: Color32::from_rgb(232, 194, 164),
            accent_glow: WORK_EMERALD,
        },
        _ => WorkerPalette {
            trim: Color32::from_rgb(124, 92, 218),
            coat: Color32::from_rgb(243, 240, 252),
            hair: Color32::from_rgb(52, 48, 72),
            skin: Color32::from_rgb(236, 198, 170),
            accent_glow: Color32::from_rgb(167, 139, 250),
        },
    }
}
