use super::World;
use crate::{
    ActionBlock, ActionCheck, ActionPhase, BenchAction, BenchExecution, BenchKind, FacilityRole,
    JobCondition, SampleLocation, SimTick, StationId, WorkerId,
};
impl World {
    pub(super) fn check_bench(
        &self,
        worker: WorkerId,
        station: StationId,
        op: BenchAction,
    ) -> ActionCheck {
        let wi = self.available_operator(worker)?;
        let i = self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?;
        let st = &self.stations[i];
        let def = st.equipment.bench.ok_or(ActionBlock::ModeUnavailable)?;
        self.check_station_action(
            Some(wi),
            station,
            FacilityRole::Process,
            None,
            ActionPhase::Start,
        )?;
        if self.reservations.is_reserved(station) || st.autonomous_process.is_some() {
            return Err(ActionBlock::StationBusy);
        }
        if !st.has_interaction_spot(self.workers[wi].pos) {
            return Err(ActionBlock::WrongPosition);
        }
        self.check_bench_carriers(worker, def.kind, op)?;
        self.quantities.check(op)
    }
    fn check_bench_carriers(
        &self,
        worker: WorkerId,
        kind: BenchKind,
        op: BenchAction,
    ) -> ActionCheck {
        let held = |s| {
            self.sample_idx(s).is_some_and(|n| {
                self.samples[n].location == SampleLocation::CarriedBy { worker_id: worker }
            })
        };
        match op {
            BenchAction::Measure { carrier, .. } => {
                if kind != BenchKind::Measure {
                    return Err(ActionBlock::ModeUnavailable);
                }
                if !held(carrier) {
                    return Err(ActionBlock::WrongLocation);
                }
            }
            BenchAction::Aliquot {
                source,
                destination,
                ..
            } => {
                if kind != BenchKind::Aliquot {
                    return Err(ActionBlock::ModeUnavailable);
                }
                if !held(source) || !held(destination) {
                    return Err(ActionBlock::WrongLocation);
                }
            }
        }
        Ok(())
    }
    pub(super) fn begin_bench(
        &mut self,
        operation: BenchAction,
        station: StationId,
        now: SimTick,
    ) -> BenchExecution {
        let mut exec = BenchExecution {
            signal: None,
            process: self.ids.alloc_process_id(),
            station,
            operation,
        };
        exec.signal = self.quantities.withdraw(exec, now);
        exec
    }
    pub(super) fn end_bench(
        &mut self,
        exec: BenchExecution,
        condition: JobCondition,
        now: SimTick,
    ) {
        if condition == JobCondition::Succeeded {
            self.quantities.finish(exec, now);
        }
    }
    pub(super) fn validate_bench_state(&self) -> Result<(), String> {
        self.quantities.validate(
            |id| self.sample_idx(id).is_some(),
            self.now_tick(),
            self.ids.next_process_id,
        )?;
        for w in &self.workers {
            let Some((j, e)) = w.cur_job.as_ref().and_then(|j| Some((j, j.bench?))) else {
                continue;
            };
            if j.target_station != Some(e.station)
                || e.process.0 == 0
                || e.process.0 >= self.ids.next_process_id
            {
                return Err("invalid bench identity".into());
            }
            let kind = self
                .station_idx(e.station)
                .and_then(|i| self.stations[i].equipment.bench)
                .ok_or("missing bench")?
                .kind;
            self.check_bench_carriers(w.id, kind, e.operation)
                .map_err(|_| "invalid bench custody")?;
            if !self.quantities.check_pending(e) {
                return Err("invalid pending bench operation".into());
            }
        }
        Ok(())
    }
}
