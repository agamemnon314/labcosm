use super::{ActionBlock, ActionCheck, CommandOutcome, PhysicalAction, RejectReason, World};
use crate::{BatchProcessMode, OperationDef, SampleId, StationId, WorkerId};
impl World {
    pub(super) fn defined_check(
        &self,
        id: StationId,
        version: u32,
    ) -> Result<(crate::SkillMask, u64), ActionBlock> {
        match self.equipment(id).and_then(|c| c.operation) {
            Some(crate::OperationDef::Check {
                version: v,
                witness_skill,
                duration,
            }) if v.get() == version => Ok((witness_skill, duration.get())),
            _ => Err(ActionBlock::ModeUnavailable),
        }
    }
    pub fn check_selection(
        &self,
        station: StationId,
        worker: WorkerId,
        version: u32,
        ids: &[SampleId],
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        match st.equipment.operation {
            Some(op @ OperationDef::Load { .. }) if op.version() == version => {}
            _ => return Err(ActionBlock::ModeUnavailable),
        }
        if st.batch_spec.mode == BatchProcessMode::Single {
            let [id] = ids else {
                return Err(ActionBlock::IncompatibleBatch);
            };
            self.check_chamber(self.available_operator(worker)?, *id, station, true)
        } else {
            self.check_members(worker, station, ids)
        }
    }
    pub(in crate::world) fn submit_selection(
        &mut self,
        station: StationId,
        worker: WorkerId,
        version: u32,
        mut ids: Vec<SampleId>,
    ) -> CommandOutcome {
        if let Err(reason) = self.check_selection(station, worker, version, &ids) {
            return CommandOutcome::Rejected {
                reason: RejectReason::ActionBlocked { reason },
            };
        }
        ids.sort_unstable();
        if self.stations[self.station_idx(station).expect("checked")]
            .batch_spec
            .mode
            == BatchProcessMode::Single
        {
            crate::world::jobs::physical_sample::launch(
                self,
                PhysicalAction::LoadChamber {
                    worker_id: worker,
                    station_id: station,
                    sample_id: ids[0],
                },
                None,
            )
        } else {
            self.load_selected_batch(station, worker, self.now_tick(), ids)
        }
    }
}
