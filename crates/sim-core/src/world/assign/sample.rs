use crate::{
    AtomicTaskSpec, GridPos, SampleFlowSpec, SampleId, SampleLocation, StationId, TaskBlockReason,
    World,
};
impl World {
    pub(in crate::world) fn resolve_sample_pickup(
        &self,
        sample_id: SampleId,
        source_station: Option<StationId>,
    ) -> Result<GridPos, TaskBlockReason> {
        let Some(s_idx) = self.sample_idx(sample_id) else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };
        let smp = &self.samples[s_idx];
        if smp.thermally_compromised {
            return Err(TaskBlockReason::SampleThermallyCompromised {
                sample_id,
                exposure_ticks: smp.ambient_exposure_ticks,
                max_exposure_ticks: smp.max_ambient_exposure_ticks.unwrap_or(0),
            });
        }
        if matches!(
            smp.claim,
            Some(
                crate::MaterialClaim::Job(_)
                    | crate::MaterialClaim::Process(_)
                    | crate::MaterialClaim::Batch(_)
            )
        ) {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        }
        let pickup_pos = match (source_station, smp.location) {
            (Some(src), SampleLocation::StationOutput { station_id: loc_st })
                if src == loc_st && self.source_output_ready(sample_id, src) =>
            {
                self.station_idx(src)
                    .map(|i| self.stations[i].interaction_pos)
            }
            (Some(src), SampleLocation::StorageSlot { slot_id })
                if self.can_resume_handoff(sample_id, src) =>
            {
                self.slot_idx(slot_id)
                    .map(|i| self.storage_slots[i].interaction_pos)
            }
            (None, SampleLocation::StorageSlot { slot_id }) => self
                .slot_idx(slot_id)
                .map(|i| self.storage_slots[i].interaction_pos),
            _ => None,
        };
        pickup_pos.ok_or(TaskBlockReason::SampleUnavailable { sample_id })
    }

    pub(super) fn compromised_output(&self, spec: &AtomicTaskSpec) -> Option<TaskBlockReason> {
        if let SampleFlowSpec::Single {
            sample_id,
            source_station: Some(st),
            ..
        } = spec.material.sample_flow
            && let Some(s) = self.sample_idx(sample_id).map(|i| &self.samples[i])
            && s.thermally_compromised
            && s.location == (SampleLocation::StationOutput { station_id: st })
        {
            return Some(TaskBlockReason::SampleThermallyCompromised {
                sample_id,
                exposure_ticks: s.ambient_exposure_ticks,
                max_exposure_ticks: s.max_ambient_exposure_ticks.unwrap_or(0),
            });
        }
        None
    }
}
