use crate::ids::{ProcessId, SampleId, StationId, StorageSlotId, WorkerId};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhysicalAction {
    SetupSelfCheck {
        operator: WorkerId,
        station_id: StationId,
        setup_ticks: u64,
        auto_ticks: u64,
    },
    ManualCheck {
        operator: WorkerId,
        station_id: StationId,
        duration_ticks: u64,
    },
    Bench {
        worker_id: WorkerId,
        station_id: StationId,
        operation: crate::BenchAction,
    },
    SanitizeRoom {
        worker_id: WorkerId,
        room_id: crate::RoomId,
        duration_ticks: u64,
    },
    LoadBatch {
        station_id: StationId,
        worker_id: WorkerId,
    },
    DefinedCheck {
        station_id: StationId,
        version: u32,
        operator: WorkerId,
        witness: WorkerId,
    },
    Maintain {
        station_id: StationId,
        operator: WorkerId,
        generation: u64,
    },
    Train {
        station_id: StationId,
        mentor: WorkerId,
        trainee: WorkerId,
    },
    Assess {
        station_id: StationId,
        assessor: WorkerId,
        trainee: WorkerId,
        session: crate::CoopGroupId,
    },
    StartRun {
        station_id: StationId,
        process_id: ProcessId,
        operator: WorkerId,
        remote: bool,
    },
    StartBatchRun {
        station_id: StationId,
        process_id: ProcessId,
    },
    StartBatch {
        station_id: StationId,
        setup_job_id: crate::JobId,
    },
    JointCheck {
        station_id: StationId,
        operator: WorkerId,
        witness: WorkerId,
        witness_skill: crate::SkillMask,
        duration_ticks: u64,
    },
    Supervise {
        process_id: ProcessId,
        worker_id: WorkerId,
        attention_permille: u16,
    },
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
    TakeFromRun {
        worker_id: WorkerId,
        station_id: StationId,
        sample_id: SampleId,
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
    InvalidQuantity,
    ContainerCapacity,
    MissingSkill,
    InstitutionalCredential,
    RoleMismatch,
    IncompatibleBatch,
    MachineUnavailable,
    MissingSupply,
    RoomContaminated,
    ActiveBatch,
    WorkflowBlocked,
    UnknownWorker,
    UnknownStation,
    UnknownRoom,
    InvalidDuration,
    UnknownSample,
    UnknownSlot,
    WorkerBusy,
    WorkerUnavailable,
    InAirlockPassage,
    OffShiftPolicy,
    FatigueRestPolicy,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionCategory {
    Physical,
    Process,
    Credential,
    Workflow,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionPhase {
    Start,
    Ongoing,
    Commit,
}
impl ActionBlock {
    #[must_use]
    pub const fn category(self) -> ActionCategory {
        match self {
            Self::MissingSkill | Self::InstitutionalCredential => ActionCategory::Credential,
            Self::ModeUnavailable
            | Self::MachineUnavailable
            | Self::RoomContaminated
            | Self::Compromised => ActionCategory::Process,
            Self::WorkflowBlocked | Self::OffShiftPolicy | Self::FatigueRestPolicy => {
                ActionCategory::Workflow
            }
            _ => ActionCategory::Physical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDiagnostic {
    pub action: PhysicalAction,
    pub phase: ActionPhase,
    pub refusal: Option<ActionBlock>,
}
