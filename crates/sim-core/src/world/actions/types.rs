use crate::ids::{ProcessId, SampleId, StationId, StorageSlotId, WorkerId};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhysicalAction {
    PickupSample {
        worker_id: WorkerId,
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
    MoveWorker {
        worker_id: WorkerId,
        destination: GridPos,
    },
    LoadChamber {
        worker_id: WorkerId,
        sample_id: SampleId,
        station_id: StationId,
    },
    StartProcess {
        station_id: StationId,
        process_id: ProcessId,
    },
    UnloadChamber {
        worker_id: WorkerId,
        sample_id: SampleId,
        station_id: StationId,
    },
    PlaceSample {
        worker_id: WorkerId,
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionBlock {
    UnknownWorker,
    UnknownStation,
    UnknownSample,
    UnknownSlot,
    WorkerBusy,
    WorkerUnavailable,
    AttentionExceeded,
    WrongPosition,
    Unreachable,
    TrayFull,
    SampleClaimed,
    WrongLocation,
    SlotOccupied,
    StationBusy,
    ModeUnavailable,
    WrongProcess,
    NotLoaded,
    StillRunning,
    Compromised,
}
pub type ActionCheck = Result<(), ActionBlock>;
