use super::{ActionBlock, ActionCheck, ActionPhase, PhysicalEventKind, World};
use crate::{ProcessId, ServiceDef, SimTick, StationId, WorkerId};
impl World {
    pub(super) fn check_maintenance(
        &self,
        station: StationId,
        operator: WorkerId,
        generation: u64,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        let def = st.equipment.service.ok_or(ActionBlock::ModeUnavailable)?;
        if !st.service_state.spare_committed
            && let Some(id) = def.spare
            && self.reagents.get(&id).is_none_or(|r| r.reservable() == 0)
        {
            return Err(ActionBlock::MissingSupply);
        }
        if st.service_state.generation != generation {
            return Err(ActionBlock::WrongProcess);
        }
        if st.service_state.worked == 0
            || st.service_state.job.is_some()
            || self.reservations.is_reserved(station)
            || (!st.service_state.fault && st.running_id().is_some())
        {
            return Err(ActionBlock::StationBusy);
        }
        let w = &self.workers[self.available_operator(operator)?];
        if !st.has_interaction_spot(w.pos) {
            return Err(ActionBlock::WrongPosition);
        }
        if !st.service_state.spare_committed
            && let Some(id) = def.spare
            && !self.can_reach(w.pos, self.reagents[&id].interaction_pos)
        {
            return Err(ActionBlock::Unreachable);
        }
        if !st.service_state.spare_committed
            && let Some(part) = def.spare
            && self.reagents[&part].interaction_pos != w.pos
        {
            return Err(ActionBlock::WrongPosition);
        }
        if self.institution.enforce_skills && !w.skills.satisfies(def.required_skill) {
            return Err(ActionBlock::MissingSkill);
        }
        self.credential_gate(operator, station, ActionPhase::Start)
    }
    pub(in crate::world) fn service_interval_owners(&self) -> Vec<(usize, ProcessId, ServiceDef)> {
        self.stations
            .iter()
            .enumerate()
            .filter(|(i, s)| s.needs_service_check() && self.monitoring_admits(*i))
            .filter_map(|(i, s)| Some((i, s.running_id()?, s.equipment.service?)))
            .collect()
    }
    pub(in crate::world) fn finish_service_intervals(
        &mut self,
        owners: Vec<(usize, ProcessId, ServiceDef)>,
        now: SimTick,
    ) {
        for (i, process, def) in owners {
            let st = &mut self.stations[i];
            if st.service_state.worked_interval(def) {
                self.physical_events.push(
                    now,
                    PhysicalEventKind::EquipmentFault {
                        station: st.id,
                        process,
                    },
                );
            }
        }
    }
}
