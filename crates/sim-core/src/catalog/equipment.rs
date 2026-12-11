use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

fn default_dim_one() -> u8 {
    1
}

/// Rectangular grid footprint (`width × height`) anchored at top-left `footprint_pos` (`S13`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FootprintSize {
    #[serde(default = "default_dim_one")]
    pub width: u8,
    #[serde(default = "default_dim_one")]
    pub height: u8,
}

impl Default for FootprintSize {
    fn default() -> Self {
        Self::ONE
    }
}

impl FootprintSize {
    pub const ONE: Self = Self {
        width: 1,
        height: 1,
    };

    #[must_use]
    pub const fn new(width: u8, height: u8) -> Self {
        Self { width, height }
    }

    #[must_use]
    pub const fn is_default(&self) -> bool {
        self.width == 1 && self.height == 1
    }

    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.width >= 1 && self.height >= 1
    }
}

/// Expands a station anchor and `FootprintSize` into deterministic row-major grid cells
/// (`[x..x+width) × [y..y+height)`). Mirrors `Verse.GenAdj.OccupiedRect` without rotation.
pub fn expand_footprint_cells(
    anchor: GridPos,
    size: FootprintSize,
) -> impl Iterator<Item = GridPos> {
    let w = i32::from(size.width);
    let h = i32::from(size.height);
    (0..h).flat_map(move |dy| {
        (0..w).map(move |dx| GridPos {
            x: anchor.x + dx,
            y: anchor.y + dy,
        })
    })
}

/// Semantic equipment archetype catalog (`Def` layer, zero UI/color coupling).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipmentArchetype {
    #[default]
    DiagnosticBench,
    MixerBench,
    BiosafetyCabinet,
    Bioreactor,
    Centrifuge,
    ChromatographySkid,
    QcAnalyzer,
    ReportDesk,
    Incubator,
    FiltrationSkid,
    Balance,
    PartsWasher,
    SteamSterilizer,
    PilotBioreactor,
    DiskStackCentrifuge,
    ChromatographyColumn,
    MixingVessel,
    MobileVessel,
    TrayRack,
    PartsBinRack,
    GlasswareRack,
    SupplyRack,
    DisposableCentrifuge,
    MobileVesselCabinet,
    AnalyticalBench,
    SinkBench,
}

/// Static read-only metadata profile for an [`EquipmentArchetype`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EquipmentProfile {
    pub archetype: EquipmentArchetype,
    pub label_cn: &'static str,
    pub recommended_footprint: FootprintSize,
    pub recommended_interaction_ports: u8,
}

impl EquipmentArchetype {
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::DiagnosticBench)
    }

    #[must_use]
    pub const fn label_cn(self) -> &'static str {
        self.profile().label_cn
    }

    #[must_use]
    pub const fn profile(self) -> EquipmentProfile {
        let (label_cn, width, height, ports) = match self {
            Self::Incubator => ("培养箱", 1, 2, 1),
            Self::FiltrationSkid => ("过滤系统", 2, 1, 1),
            Self::Balance => ("称量天平", 1, 1, 1),
            Self::PartsWasher => ("器具清洗机", 2, 2, 1),
            Self::SteamSterilizer => ("蒸汽灭菌器", 2, 2, 1),
            Self::DiagnosticBench => ("通用诊断台", 1, 1, 1),
            Self::MixerBench => ("配液混合台", 1, 1, 1),
            Self::BiosafetyCabinet => ("生物安全柜", 2, 1, 1),
            Self::Bioreactor => ("生物反应器", 2, 2, 2),
            Self::Centrifuge => ("冷冻离心机", 1, 1, 1),
            Self::ChromatographySkid => ("层析纯化系统", 2, 1, 1),
            Self::QcAnalyzer => ("质控分析仪", 1, 1, 1),
            Self::ReportDesk => ("文档复核台", 1, 1, 1),
            Self::PilotBioreactor => ("中试不锈钢反应器", 2, 2, 2),
            Self::DiskStackCentrifuge => ("碟片式离心机", 2, 2, 1),
            Self::ChromatographyColumn => ("层析柱", 1, 2, 1),
            Self::MixingVessel => ("不锈钢配制罐", 2, 2, 1),
            Self::MobileVessel => ("移动配液容器", 2, 2, 1),
            Self::PartsBinRack => ("零件盒架", 1, 2, 1),
            Self::GlasswareRack => ("器皿架", 3, 1, 1),
            Self::SupplyRack => ("物料架", 3, 1, 1),
            Self::DisposableCentrifuge => ("一次性离心设备", 2, 2, 1),
            Self::MobileVesselCabinet => ("带控制箱的移动容器", 2, 1, 1),
            Self::TrayRack => ("开放托盘架", 3, 1, 1),
            Self::AnalyticalBench => ("分析实验长台", 5, 1, 2),
            Self::SinkBench => ("水槽工作台", 2, 1, 1),
        };
        EquipmentProfile {
            archetype: self,
            label_cn,
            recommended_footprint: FootprintSize::new(width, height),
            recommended_interaction_ports: ports,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplyLossPolicy {
    #[default]
    Continue,
    Pause,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bench: Option<crate::BenchDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_cycle: Option<crate::ThermalDef>,
    /// Opt-in interpretation of S17 device-level commands on unregulated legacy rigs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy_device_commands: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<OperationDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<ServiceDef>,
    /// An independent console which requires a named authorized operator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_console: Option<GridPos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_credential: Option<crate::CredentialRule>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named_start: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervision: Option<std::num::NonZeroU16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<crate::CourseDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_protection: Option<RoomProtectionDef>,
    /// In joint station sessions the second qualified participant signs as witness.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joint_witness: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<crate::CredentialRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chamber_condition: Option<super::StorageCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_capacity: Option<u32>,
    #[serde(default)]
    pub supply_loss: SupplyLossPolicy,
}
impl EquipmentCapabilities {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Functional role of an atomic task at its target station (`S11.2+`) or room (`S14+`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacilityRole {
    #[default]
    Process,
    CleanInPlace,
    RoomSanitize,
}

/// Versioned operations for the two reference instruments. Cycle timing belongs to the machine mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OperationDef {
    Load {
        version: std::num::NonZeroU32,
        container: super::ContainerKind,
    },
    Check {
        version: std::num::NonZeroU32,
        witness_skill: crate::SkillMask,
        duration: std::num::NonZeroU64,
    },
}
impl OperationDef {
    pub fn version(self) -> u32 {
        match self {
            Self::Load { version, .. } | Self::Check { version, .. } => version.get(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spare: Option<crate::ReagentId>,
    pub max_intervals: std::num::NonZeroU64,
    pub repair_ticks: std::num::NonZeroU64,
    pub required_skill: crate::SkillMask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomProtectionDef {
    pub condition: super::StorageCondition,
    pub reserve_ticks: u16,
}
