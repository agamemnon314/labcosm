use crate::{GridPos, SampleId, StorageSlotId, WorkerAction, WorkerObservation};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CourierPolicy {
    Fifo,
    ExposureFirst,
}
impl CourierPolicy {
    /// The host assigns destination slots in arrival order. All changing facts come from the port.
    pub fn next(
        self,
        o: &WorkerObservation,
        orders: &[(SampleId, StorageSlotId)],
    ) -> Option<WorkerAction> {
        if o.worker.busy || o.worker.moving || o.worker.recovering_fatigue {
            return None;
        }
        let at = |pos: GridPos, action| {
            if o.worker.pos == pos {
                action
            } else {
                WorkerAction::MoveWorker { destination: pos }
            }
        };
        if let Some(sample) = o.carried_samples.first() {
            let (_, dest) = orders.iter().find(|(id, _)| *id == sample.sample_id)?;
            let slot = o
                .visible_slots
                .iter()
                .find(|s| s.slot_id == *dest && s.occupant.is_none())?;
            return Some(at(
                slot.interaction_pos,
                WorkerAction::PlaceSample {
                    sample_id: sample.sample_id,
                    slot_id: *dest,
                },
            ));
        }
        if let Some(st) = o.stations.iter().find(|s| s.fault && !s.under_repair) {
            return Some(at(
                *st.interaction_spots.first()?,
                WorkerAction::Maintain {
                    station_id: st.station_id,
                    generation: st.service_generation?,
                },
            ));
        }
        let (_, slot, sample) = orders
            .iter()
            .enumerate()
            .filter_map(|(i, (id, target))| {
                let slot = o.visible_slots.iter().find(|s| {
                    s.slot_id != *target && s.occupant.as_ref().is_some_and(|v| v.sample_id == *id)
                })?;
                let sample = slot.occupant.as_ref()?;
                let slack = sample
                    .max_ambient_exposure_ticks
                    .unwrap_or(u32::MAX)
                    .saturating_sub(sample.ambient_exposure_ticks);
                let key = match self {
                    Self::Fifo => (i as u64, *id),
                    Self::ExposureFirst => (u64::from(slack), *id),
                };
                Some((key, slot, sample))
            })
            .min_by_key(|x| x.0)?;
        Some(at(
            slot.interaction_pos,
            WorkerAction::PickupSample {
                sample_id: sample.sample_id,
                slot_id: slot.slot_id,
            },
        ))
    }
}
