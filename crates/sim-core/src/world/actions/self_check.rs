use super::{ActionBlock, ActionCheck, ActionPhase, PhysicalAction, World};
use crate::material::Inventory;

impl World {
    pub(super) fn check_self_check(&self, action: PhysicalAction) -> ActionCheck {
        use PhysicalAction::*;
        match action {
            SetupSelfCheck {
                operator,
                station_id,
                setup_ticks,
                auto_ticks,
            } => {
                if auto_ticks == 0 {
                    return Err(ActionBlock::InvalidDuration);
                }
                let st = &self.stations[self
                    .station_idx(station_id)
                    .ok_or(ActionBlock::UnknownStation)?];
                if st.equipment.named_start
                    || st.equipment.remote_console.is_some()
                    || st.physical_mode.is_some()
                    || st.equipment.thermal_cycle.is_some()
                {
                    return Err(ActionBlock::ModeUnavailable);
                }
                self.check_action(&ManualCheck {
                    operator,
                    station_id,
                    duration_ticks: setup_ticks,
                })
            }
            ManualCheck {
                operator,
                station_id,
                duration_ticks,
            } => {
                let i = self.available_operator(operator)?;
                let s = self
                    .station_idx(station_id)
                    .ok_or(ActionBlock::UnknownStation)?;
                let station = &self.stations[s];
                if duration_ticks == 0 {
                    return Err(ActionBlock::InvalidDuration);
                }
                if station.equipment.operation.is_some() || station.equipment.joint_witness {
                    return Err(ActionBlock::ModeUnavailable);
                }
                if self.station_is_busy(station_id)
                    || self.reservations.reserved_by(station_id).is_some()
                    || station.autonomous_process.is_some()
                    || Inventory::output_sample_of(&self.samples, station_id).is_some()
                {
                    return Err(ActionBlock::StationBusy);
                }
                self.check_station_action(
                    Some(i),
                    station_id,
                    crate::FacilityRole::Process,
                    None,
                    ActionPhase::Start,
                )?;
                if !self.can_reach(self.workers[i].pos, station.interaction_pos) {
                    return Err(ActionBlock::Unreachable);
                }
                Ok(())
            }
            _ => Err(ActionBlock::ModeUnavailable),
        }
    }
}
