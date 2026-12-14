use super::{CleanroomGown, StorageCondition};
use serde::{Deserialize, Serialize};

/// Semantic room classification (`Def` layer, zero UI/color coupling, `S14+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomZoneKind {
    #[default]
    GeneralLab,
    AnalyticalLab,
    Unmapped,
    CleanroomGradeC,
    CleanroomGradeB,
    ColdStorage4C,
    OfficeRest,
    ChangingRoom,
}

impl RoomZoneKind {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::GeneralLab)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::GeneralLab => "常规实验区",
            Self::AnalyticalLab => "分析区",
            Self::Unmapped => "展区以外",
            Self::CleanroomGradeC => "C级洁净室",
            Self::CleanroomGradeB => "B级无菌区",
            Self::ColdStorage4C => "4°C 冷库区",
            Self::OfficeRest => "办公休息区",
            Self::ChangingRoom => "更衣间",
        }
    }

    #[must_use]
    pub const fn ambient_condition(self) -> StorageCondition {
        match self {
            Self::ColdStorage4C => StorageCondition::Cold4C,
            Self::GeneralLab
            | Self::Unmapped
            | Self::AnalyticalLab
            | Self::CleanroomGradeC
            | Self::CleanroomGradeB
            | Self::ChangingRoom
            | Self::OfficeRest => StorageCondition::Ambient,
        }
    }

    #[must_use]
    pub const fn default_min_cleanliness_permille(self) -> u16 {
        match self {
            Self::CleanroomGradeB => 800,
            Self::CleanroomGradeC => 600,
            Self::GeneralLab
            | Self::Unmapped
            | Self::AnalyticalLab
            | Self::ColdStorage4C
            | Self::ChangingRoom
            | Self::OfficeRest => 0,
        }
    }

    #[must_use]
    pub const fn default_shed_per_tick_permille(self) -> u16 {
        match self {
            Self::CleanroomGradeB => 25,
            Self::CleanroomGradeC => 15,
            Self::ColdStorage4C => 5,
            Self::GeneralLab
            | Self::Unmapped
            | Self::AnalyticalLab
            | Self::ChangingRoom
            | Self::OfficeRest => 0,
        }
    }

    #[must_use]
    pub const fn required_gown(self) -> CleanroomGown {
        match self {
            Self::CleanroomGradeB => CleanroomGown::SterileSuitB,
            Self::CleanroomGradeC => CleanroomGown::CleanSuitC,
            Self::GeneralLab
            | Self::Unmapped
            | Self::AnalyticalLab
            | Self::ColdStorage4C
            | Self::ChangingRoom
            | Self::OfficeRest => CleanroomGown::LabCoat,
        }
    }
}

/// Interior passage / airlock archetype (`Def` layer, zero UI/color coupling, `S14+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorKind {
    #[default]
    StandardDoor,
    Airlock,
}

impl DoorKind {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::StandardDoor)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::StandardDoor => "洁净门",
            Self::Airlock => "互锁气闸门",
        }
    }

    #[must_use]
    pub const fn default_traversal_ticks(self) -> u16 {
        match self {
            Self::StandardDoor => 1,
            Self::Airlock => 3,
        }
    }
}
