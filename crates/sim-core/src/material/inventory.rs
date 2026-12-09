use super::{MaterialClaim, ReagentLedger, SampleLocation, SampleState};
use crate::ids::{ReagentId, SampleId, StationId, StorageSlotId, TaskId, WorkerId};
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
    pub(crate) fn carried_samples_of(
        samples: &[SampleState],
        worker_id: WorkerId,
    ) -> Vec<SampleId> {
        samples
            .iter()
            .filter_map(|s| match s.location {
                SampleLocation::CarriedBy { worker_id: wid } if wid == worker_id => Some(s.id),
                _ => None,
            })
            .collect()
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

    #[must_use]
    pub(crate) fn output_samples_of(
        samples: &[SampleState],
        station_id: StationId,
    ) -> Vec<SampleId> {
        samples
            .iter()
            .filter_map(|s| match s.location {
                SampleLocation::StationOutput { station_id: sid } if sid == station_id => {
                    Some(s.id)
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn claim_for_job(
        samples: &mut [SampleState],
        sample_id: SampleId,
        job: crate::JobId,
        task: Option<TaskId>,
    ) {
        let sample = samples
            .iter_mut()
            .find(|s| s.id == sample_id)
            .expect("validated sample");
        sample.claim = Some(MaterialClaim::Job(job));
        sample.task_ref = task;
    }

    pub(crate) fn handoff_to_process(sample: &mut SampleState, process_id: crate::ProcessId) {
        sample.last_process = Some(process_id);
        sample.claim = Some(MaterialClaim::Process(process_id));
    }

    pub(crate) fn handoff_to_batch(
        samples: &mut [SampleState],
        station_id: StationId,
        process_id: crate::ProcessId,
    ) {
        for sample in samples {
            if sample.location == (SampleLocation::InsideStation { station_id }) {
                sample.last_process = Some(process_id);
                sample.claim = Some(MaterialClaim::Batch(station_id));
            }
        }
    }

    pub(crate) fn release_claim(sample: &mut SampleState) {
        sample.claim = match sample.location {
            SampleLocation::StationOutput { station_id } => {
                Some(MaterialClaim::OutputBuffer(station_id))
            }
            _ => None,
        };
        sample.task_ref = None;
    }

    pub(crate) fn record_processing(samples: &mut [SampleState], id: SampleId, station: StationId) {
        if let Some(s) = samples.iter_mut().find(|s| s.id == id) {
            s.completed_stations.push(station);
        }
    }

    pub(crate) fn detach_order(samples: &mut [SampleState], id: SampleId) {
        if let Some(s) = samples.iter_mut().find(|s| s.id == id) {
            s.task_ref = None;
        }
    }

    pub(crate) fn bind_owner(samples: &mut [SampleState], sample_id: SampleId, task_id: TaskId) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.task_ref = Some(task_id);
            if let SampleLocation::StationOutput { station_id } = smp.location {
                smp.claim = Some(MaterialClaim::OutputBuffer(station_id));
            }
        }
    }

    pub(crate) fn clear_owner(
        samples: &mut [SampleState],
        sample_id: SampleId,
        record_completed_station: Option<StationId>,
    ) {
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            Self::release_claim(smp);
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
            && smp.task_ref == expected_task_id
        {
            Self::release_claim(smp);
        }
    }

    pub(crate) fn clear_owner_for_task(samples: &mut [SampleState], task_id: TaskId) {
        for smp in samples {
            if smp.task_ref == Some(task_id) {
                Self::release_claim(smp);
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
            smp.claim = Some(MaterialClaim::OutputBuffer(station_id));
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
        assert!(
            !samples
                .iter()
                .any(|s| s.location == (SampleLocation::StorageSlot { slot_id })),
            "occupied storage slot"
        );
        if let Some(smp) = samples.iter_mut().find(|s| s.id == sample_id) {
            smp.location = SampleLocation::StorageSlot { slot_id };
        }
    }

    pub(crate) fn pickup_reagent_for(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        job: Option<&mut Job>,
        reagent_id: ReagentId,
        amount: u32,
    ) {
        if amount == 0 {
            return;
        }
        if let Some(reag) = ledger {
            reag.try_pickup_reserved(amount)
                .expect("valid reagent reservation for pickup");
        }
        if let Some(j) = job {
            if let Some(pos) = j
                .lease
                .reserved_reagents
                .iter()
                .position(|r| r.reagent_id == reagent_id)
            {
                let rem = j.lease.reserved_reagents[pos]
                    .amount
                    .checked_sub(amount)
                    .expect("job lease reserved_reagents >= pickup amount");
                if rem == 0 {
                    j.lease.reserved_reagents.remove(pos);
                } else {
                    j.lease.reserved_reagents[pos].amount = rem;
                }
            } else {
                panic!("pickup_reagent_for missing lease reservation for {reagent_id}");
            }
        }
        let next = worker
            .carried_reagent_amount(reagent_id)
            .checked_add(amount)
            .expect("worker carried_reagents overflow");
        worker.carried_reagents.insert(reagent_id, next);
    }

    pub(crate) fn return_reagent_for(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        reagent_id: ReagentId,
        amount: u32,
    ) {
        if amount == 0 {
            return;
        }
        let cur = worker.carried_reagent_amount(reagent_id);
        let rem = cur
            .checked_sub(amount)
            .expect("worker carried_reagents >= return amount");
        if rem == 0 {
            worker.carried_reagents.remove(&reagent_id);
        } else {
            worker.carried_reagents.insert(reagent_id, rem);
        }
        if let Some(reag) = ledger {
            reag.try_return_carried(amount)
                .expect("valid carried reagent return");
        }
    }

    pub(crate) fn consume_reagent_for(
        ledger: Option<&mut ReagentLedger>,
        worker: &mut WorkerState,
        reagent_id: ReagentId,
        amount: u32,
    ) {
        if amount == 0 {
            return;
        }
        let cur = worker.carried_reagent_amount(reagent_id);
        let rem = cur
            .checked_sub(amount)
            .expect("worker carried_reagents >= consume amount");
        if rem == 0 {
            worker.carried_reagents.remove(&reagent_id);
        } else {
            worker.carried_reagents.insert(reagent_id, rem);
        }
        if let Some(reag) = ledger {
            reag.try_consume_carried(amount)
                .expect("valid carried reagent consume");
        }
    }

    /// Advances ambient thermal exposure by 1 tick when `is_exposed` is true.
    /// Returns `Some((new_exposure, limit))` on the exact tick `thermally_compromised` flips `false -> true`.
    pub(crate) fn tick_sample_exposure(
        smp: &mut SampleState,
        is_exposed: bool,
    ) -> Option<(u32, u32)> {
        let limit = smp.max_ambient_exposure_ticks?;
        if !is_exposed {
            return None;
        }
        smp.ambient_exposure_ticks = smp.ambient_exposure_ticks.saturating_add(1);
        if !smp.thermally_compromised && smp.ambient_exposure_ticks >= limit {
            smp.thermally_compromised = true;
            return Some((smp.ambient_exposure_ticks, limit));
        }
        None
    }
}
