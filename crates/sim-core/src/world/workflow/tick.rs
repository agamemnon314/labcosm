use super::super::{
    World,
    physical_step::{IntervalHooks, PhysicalStepOutcome},
};
use crate::{GridPos, JobId, SimTick};
use std::collections::BTreeSet;

pub(in crate::world) struct Mounted;
impl IntervalHooks for Mounted {
    const DEFER: bool = true;
    fn before(w: &mut World) -> Vec<GridPos> {
        w.step_workflow_pre_tick().extra_shedding
    }
    fn at_clock(w: &mut World) {
        w.accrue_step_tick_costs();
    }
    fn unattended(w: &mut World, now: SimTick) -> bool {
        w.tick_unattended_unbound(now)
    }
    fn after_stations(w: &mut World, out: &PhysicalStepOutcome, now: SimTick) {
        w.sync_workflow_events(out, now);
    }
    fn jobs(w: &World) -> (BTreeSet<JobId>, BTreeSet<JobId>) {
        w.workflow_tick_sets()
    }
    fn expired(w: &mut World, i: usize, j: JobId, now: SimTick) {
        w.interrupt_workflow_job(i, j, now);
    }
    fn after_worker(
        w: &mut World,
        i: usize,
        before: GridPos,
        out: &mut PhysicalStepOutcome,
        now: SimTick,
    ) -> bool {
        let freed = w.apply_worker_physical_outcome(out, now);
        freed
            || (before != w.workers[i].pos
                && w.in_airlock(before)
                && w.preemptible_job(i, now).is_some())
    }
    fn after_tick(w: &mut World, now: SimTick, freed: bool, out: PhysicalStepOutcome) {
        w.step_workflow_post_tick(now, freed, out);
    }
}
