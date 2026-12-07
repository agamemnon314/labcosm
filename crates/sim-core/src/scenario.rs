use crate::ids::{StationId, WorkerId};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Schema version tag for S1 scenarios.
pub const SCENARIO_SCHEMA_S1: &str = "pd-world-s1-scenario-v1";
/// Schema version tag for S2 scenarios.
pub const SCENARIO_SCHEMA_S2: &str = "pd-world-s2-scenario-v1";

/// Integer grid cell inside the room.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GridPos {
    pub x: i32,
    pub y: i32,
}

/// Fixed rectangular room bounds `[0..width, 0..height)`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomRect {
    pub width: u32,
    pub height: u32,
}

impl RoomRect {
    #[must_use]
    pub fn contains(&self, pos: GridPos) -> bool {
        pos.x >= 0 && pos.y >= 0 && (pos.x as u32) < self.width && (pos.y as u32) < self.height
    }
}

/// Initial worker placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerDef {
    pub id: WorkerId,
    pub name: String,
    pub pos: GridPos,
}

/// Initial single-capacity station placement and configurable check duration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationDef {
    pub id: StationId,
    pub name: String,
    pub footprint_pos: GridPos,
    pub interaction_pos: GridPos,
    pub default_check_duration_ticks: u64,
}

/// Declarative S1/S2 scenario configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub schema_version: String,
    pub id: String,
    pub title: String,
    pub room: RoomRect,
    pub worker: WorkerDef,
    pub station: StationDef,
    #[serde(default)]
    pub obstacles: Vec<GridPos>,
}

/// Validation failure returned by [`ScenarioDef::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    UnsupportedSchema {
        found: String,
        expected: &'static str,
    },
    InvalidRoomDimensions {
        width: u32,
        height: u32,
    },
    OutOfBounds {
        label: &'static str,
        pos: GridPos,
        room: RoomRect,
    },
    StationAndInteractionOverlap {
        pos: GridPos,
    },
    WorkerOnStationFootprint {
        pos: GridPos,
    },
    EntityOnObstacle {
        label: &'static str,
        pos: GridPos,
    },
    S1ForbidsObstacles,
    WorkerNotAtInteractionSpot {
        worker_pos: GridPos,
        interaction_pos: GridPos,
    },
    InvalidDuration {
        duration_ticks: u64,
    },
}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema { found, expected } => {
                write!(
                    f,
                    "unsupported scenario schema '{found}', expected '{expected}'"
                )
            }
            Self::InvalidRoomDimensions { width, height } => {
                write!(f, "room dimensions {width}x{height} must be at least 3x3")
            }
            Self::OutOfBounds { label, pos, room } => {
                write!(
                    f,
                    "{label} at ({}, {}) is outside room {}x{}",
                    pos.x, pos.y, room.width, room.height
                )
            }
            Self::StationAndInteractionOverlap { pos } => {
                write!(
                    f,
                    "station footprint and interaction cell cannot overlap at ({}, {})",
                    pos.x, pos.y
                )
            }
            Self::WorkerOnStationFootprint { pos } => {
                write!(
                    f,
                    "worker cannot spawn on impassable station footprint ({}, {})",
                    pos.x, pos.y
                )
            }
            Self::EntityOnObstacle { label, pos } => {
                write!(
                    f,
                    "{label} at ({}, {}) overlaps an obstacle cell",
                    pos.x, pos.y
                )
            }
            Self::S1ForbidsObstacles => {
                write!(f, "S1 schema scenarios must not define obstacles")
            }
            Self::WorkerNotAtInteractionSpot {
                worker_pos,
                interaction_pos,
            } => write!(
                f,
                "S1 requires worker at interaction cell ({}, {}), found ({}, {})",
                interaction_pos.x, interaction_pos.y, worker_pos.x, worker_pos.y
            ),
            Self::InvalidDuration { duration_ticks } => {
                write!(
                    f,
                    "default_check_duration_ticks must be >= 1, got {duration_ticks}"
                )
            }
        }
    }
}

impl std::error::Error for ScenarioError {}

impl ScenarioDef {
    /// Canonical default S1 micro-world: 8x6 room, 1 worker already at the station's interaction spot,
    /// 1 capacity-1 station, default 5-tick manual check.
    #[must_use]
    pub fn s1_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S1.to_owned(),
            id: "s1_manual_check".to_owned(),
            title: "S1：单人人工设备检查（8×6 微世界）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 4, y: 3 },
            },
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 2 },
                interaction_pos: GridPos { x: 4, y: 3 },
                default_check_duration_ticks: 5,
            },
            obstacles: Vec::new(),
        }
    }

    /// Canonical default S2 micro-world: straight 3-step walk `(1,1) -> (4,1)` + 5-tick check (`t=8`).
    #[must_use]
    pub fn s2_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S2.to_owned(),
            id: "s2_walk_to_station".to_owned(),
            title: "S2：直线走到设备操作位（3 步 + 5 tick 检查 -> t=8）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 1 },
            },
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 5,
            },
            obstacles: Vec::new(),
        }
    }

    /// Canonical S2 obstacle detour: 5-step walk around `(2,0)/(2,1)` + 5-tick check (`t=10`).
    #[must_use]
    pub fn s2_detour_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S2.to_owned(),
            id: "s2_detour_obstacle".to_owned(),
            title: "S2：绕障碍走到设备操作位（5 步 + 5 tick 检查 -> t=10）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 1 },
            },
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 5,
            },
            obstacles: vec![GridPos { x: 2, y: 0 }, GridPos { x: 2, y: 1 }],
        }
    }

    /// Canonical S2 unreachable scenario: interaction spot `(4,1)` is enclosed by walls and station footprint.
    #[must_use]
    pub fn s2_unreachable_default() -> Self {
        Self {
            schema_version: SCENARIO_SCHEMA_S2.to_owned(),
            id: "s2_unreachable".to_owned(),
            title: "S2：操作位被围死不可达（拒绝且零泄漏占用）".to_owned(),
            room: RoomRect {
                width: 8,
                height: 6,
            },
            worker: WorkerDef {
                id: WorkerId(1),
                name: "研究员陈澄".to_owned(),
                pos: GridPos { x: 1, y: 1 },
            },
            station: StationDef {
                id: StationId(1),
                name: "设备检查台-01".to_owned(),
                footprint_pos: GridPos { x: 4, y: 0 },
                interaction_pos: GridPos { x: 4, y: 1 },
                default_check_duration_ticks: 5,
            },
            obstacles: vec![
                GridPos { x: 3, y: 1 },
                GridPos { x: 5, y: 1 },
                GridPos { x: 4, y: 2 },
            ],
        }
    }

    /// Validates all structural invariants of an S1/S2 scenario before initializing a world.
    pub fn validate(&self) -> Result<(), ScenarioError> {
        let is_s1 = self.schema_version == SCENARIO_SCHEMA_S1;
        let is_s2 = self.schema_version == SCENARIO_SCHEMA_S2;
        if !is_s1 && !is_s2 {
            return Err(ScenarioError::UnsupportedSchema {
                found: self.schema_version.clone(),
                expected: "pd-world-s1-scenario-v1 | pd-world-s2-scenario-v1",
            });
        }
        if self.room.width < 3 || self.room.height < 3 {
            return Err(ScenarioError::InvalidRoomDimensions {
                width: self.room.width,
                height: self.room.height,
            });
        }
        if !self.room.contains(self.station.footprint_pos) {
            return Err(ScenarioError::OutOfBounds {
                label: "station footprint",
                pos: self.station.footprint_pos,
                room: self.room,
            });
        }
        if !self.room.contains(self.station.interaction_pos) {
            return Err(ScenarioError::OutOfBounds {
                label: "station interaction spot",
                pos: self.station.interaction_pos,
                room: self.room,
            });
        }
        if !self.room.contains(self.worker.pos) {
            return Err(ScenarioError::OutOfBounds {
                label: "worker",
                pos: self.worker.pos,
                room: self.room,
            });
        }
        for &obs in &self.obstacles {
            if !self.room.contains(obs) {
                return Err(ScenarioError::OutOfBounds {
                    label: "obstacle",
                    pos: obs,
                    room: self.room,
                });
            }
        }
        if self.station.footprint_pos == self.station.interaction_pos {
            return Err(ScenarioError::StationAndInteractionOverlap {
                pos: self.station.footprint_pos,
            });
        }
        if self.worker.pos == self.station.footprint_pos {
            return Err(ScenarioError::WorkerOnStationFootprint {
                pos: self.worker.pos,
            });
        }
        if self.obstacles.contains(&self.station.footprint_pos) {
            return Err(ScenarioError::EntityOnObstacle {
                label: "station footprint",
                pos: self.station.footprint_pos,
            });
        }
        if self.obstacles.contains(&self.worker.pos) {
            return Err(ScenarioError::EntityOnObstacle {
                label: "worker",
                pos: self.worker.pos,
            });
        }
        if is_s1 {
            if !self.obstacles.is_empty() {
                return Err(ScenarioError::S1ForbidsObstacles);
            }
            if self.worker.pos != self.station.interaction_pos {
                return Err(ScenarioError::WorkerNotAtInteractionSpot {
                    worker_pos: self.worker.pos,
                    interaction_pos: self.station.interaction_pos,
                });
            }
        }
        if self.station.default_check_duration_ticks == 0 {
            return Err(ScenarioError::InvalidDuration {
                duration_ticks: self.station.default_check_duration_ticks,
            });
        }
        Ok(())
    }
}
