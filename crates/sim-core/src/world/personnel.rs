use super::{Command, CommandOutcome, PhysicalAction, WorkerObservation, World};
use crate::{GridPos, ProcessId, RoomId, SampleId, StationId, StorageSlotId, WorkerId};

/// Local requests with the acting person supplied by the trusted host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerAction {
    Bench {
        station_id: StationId,
        operation: crate::BenchAction,
    },
    Control(super::WorkerControl),
    MoveWorker {
        destination: GridPos,
    },
    PickupSample {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
    PlaceSample {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
    TakeFromRun {
        station_id: StationId,
        sample_id: SampleId,
        process_id: ProcessId,
    },
    StartRun {
        station_id: StationId,
        process_id: ProcessId,
        remote: bool,
    },
    Maintain {
        station_id: StationId,
        generation: u64,
    },
    SanitizeRoom {
        room_id: RoomId,
        duration_ticks: u64,
    },
    Supervise {
        process_id: ProcessId,
        attention_permille: u16,
    },
    LoadSelection {
        station_id: StationId,
        version: u32,
        samples: Vec<SampleId>,
    },
}
/// A trusted host lends this capability to a single worker controller.
/// There is deliberately no access to the underlying World, clock or intervention API.
/// ```compile_fail
/// fn misuse(p: &mut sim_core::WorkerPort<'_>, c: sim_core::Command) { p.apply_command(c); }
/// ```
pub struct WorkerPort<'w> {
    world: &'w mut World,
    person: WorkerId,
}
impl World {
    pub fn worker_port(&mut self, person: WorkerId) -> Option<WorkerPort<'_>> {
        self.worker_idx(person)?;
        Some(WorkerPort {
            world: self,
            person,
        })
    }
}
impl WorkerPort<'_> {
    pub fn observe(&self) -> WorkerObservation {
        self.world
            .observe_worker(self.person)
            .expect("person exists for this borrow")
    }
    pub fn submit(&mut self, request: WorkerAction) -> CommandOutcome {
        let worker_id = self.person;
        let action = match request {
            WorkerAction::Bench {
                station_id,
                operation,
            } => PhysicalAction::Bench {
                worker_id,
                station_id,
                operation,
            },
            WorkerAction::Control(request) => {
                return self
                    .world
                    .apply_command(Command::WorkerControl { worker_id, request });
            }
            WorkerAction::MoveWorker { destination } => PhysicalAction::MoveWorker {
                worker_id,
                destination,
            },
            WorkerAction::PickupSample { sample_id, slot_id } => PhysicalAction::PickupSample {
                worker_id,
                sample_id,
                slot_id,
            },
            WorkerAction::PlaceSample { sample_id, slot_id } => PhysicalAction::PlaceSample {
                worker_id,
                sample_id,
                slot_id,
            },
            WorkerAction::TakeFromRun {
                station_id,
                sample_id,
                process_id,
            } => PhysicalAction::TakeFromRun {
                worker_id,
                station_id,
                sample_id,
                process_id,
            },
            WorkerAction::StartRun {
                station_id,
                process_id,
                remote,
            } => PhysicalAction::StartRun {
                operator: worker_id,
                station_id,
                process_id,
                remote,
            },
            WorkerAction::Maintain {
                station_id,
                generation,
            } => PhysicalAction::Maintain {
                operator: worker_id,
                station_id,
                generation,
            },
            WorkerAction::SanitizeRoom {
                room_id,
                duration_ticks,
            } => PhysicalAction::SanitizeRoom {
                worker_id,
                room_id,
                duration_ticks,
            },
            WorkerAction::Supervise {
                process_id,
                attention_permille,
            } => PhysicalAction::Supervise {
                worker_id,
                process_id,
                attention_permille,
            },
            WorkerAction::LoadSelection {
                station_id,
                version,
                samples,
            } => {
                return self.world.apply_command(Command::LoadSelection {
                    worker_id,
                    station_id,
                    version,
                    samples,
                });
            }
        };
        self.world.apply_command(Command::SubmitAction { action })
    }
}
