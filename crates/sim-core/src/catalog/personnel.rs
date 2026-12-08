use serde::{Deserialize, Serialize};

/// Cleanroom protective garment tier required by zone grade (`S16+`).
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CleanroomGown {
    #[default]
    LabCoat,
    CleanSuitC,
    SterileSuitB,
}

impl CleanroomGown {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::LabCoat)
    }

    #[must_use]
    pub const fn rank(self) -> u16 {
        match self {
            Self::LabCoat => 0,
            Self::CleanSuitC => 1,
            Self::SterileSuitB => 2,
        }
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::LabCoat => "白大褂",
            Self::CleanSuitC => "C级洁净服",
            Self::SterileSuitB => "B级无菌连体服",
        }
    }

    #[must_use]
    pub const fn short_cn(self) -> &'static str {
        match self {
            Self::LabCoat => "常规",
            Self::CleanSuitC => "C级服",
            Self::SterileSuitB => "B级服",
        }
    }

    #[must_use]
    pub const fn upgrade_ticks(from: Self, to: Self) -> u16 {
        let fr = from.rank();
        let tr = to.rank();
        if tr > fr { 2 * (tr - fr) } else { 0 }
    }

    #[must_use]
    pub const fn degown_to_lab_coat_ticks(from: Self) -> u16 {
        if from.rank() > 0 { 1 } else { 0 }
    }
}

/// Discrete fatigue status tier for UI and diagnostics (`S16+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FatigueStage {
    #[default]
    Fresh,
    Tired,
    Fatigued,
    Exhausted,
}

impl FatigueStage {
    #[must_use]
    pub const fn from_permille(fatigue_permille: u16, rest_threshold_permille: u16) -> Self {
        if fatigue_permille >= 900 {
            Self::Exhausted
        } else if fatigue_permille >= rest_threshold_permille {
            Self::Fatigued
        } else if fatigue_permille >= 400 {
            Self::Tired
        } else {
            Self::Fresh
        }
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::Fresh => "充沛",
            Self::Tired => "轻度疲惫",
            Self::Fatigued => "疲劳需休整",
            Self::Exhausted => "透支",
        }
    }
}

/// Semantic personnel role catalog (`Def` layer, zero UI/color coupling).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerRole {
    #[default]
    Generalist,
    ProcessEngineer,
    PurificationSpecialist,
    QcAnalyst,
    LabTechnician,
}

impl WorkerRole {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Generalist)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::Generalist => "通用研究员",
            Self::ProcessEngineer => "工艺工程师",
            Self::PurificationSpecialist => "纯化专员",
            Self::QcAnalyst => "QC 分析员",
            Self::LabTechnician => "实验技术员",
        }
    }
}
