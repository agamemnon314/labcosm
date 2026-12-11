use crate::{BenchAction, SampleId, StationId, WorkerAction, WorkerObservation};
/// Local controller for the three labelled carriers on the demonstration bench.
pub fn aliquot_demo_action(o: &WorkerObservation) -> Option<WorkerAction> {
    if o.worker.active_job_id.is_some() {
        return None;
    }
    for slot in &o.visible_slots {
        if let Some(sample) = &slot.occupant
            && o.quantities
                .containers
                .iter()
                .any(|c| c.carrier == sample.sample_id)
        {
            return Some(WorkerAction::PickupSample {
                sample_id: sample.sample_id,
                slot_id: slot.slot_id,
            });
        }
    }
    let source = SampleId(1);
    let mother = o
        .quantities
        .containers
        .iter()
        .find(|c| c.carrier == source)?;
    for destination in [SampleId(2), SampleId(3)] {
        if o.quantities
            .containers
            .iter()
            .any(|c| c.carrier == destination && c.units == 0)
            && !o.quantities.transfers.iter().any(|t| t.to == destination)
        {
            return Some(WorkerAction::Bench {
                station_id: StationId(1),
                operation: BenchAction::Aliquot {
                    source,
                    portion: mother.portion?,
                    destination,
                    units: 4,
                },
            });
        }
    }
    if o.tick.0 < 10 {
        return None;
    }
    let first = o
        .quantities
        .readings
        .iter()
        .find(|r| r.input.carrier == SampleId(2));
    let carrier = match first {
        None => SampleId(2),
        Some(r)
            if r.value < 100
                && !o
                    .quantities
                    .readings
                    .iter()
                    .any(|r| r.input.carrier == SampleId(3)) =>
        {
            SampleId(3)
        }
        _ => return None,
    };
    let portion = o
        .quantities
        .containers
        .iter()
        .find(|c| c.carrier == carrier)?
        .portion?;
    Some(WorkerAction::Bench {
        station_id: StationId(2),
        operation: BenchAction::Measure { carrier, portion },
    })
}
