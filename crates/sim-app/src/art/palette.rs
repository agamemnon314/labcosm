use crate::theme::{W1_TEAL, W2_CORAL, WORK_EMERALD};
use eframe::egui::Color32;
use sim_core::{WorkerRole, WorkerView};

pub(super) const WARN_YELLOW_BG_SOLID: Color32 = Color32::from_rgb(56, 38, 12);

pub(super) const INK: Color32 = Color32::from_rgb(24, 34, 39);
pub(super) const RIM: Color32 = Color32::from_rgb(70, 77, 76);
pub(super) const BONE: Color32 = Color32::from_rgb(219, 207, 181);
pub(super) const LIT: Color32 = Color32::from_rgb(253, 238, 202);
pub(super) const TEAL: Color32 = Color32::from_rgb(52, 82, 85);
pub(super) const BRASS: Color32 = Color32::from_rgb(184, 130, 77);

#[derive(Copy, Clone, Debug)]
pub(super) struct WorkerPalette {
    pub trim: Color32,
    pub coat: Color32,
    pub hair: Color32,
    pub skin: Color32,
    pub accent_glow: Color32,
}

pub(super) fn palette_for(w: &WorkerView) -> WorkerPalette {
    use WorkerRole::*;
    let (coat, trim) = match w.role {
        PurificationSpecialist => ([232, 225, 205], [44, 105, 108]),
        QcAnalyst => ([198, 216, 218], [54, 86, 108]),
        ProcessEngineer => ([203, 178, 129], [116, 77, 42]),
        LabTechnician => ([105, 141, 136], [35, 69, 72]),
        Generalist => ([100, 123, 149], [48, 60, 78]),
    };
    let n = w.id.0 as usize;
    let hair = [
        [104, 66, 45],
        [48, 37, 35],
        [64, 47, 42],
        [35, 40, 49],
        [147, 125, 105],
        [78, 58, 46],
        [126, 72, 46],
    ];
    let skin = [
        [187, 125, 88],
        [235, 181, 135],
        [224, 163, 115],
        [240, 193, 156],
        [174, 110, 73],
        [216, 170, 135],
    ];
    let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    WorkerPalette {
        coat: rgb(coat),
        trim: rgb(trim),
        hair: rgb(hair[n % hair.len()]),
        skin: rgb(skin[n % skin.len()]),
        accent_glow: [
            W1_TEAL,
            W2_CORAL,
            WORK_EMERALD,
            Color32::from_rgb(167, 139, 250),
        ][n.wrapping_sub(1) % 4],
    }
}
