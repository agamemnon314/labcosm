use crate::hash::{StateHash, sha256_hex};
use crate::ids::{MaterialId, RecipeId, StationId, ToolId, WorkerId};
use crate::jobs::OrderPriority;
use crate::spatial::{GridMap, GridPos, MapDef, Orientation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const SCENARIO_SCHEMA_VERSION: &str = "pd-world-scenario-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationKind {
    Storage,
    BufferPrep,
    Prep,
    Centrifuge,
    Chromatography,
    Tff,
    Analytics,
    Archive,
    ToolDock,
    CampusGate,
    Timeclock,
    Cafeteria,
    Lounge,
    Restroom,
}

impl StationKind {
    pub fn is_processing(self) -> bool {
        matches!(
            self,
            Self::BufferPrep
                | Self::Prep
                | Self::Centrifuge
                | Self::Chromatography
                | Self::Tff
                | Self::Analytics
        )
    }

    pub fn is_facility(self) -> bool {
        matches!(
            self,
            Self::CampusGate | Self::Timeclock | Self::Cafeteria | Self::Lounge | Self::Restroom
        )
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Storage => "库房",
            Self::BufferPrep => "配液安全柜",
            Self::Prep => "准备台",
            Self::Centrifuge => "高速离心机",
            Self::Chromatography => "层析系统",
            Self::Tff => "超滤系统",
            Self::Analytics => "分析仪",
            Self::Archive => "归档冷柜",
            Self::ToolDock => "洗消工具站",
            Self::CampusGate => "园区大门",
            Self::Timeclock => "考勤打卡机",
            Self::Cafeteria => "员工餐厅",
            Self::Lounge => "咖啡休息角",
            Self::Restroom => "卫生间",
        }
    }

    pub fn default_clean_ms(self) -> u64 {
        match self {
            Self::BufferPrep | Self::Prep => 18_000,
            Self::Centrifuge => 20_000,
            Self::Chromatography | Self::Tff => 25_000,
            Self::Analytics => 22_000,
            _ => 0,
        }
    }

    pub fn default_facility_capacity(self) -> Option<u8> {
        match self {
            Self::CampusGate => Some(16),
            Self::Timeclock => Some(4),
            Self::Cafeteria => Some(4),
            Self::Lounge => Some(4),
            Self::Restroom => Some(2),
            _ => None,
        }
    }

    /// Compute `(footprint, entry_pos)` from top-left anchor and orientation for Architect placement.
    pub fn blueprint_geometry(
        self,
        top_left: GridPos,
        orientation: Orientation,
    ) -> (Vec<GridPos>, GridPos) {
        let (base_w, base_h) = match self {
            Self::Storage | Self::Archive | Self::ToolDock => (4u16, 2u16),
            Self::BufferPrep
            | Self::Prep
            | Self::Centrifuge
            | Self::Chromatography
            | Self::Tff
            | Self::Analytics
            | Self::Cafeteria
            | Self::Lounge => (3u16, 2u16),
            Self::Restroom => (2u16, 2u16),
            Self::CampusGate => (2u16, 1u16),
            Self::Timeclock => (1u16, 1u16),
        };

        let (w, h) = match orientation {
            Orientation::South | Orientation::North => (base_w, base_h),
            Orientation::East | Orientation::West => (base_h, base_w),
        };

        let mut footprint = Vec::with_capacity((w as usize) * (h as usize));
        for dy in 0..h {
            for dx in 0..w {
                footprint.push(GridPos::new(top_left.x + dx, top_left.y + dy));
            }
        }

        let (ex, ey) = match orientation {
            Orientation::South => (
                top_left.x as i32 + (w as i32) / 2,
                top_left.y as i32 + h as i32,
            ),
            Orientation::North => (top_left.x as i32 + (w as i32) / 2, top_left.y as i32 - 1),
            Orientation::East => (
                top_left.x as i32 + w as i32,
                top_left.y as i32 + (h as i32) / 2,
            ),
            Orientation::West => (top_left.x as i32 - 1, top_left.y as i32 + (h as i32) / 2),
        };
        let entry = GridPos::new(ex.max(0) as u16, ey.max(0) as u16);
        (footprint, entry)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkCategory {
    BufferPrep,
    Prep,
    Centrifuge,
    Chromatography,
    Tff,
    Analytics,
    Archive,
    Cleaning,
}

impl WorkCategory {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::BufferPrep => "配液制样",
            Self::Prep => "样品制备",
            Self::Centrifuge => "离心澄清",
            Self::Chromatography => "层析纯化",
            Self::Tff => "超滤浓缩",
            Self::Analytics => "分析检测",
            Self::Archive => "归档入库",
            Self::Cleaning => "设备清洁",
        }
    }

    pub fn matches_station(self, kind: StationKind) -> bool {
        matches!(
            (self, kind),
            (Self::BufferPrep, StationKind::BufferPrep)
                | (Self::Prep, StationKind::Prep)
                | (Self::Centrifuge, StationKind::Centrifuge)
                | (Self::Chromatography, StationKind::Chromatography)
                | (Self::Tff, StationKind::Tff)
                | (Self::Analytics, StationKind::Analytics)
                | (Self::Archive, StationKind::Archive)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeAssignment {
    Anything,
    Work,
    Joy,
    Sleep,
}

impl TimeAssignment {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Anything => "弹性在岗",
            Self::Work => "专注实验",
            Self::Joy => "用餐茶歇",
            Self::Sleep => "休班离园",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayCycleConfig {
    pub ms_per_game_hour: u64,
    pub start_hour: u8,
    #[serde(default)]
    pub apply_room_speed_effects: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationAvailability {
    Standby,
    Active,
    Draining,
}

impl StationAvailability {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Standby => "备用停机",
            Self::Active => "运行启用",
            Self::Draining => "停接新单",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationDef {
    pub id: StationId,
    pub name_zh: String,
    pub kind: StationKind,
    pub footprint: Vec<GridPos>,
    pub entry_pos: GridPos,
    pub initial_availability: StationAvailability,
    /// Duration in ms for cleaning this station (required > 0 for processing stations).
    #[serde(default)]
    pub clean_ms: u64,
    /// Explicit capacity for Archive stations (required > 0 for Archive).
    #[serde(default)]
    pub archive_capacity: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facility_capacity: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialInitDef {
    pub id: MaterialId,
    pub name_zh: String,
    pub unit_zh: String,
    pub initial_stock: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDef {
    pub id: ToolId,
    pub name_zh: String,
    pub dock_station_id: StationId,
    #[serde(default = "default_true")]
    pub initially_accepting: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerDef {
    pub id: WorkerId,
    pub name_zh: String,
    pub start_pos: GridPos,
    pub walk_ms_per_tile: u64,
    #[serde(default = "default_true")]
    pub initially_active: bool,
    /// Work preferences per category: `0` = disabled, `1..=4` = priority (1 highest).
    pub preferences: BTreeMap<WorkCategory, u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_schedule: Option<Vec<TimeAssignment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift_label_zh: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageDef {
    pub name_zh: String,
    pub category: WorkCategory,
    pub station_kind: StationKind,
    pub manual_ms: u64,
    #[serde(default)]
    pub auto_ms: Option<u64>,
    #[serde(default)]
    pub consumables: BTreeMap<MaterialId, u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeDef {
    pub id: RecipeId,
    pub name_zh: String,
    pub stages: Vec<StageDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialOrderDef {
    pub order_code: String,
    pub recipe_id: RecipeId,
    pub priority: OrderPriority,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub schema_version: String,
    pub scenario_id: String,
    pub name_zh: String,
    pub description_zh: String,
    pub map: MapDef,
    pub stations: Vec<StationDef>,
    pub materials: Vec<MaterialInitDef>,
    pub tools: Vec<ToolDef>,
    pub workers: Vec<WorkerDef>,
    pub recipes: Vec<RecipeDef>,
    pub initial_orders: Vec<InitialOrderDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_cycle: Option<DayCycleConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioError {
    pub message: String,
}

impl ScenarioError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ScenarioError {}

impl Scenario {
    pub fn canonical_hash(&self) -> Result<StateHash, ScenarioError> {
        let bytes = serde_json::to_vec(self)
            .map_err(|e| ScenarioError::new(format!("failed to serialize scenario: {e}")))?;
        Ok(StateHash(format!("sha256:v1:{}", sha256_hex(&bytes))))
    }

    pub fn validate(&self) -> Result<GridMap, ScenarioError> {
        if self.schema_version != SCENARIO_SCHEMA_VERSION {
            return Err(ScenarioError::new(format!(
                "unsupported scenario schema_version {:?}, expected {:?}",
                self.schema_version, SCENARIO_SCHEMA_VERSION
            )));
        }
        if self.scenario_id.trim().is_empty() {
            return Err(ScenarioError::new("scenario_id cannot be empty"));
        }

        let mut footprints = Vec::new();
        let mut occupied_footprints = BTreeSet::new();
        let mut station_map: BTreeMap<&StationId, &StationDef> = BTreeMap::new();

        for st in &self.stations {
            if !station_map.insert(&st.id, st).is_none() {
                return Err(ScenarioError::new(format!(
                    "duplicate station id {}",
                    st.id
                )));
            }
            if st.footprint.is_empty() {
                return Err(ScenarioError::new(format!(
                    "station {} must have at least 1 footprint tile",
                    st.id
                )));
            }
            for &pos in &st.footprint {
                if !occupied_footprints.insert(pos) {
                    return Err(ScenarioError::new(format!(
                        "overlapping station footprint at ({}, {})",
                        pos.x, pos.y
                    )));
                }
                footprints.push(pos);
            }
            if st.kind.is_processing() && st.clean_ms == 0 {
                return Err(ScenarioError::new(format!(
                    "processing station {} must have clean_ms > 0",
                    st.id
                )));
            }
            if st.kind == StationKind::Archive {
                let cap = st.archive_capacity.unwrap_or(0);
                if cap == 0 {
                    return Err(ScenarioError::new(format!(
                        "archive station {} must declare archive_capacity > 0",
                        st.id
                    )));
                }
            }
            if !st.kind.is_processing() && st.initial_availability != StationAvailability::Active {
                return Err(ScenarioError::new(format!(
                    "non-processing station {} must start Active",
                    st.id
                )));
            }
        }

        let grid = GridMap::build(&self.map, &footprints).map_err(ScenarioError::new)?;

        let mut storage_ids = Vec::new();
        let mut archive_ids = Vec::new();
        let mut dock_ids = BTreeSet::new();
        let mut station_kinds = BTreeSet::new();

        for st in &self.stations {
            if !grid.is_walkable(st.entry_pos) {
                return Err(ScenarioError::new(format!(
                    "station {} entry_pos ({}, {}) is not walkable",
                    st.id, st.entry_pos.x, st.entry_pos.y
                )));
            }
            station_kinds.insert(st.kind);
            match st.kind {
                StationKind::Storage => storage_ids.push(st.id.clone()),
                StationKind::Archive => archive_ids.push(st.id.clone()),
                StationKind::ToolDock => {
                    dock_ids.insert(st.id.clone());
                }
                _ => {}
            }
        }

        if storage_ids.is_empty() {
            return Err(ScenarioError::new("scenario must define a Storage station"));
        }
        if archive_ids.is_empty() {
            return Err(ScenarioError::new(
                "scenario must define an Archive station",
            ));
        }

        let anchor = station_map[&storage_ids[0]].entry_pos;
        for st in &self.stations {
            if grid.find_path(anchor, st.entry_pos).is_none() {
                return Err(ScenarioError::new(format!(
                    "station {} entry_pos ({}, {}) is unreachable from storage {}",
                    st.id, st.entry_pos.x, st.entry_pos.y, storage_ids[0]
                )));
            }
        }

        let mut material_ids = BTreeSet::new();
        for mat in &self.materials {
            if !material_ids.insert(&mat.id) {
                return Err(ScenarioError::new(format!(
                    "duplicate material id {}",
                    mat.id
                )));
            }
        }

        let mut tool_ids = BTreeSet::new();
        for tool in &self.tools {
            if !tool_ids.insert(&tool.id) {
                return Err(ScenarioError::new(format!("duplicate tool id {}", tool.id)));
            }
            if !dock_ids.contains(&tool.dock_station_id) {
                return Err(ScenarioError::new(format!(
                    "tool {} dock_station_id {} does not reference a ToolDock station",
                    tool.id, tool.dock_station_id
                )));
            }
        }

        let has_processing = self.stations.iter().any(|s| s.kind.is_processing());
        if has_processing && self.tools.is_empty() {
            return Err(ScenarioError::new(
                "scenario with processing stations must define at least one cleaning tool",
            ));
        }

        if self.workers.is_empty() {
            return Err(ScenarioError::new(
                "scenario must define at least one worker",
            ));
        }
        let mut worker_ids = BTreeSet::new();
        for w in &self.workers {
            if !worker_ids.insert(&w.id) {
                return Err(ScenarioError::new(format!("duplicate worker id {}", w.id)));
            }
            if w.walk_ms_per_tile == 0 {
                return Err(ScenarioError::new(format!(
                    "worker {} walk_ms_per_tile must be > 0",
                    w.id
                )));
            }
            if !grid.is_walkable(w.start_pos) {
                return Err(ScenarioError::new(format!(
                    "worker {} start_pos ({}, {}) is not walkable",
                    w.id, w.start_pos.x, w.start_pos.y
                )));
            }
            if grid.find_path(w.start_pos, anchor).is_none() {
                return Err(ScenarioError::new(format!(
                    "worker {} start_pos ({}, {}) is disconnected from storage",
                    w.id, w.start_pos.x, w.start_pos.y
                )));
            }
            for (&cat, &rank) in &w.preferences {
                if rank > 4 {
                    return Err(ScenarioError::new(format!(
                        "worker {} preference rank for {:?} must be 0..=4, got {}",
                        w.id, cat, rank
                    )));
                }
            }
            if let Some(sched) = &w.initial_schedule
                && sched.len() != 24
            {
                return Err(ScenarioError::new(format!(
                    "worker {} initial_schedule must have 24 slots, got {}",
                    w.id,
                    sched.len()
                )));
            }
        }
        if let Some(dc) = &self.day_cycle {
            if dc.ms_per_game_hour < 1_000 {
                return Err(ScenarioError::new(
                    "day_cycle.ms_per_game_hour must be >= 1000",
                ));
            }
            if dc.start_hour >= 24 {
                return Err(ScenarioError::new("day_cycle.start_hour must be 0..=23"));
            }
        }

        let mut recipe_ids = BTreeSet::new();
        for recipe in &self.recipes {
            if !recipe_ids.insert(&recipe.id) {
                return Err(ScenarioError::new(format!(
                    "duplicate recipe id {}",
                    recipe.id
                )));
            }
            if recipe.stages.is_empty() {
                return Err(ScenarioError::new(format!(
                    "recipe {} must have at least one stage",
                    recipe.id
                )));
            }
            for (idx, stage) in recipe.stages.iter().enumerate() {
                if stage.category == WorkCategory::Cleaning {
                    return Err(ScenarioError::new(format!(
                        "recipe {} stage {} cannot use Cleaning category",
                        recipe.id, idx
                    )));
                }
                if !stage.category.matches_station(stage.station_kind) {
                    return Err(ScenarioError::new(format!(
                        "recipe {} stage {} category {:?} does not match station_kind {:?}",
                        recipe.id, idx, stage.category, stage.station_kind
                    )));
                }
                if stage.manual_ms == 0 {
                    return Err(ScenarioError::new(format!(
                        "recipe {} stage {} manual_ms must be > 0",
                        recipe.id, idx
                    )));
                }
                if let Some(auto_ms) = stage.auto_ms {
                    if auto_ms == 0 {
                        return Err(ScenarioError::new(format!(
                            "recipe {} stage {} auto_ms must be > 0 when present",
                            recipe.id, idx
                        )));
                    }
                    if stage.station_kind == StationKind::Archive {
                        return Err(ScenarioError::new(format!(
                            "recipe {} archive stage cannot have auto_ms",
                            recipe.id
                        )));
                    }
                }
                if !station_kinds.contains(&stage.station_kind) {
                    return Err(ScenarioError::new(format!(
                        "recipe {} stage {} requires station_kind {:?} which is absent in scenario",
                        recipe.id, idx, stage.station_kind
                    )));
                }
                let is_last = idx + 1 == recipe.stages.len();
                if is_last && stage.station_kind != StationKind::Archive {
                    return Err(ScenarioError::new(format!(
                        "recipe {} final stage must be Archive",
                        recipe.id
                    )));
                }
                if !is_last && stage.station_kind == StationKind::Archive {
                    return Err(ScenarioError::new(format!(
                        "recipe {} Archive stage must be the final stage",
                        recipe.id
                    )));
                }
                for (mat_id, &qty) in &stage.consumables {
                    if qty == 0 {
                        return Err(ScenarioError::new(format!(
                            "recipe {} stage {} consumable {} qty must be > 0",
                            recipe.id, idx, mat_id
                        )));
                    }
                    if !material_ids.contains(mat_id) {
                        return Err(ScenarioError::new(format!(
                            "recipe {} stage {} references unknown material {}",
                            recipe.id, idx, mat_id
                        )));
                    }
                }
            }
        }

        let mut order_codes = BTreeSet::new();
        for ord in &self.initial_orders {
            if ord.order_code.trim().is_empty() {
                return Err(ScenarioError::new("initial order_code cannot be empty"));
            }
            if !order_codes.insert(ord.order_code.clone()) {
                return Err(ScenarioError::new(format!(
                    "duplicate initial order_code {}",
                    ord.order_code
                )));
            }
            if !recipe_ids.contains(&ord.recipe_id) {
                return Err(ScenarioError::new(format!(
                    "initial order {} references unknown recipe {}",
                    ord.order_code, ord.recipe_id
                )));
            }
        }

        Ok(grid)
    }
}
