use serde::{Deserialize, Serialize};

/// Physical container morphology for tracked samples and reagents (`Def` layer).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerKind {
    #[default]
    StandardTube,
    CryoVial,
    WellPlate96,
    MediaCarboy,
    EluateBag,
}

impl ContainerKind {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::StandardTube)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::StandardTube => "标准样本管",
            Self::CryoVial => "冻存管",
            Self::WellPlate96 => "96孔板",
            Self::MediaCarboy => "培养基储液桶",
            Self::EluateBag => "洗脱液收集袋",
        }
    }
}

/// Required temperature/environment storage regime (`Def` layer, enforced in `S15`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageCondition {
    #[default]
    Ambient,
    Cold4C,
    FrozenMinus80,
}

impl StorageCondition {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Ambient)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::Ambient => "常温 20°C",
            Self::Cold4C => "冷藏 4°C",
            Self::FrozenMinus80 => "超低温 -80°C",
        }
    }

    #[must_use]
    pub const fn thermal_rank(self) -> u8 {
        match self {
            Self::Ambient => 0,
            Self::Cold4C => 1,
            Self::FrozenMinus80 => 2,
        }
    }

    #[must_use]
    pub const fn is_satisfied_by(self, actual: Self) -> bool {
        actual.thermal_rank() >= self.thermal_rank()
    }

    #[must_use]
    pub const fn stricter(self, other: Self) -> Self {
        if self.thermal_rank() >= other.thermal_rank() {
            self
        } else {
            other
        }
    }
}
