use super::{ReagentLedger, SampleLocation, SampleState};
use crate::ids::{SampleId, StationId, StorageSlotId, TaskId, WorkerId};
use crate::job::Job;
use crate::worker::WorkerState;

/// Single authoritative writer for sample ownership/locations and worker reagent carries (`R2`).
pub(crate) struct Inventory;

impl Inventory {
    #[must_use]
    pub(crate) fn carried_sample_of(
        samples: &[SampleState],
        worker_id: WorkerId,
    ) -> Option<SampleId> {
        samples.iter().find_map(|s| match s.location {
            SampleLocation::CarriedBy { worker_id: wid } if wid == worker_id => Some(s.id),
            _ => None,
        })
    }

    #[must_use]
    pub(crate) fn output_sample_of(
        samples: &[SampleState],
        station_id: StationId,
    ) -> Option<SampleId> {
        samples.iter().find_map(|s| match s.location {
            SampleLocation::StationOutput { station_id: sid } if sid == station_id => Some(s.id),
            _ => None,
        })
    }

    pub(crate) fn bind_owner(samples: &mut [SampleState], sample_id: SampleId, task_id: TaskId) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.owner_task = Some(task_id);
        }
    }

    pub(crate) fn clear_owner(
        samples: &mut [SampleState],
        sample_id: SampleId,
        record_completed_station: Option<StationId>,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.owner_task = None;
            if let Some(sid) = record_completed_station {
                smp.completed_stations.push(sid);
            }
        }
    }

    pub(crate) fn clear_owner_matching_task(
        samples: &mut [SampleState],
        sample_id: SampleId,
        expected_task_id: Option<TaskId>,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id)
            && smp.owner_task == expected_task_id
        {
            smp.owner_task = None;
        }
    }

    pub(crate) fn clear_owner_for_task(samples: &mut [SampleState], task_id: TaskId) {
        for smp in samples {
            if smp.owner_task == Some(task_id) {
                smp.owner_task = None;
            }
        }
    }

    pub(crate) fn pickup_sample(
        samples: &mut [SampleState],
        sample_id: SampleId,
        worker_id: WorkerId,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.location = SampleLocation::CarriedBy { worker_id };
        }
    }

    pub(crate) fn load_into_station(
        samples: &mut [SampleState],
        sample_id: SampleId,
        station_id: StationId,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.location = SampleLocation::InsideStation { station_id };
        }
    }

    pub(crate) fn move_to_station_output(
        samples: &mut [SampleState],
        sample_id: SampleId,
        station_id: StationId,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            debug_assert!(
                matches!(smp.location, SampleLocation::InsideStation { station_id: s } if s == station_id),
                "expected sample {sample_id} inside station {station_id}, found {:?}",
                smp.location
            );
            smp.location = SampleLocation::StationOutput { station_id };
        }
    }

    pub(crate) fn unload_from_output(
        samples: &mut [SampleState],
        sample_id: SampleId,
        station_id: StationId,
        worker_id: WorkerId,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            debug_assert!(
                matches!(smp.location, SampleLocation::StationOutput { station_id: s } if s == station_id),
                "expected sample {sample_id} at station {station_id} output, found {:?}",
                smp.location
            );
            smp.location = SampleLocation::CarriedBy { worker_id };
        }
    }

    pub(crate) fn place_sample_home(
        samples: &mut [SampleState],
        sample_id: SampleId,
        slot_id: StorageSlotId,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.location = SampleLocation::StorageSlot { slot_id };
        }
    }

    pub(crate) fn pickup_reagent(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        job: Option<&mut Job>,
        amount: u32,
    ) {
        if let Some(reag) = ledger {
            reag.try_pickup_reserved(amount)
                .expect("valid reagent reservation for pickup");
        }
        if let Some(j) = job {
            j.reagent_reserved = j
                .reagent_reserved
                .checked_sub(amount)
                .expect("job reagent_reserved >= pickup amount");
        }
        worker.carried_reagent = worker
            .carried_reagent
            .checked_add(amount)
            .expect("worker carried_reagent overflow");
    }

    pub(crate) fn return_reagent(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        amount: u32,
    ) {
        worker.carried_reagent = worker
            .carried_reagent
            .checked_sub(amount)
            .expect("worker carried_reagent >= return amount");
        if let Some(reag) = ledger {
            reag.try_return_carried(amount)
                .expect("valid carried reagent return");
        }
    }

    pub(crate) fn consume_reagent(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        amount: u32,
    ) {
        worker.carried_reagent = worker
            .carried_reagent
            .checked_sub(amount)
            .expect("worker carried_reagent >= consume_reagent");
        if let Some(reag) = ledger {
            reag.try_consume_carried(amount)
                .expect("valid carried reagent consume");
        }
    }
}
