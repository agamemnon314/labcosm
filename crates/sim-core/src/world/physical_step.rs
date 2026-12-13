use crate::ids::{JobId, ReagentId, SampleId, StationId, WorkerId};
use crate::job::JobCondition;

#[derive(Default)]
pub(in crate::world) struct PhysicalStepOutcome {
    pub state_freed: bool,
    pub started_rest: Vec<WorkerId>,
    pub moved_from_airlock: Vec<usize>,
    pub loaded_samples: Vec<SampleId>,
    pub consumed_reagents: Vec<(JobId, ReagentId, u32)>,
    pub unloads: Vec<(SampleId, StationId, WorkerId, JobId)>,
    pub placements: Vec<(SampleId, WorkerId, JobId)>,
    pub interrupted_jobs: Vec<(usize, JobId)>,
    pub finished_workers: Vec<(usize, JobCondition)>,
}

use super::World;
use crate::{GridPos, SimTick};
use std::collections::BTreeSet;

pub(super) trait IntervalHooks {
    const DEFER: bool = false;
    fn before(_: &mut World) -> Vec<GridPos> {
        Vec::new()
    }
    fn at_clock(_: &mut World) {}
    fn unattended(_: &mut World, _: SimTick) -> bool {
        false
    }
    fn after_stations(_: &mut World, _: &PhysicalStepOutcome, _: SimTick) {}
    fn jobs(_: &World) -> (BTreeSet<JobId>, BTreeSet<JobId>) {
        Default::default()
    }
    fn expired(w: &mut World, i: usize, _: JobId, now: SimTick) {
        if !w.finish_direct_group(i, JobCondition::InterruptForced, now, &BTreeSet::new()) {
            w.cleanup_current_job(i, JobCondition::InterruptForced, now);
        }
    }
    fn after_worker(
        _: &mut World,
        _: usize,
        _: GridPos,
        _: &mut PhysicalStepOutcome,
        _: SimTick,
    ) -> bool {
        false
    }
    fn after_tick(w: &mut World, now: SimTick, _: bool, _: PhysicalStepOutcome) {
        w.handoff_off_duty(now);
    }
}
pub(super) struct Unmanaged;
impl IntervalHooks for Unmanaged {}
impl World {
    pub(super) fn advance_interval<H: IntervalHooks>(&mut self) -> SimTick {
        let shedding = H::before(self);
        let mut blocked = self.airlock_blocked_workers();
        self.route_to_passing_bays(&mut blocked);
        let activity = self.sample_interval(&blocked, &shedding);
        let now = self.clock.increment_tick();
        H::at_clock(self);
        self.step_thermal_exposure_tick(now);
        self.step_room_reserves();

        let mut state_freed = H::unattended(self, now);
        let serviced = self.service_interval_owners();
        state_freed |= self.tick_autonomous_stations(now);
        let (batch_freed, batch_logs) = self.tick_batch_stations(now);
        state_freed |= batch_freed;
        self.finish_service_intervals(serviced, now);
        let mut out = PhysicalStepOutcome::default();
        H::after_stations(self, &out, now);
        self.record_batch_completion_logs(&batch_logs, now);
        for i in 0..self.workers.len() {
            if let Some(jid) = self.detect_expired_authorization(i, now) {
                H::expired(self, i, jid, now);
                state_freed = true;
            }
        }
        let (paused_jobs, managed_jobs) = H::jobs(self);
        state_freed |= self.interrupt_faulted_checks(now, &managed_jobs);
        let frozen_coop_jobs = self.compute_frozen_coop_jobs(now, &managed_jobs);
        for w_idx in 0..self.workers.len() {
            if blocked.contains(&self.workers[w_idx].id) {
                continue;
            }
            let before = self.workers[w_idx].pos;
            state_freed |= self.step_worker_tick(
                w_idx,
                now,
                &frozen_coop_jobs,
                &paused_jobs,
                &managed_jobs,
                H::DEFER,
                &mut out,
            );
            state_freed |= H::after_worker(self, w_idx, before, &mut out, now);
        }
        self.step_environment_tick(&activity, now);
        let (ergo_changed, started_rest) = self.step_worker_ergonomics_tick(&activity, now);
        state_freed |= ergo_changed;
        out.started_rest = started_rest;
        H::after_tick(self, now, state_freed, out);
        let (paused_after, _) = H::jobs(self);
        self.refresh_groups(&paused_after);
        self.refresh_airlocks();
        self.finish_safe_stops();
        debug_assert_eq!(self.validate_invariants(), Ok(()));
        now
    }
}
