use crate::theme::{W1_TEAL, W2_CORAL, WORK_EMERALD};
use eframe::egui::Color32;
use sim_core::{WorkerRole, WorkerView};

pub(super) const WARN_YELLOW_BG_SOLID: Color32 = Color32::from_rgb(56, 38, 12);

pub(super) const INK: Color32 = Color32::from_rgb(20, 45, 68);
pub(super) const RIM: Color32 = Color32::from_rgb(64, 100, 125);
pub(super) const BONE: Color32 = Color32::from_rgb(220, 238, 246);
pub(super) const LIT: Color32 = Color32::from_rgb(251, 254, 255);
pub(super) const TEAL: Color32 = Color32::from_rgb(35, 104, 130);
pub(super) const BRASS: Color32 = Color32::from_rgb(212, 142, 77);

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
        PurificationSpecialist => ([245, 252, 255], [0, 137, 147]),
        QcAnalyst => ([209, 244, 240], [18, 95, 121]),
        ProcessEngineer => ([164, 199, 234], [39, 72, 141]),
        LabTechnician => ([126, 211, 205], [18, 92, 101]),
        Generalist => ([244, 251, 255], [26, 108, 172]),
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
