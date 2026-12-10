use super::{GridPos, RoomRect};
use crate::ids::{DoorId, ReagentId, RoomId, SampleId, StationId, StorageSlotId, WorkerId};
use std::fmt;

/// Validation failure returned by [`super::ScenarioDef::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    InvalidProficiency {
        worker_id: WorkerId,
    },
    InvalidAirlock {
        door_id: DoorId,
    },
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
    SchemaForbidsExtraWorkers,
    DuplicateWorkerId {
        worker_id: WorkerId,
    },
    InvalidTrayCapacity {
        worker_id: WorkerId,
        tray_capacity: u32,
    },
    InvalidShiftSchedule {
        worker_id: WorkerId,
        reason: String,
    },
    UnknownAssignedWorker {
        worker_id: WorkerId,
    },
    WorkerNotAtInteractionSpot {
        worker_pos: GridPos,
        interaction_pos: GridPos,
    },
    InvalidDuration {
        duration_ticks: u64,
    },
    UnknownTaskStation {
        station_id: StationId,
    },
    DuplicateStationId {
        station_id: StationId,
    },
    InvalidFootprintSize {
        station_id: StationId,
        width: u8,
        height: u8,
    },
    StationFootprintOverlap {
        station_id: StationId,
        pos: GridPos,
    },
    DuplicateInteractionSpot {
        station_id: StationId,
        pos: GridPos,
    },
    DuplicateStorageSlotId {
        slot_id: StorageSlotId,
    },
    DuplicateSampleId {
        sample_id: SampleId,
    },
    OccupiedHomeSlot {
        slot_id: StorageSlotId,
    },
    UnknownSampleHomeSlot {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
    UnknownTaskSample {
        sample_id: SampleId,
    },
    DuplicateReagentId {
        reagent_id: ReagentId,
    },
    UnknownTaskReagent {
        reagent_id: ReagentId,
    },
    InvalidTaskGraph {
        reason: String,
    },
    DuplicateDoorId {
        door_id: DoorId,
    },
    DoorOverlap {
        door_id: DoorId,
        pos: GridPos,
    },
    InvalidDoorTraversalTicks {
        door_id: DoorId,
        ticks: u16,
    },
    DuplicateRoomId {
        room_id: RoomId,
    },
    InvalidRoomSeed {
        room_id: RoomId,
        pos: GridPos,
    },
    DuplicateRoomZoneSeed {
        first: RoomId,
        second: RoomId,
        pos: GridPos,
    },
    InvalidCleanlinessPermille {
        room_id: RoomId,
        value: u16,
    },
    InvalidAmbientExposure {
        sample_id: SampleId,
        reason: String,
    },
    InvalidSopOrOrder {
        reason: String,
    },
    InvalidWorkerErgonomics {
        worker_id: WorkerId,
        reason: String,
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
            Self::SchemaForbidsExtraWorkers => {
                write!(f, "extra_workers requires S5+ scenario schema")
            }
            Self::DuplicateWorkerId { worker_id } => {
                write!(f, "duplicate worker ID {worker_id}")
            }
            Self::InvalidTrayCapacity {
                worker_id,
                tray_capacity,
            } => write!(
                f,
                "worker {worker_id} tray_capacity must be >= 1, got {tray_capacity}"
            ),
            Self::InvalidShiftSchedule { worker_id, reason } => {
                write!(f, "worker {worker_id} invalid shift schedule: {reason}")
            }
            Self::UnknownAssignedWorker { worker_id } => {
                write!(f, "initial task assigns unknown worker {worker_id}")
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
                write!(f, "check duration_ticks must be >= 1, got {duration_ticks}")
            }
            _ => self.fmt_entity_and_graph_error(f),
        }
    }
}

impl ScenarioError {
    fn fmt_entity_and_graph_error(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTaskStation { station_id } => {
                write!(f, "initial task references unknown station {station_id}")
            }
            Self::DuplicateStationId { station_id } => {
                write!(f, "duplicate station ID {station_id}")
            }
            Self::InvalidFootprintSize {
                station_id,
                width,
                height,
            } => write!(
                f,
                "station {station_id} footprint_size {width}x{height} must be >= 1x1"
            ),
            Self::StationFootprintOverlap { station_id, pos } => write!(
                f,
                "station {station_id} footprint overlaps another station at ({}, {})",
                pos.x, pos.y
            ),
            Self::DuplicateInteractionSpot { station_id, pos } => write!(
                f,
                "station {station_id} declares duplicate interaction spot ({}, {})",
                pos.x, pos.y
            ),
            Self::DuplicateStorageSlotId { slot_id } => {
                write!(f, "duplicate storage slot ID {slot_id}")
            }
            Self::DuplicateSampleId { sample_id } => {
                write!(f, "duplicate sample ID {sample_id}")
            }
            Self::OccupiedHomeSlot { slot_id } => {
                write!(f, "multiple initial samples in {slot_id}")
            }
            Self::UnknownSampleHomeSlot { sample_id, slot_id } => {
                write!(
                    f,
                    "sample {sample_id} references unknown home slot {slot_id}"
                )
            }
            Self::UnknownTaskSample { sample_id } => {
                write!(f, "initial task references unknown sample {sample_id}")
            }
            Self::DuplicateReagentId { reagent_id } => {
                write!(f, "duplicate reagent ID {reagent_id}")
            }
            Self::UnknownTaskReagent { reagent_id } => {
                write!(f, "task graph references unknown reagent {reagent_id}")
            }
            Self::InvalidTaskGraph { reason } => {
                write!(f, "invalid task_graph: {reason}")
            }
            _ => self.fmt_environment_and_worker_error(f),
        }
    }

    fn fmt_environment_and_worker_error(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateDoorId { door_id } => {
                write!(f, "duplicate door ID {door_id}")
            }
            Self::DoorOverlap { door_id, pos } => {
                write!(
                    f,
                    "door {door_id} overlaps existing entity/obstacle at ({}, {})",
                    pos.x, pos.y
                )
            }
            Self::InvalidDoorTraversalTicks { door_id, ticks } => {
                write!(f, "door {door_id} invalid traversal_ticks {ticks}")
            }
            Self::DuplicateRoomId { room_id } => {
                write!(f, "duplicate room ID {room_id}")
            }
            Self::InvalidRoomSeed { room_id, pos } => {
                write!(
                    f,
                    "room {room_id} seed ({}, {}) out of bounds or blocked",
                    pos.x, pos.y
                )
            }
            Self::DuplicateRoomZoneSeed { first, second, pos } => {
                write!(
                    f,
                    "rooms {first} and {second} share connected partition at ({}, {}) (missing dividing wall/door)",
                    pos.x, pos.y
                )
            }
            Self::InvalidCleanlinessPermille { room_id, value } => {
                write!(
                    f,
                    "room {room_id} cleanliness permille {value} exceeds 1000"
                )
            }
            Self::InvalidAmbientExposure { sample_id, reason } => {
                write!(f, "sample {sample_id} thermal exposure invalid: {reason}")
            }
            Self::InvalidSopOrOrder { reason } => {
                write!(f, "invalid SOP/order catalog: {reason}")
            }
            Self::InvalidProficiency { worker_id } => write!(f, "zero work rate for {worker_id}"),
            Self::InvalidAirlock { door_id } => write!(f, "invalid capacity for {door_id}"),
            Self::InvalidWorkerErgonomics { worker_id, reason } => {
                write!(f, "worker {worker_id} ergonomics invalid: {reason}")
            }
            _ => unreachable!("handled in Display::fmt"),
        }
    }
}

impl std::error::Error for ScenarioError {}
