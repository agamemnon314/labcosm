use crate::{JobId, SampleId, SimTick, World};

impl World {
    pub(in crate::world) fn account_route_interval(&mut self, w: usize) {
        let worker = &self.workers[w];
        let Some(job) = &worker.cur_job else { return };
        let id: JobId = job.id;
        let task = if let Some(route) = self.workflow.routes.get(&id) {
            route.task
        } else if job.kind.requires_mode()
            && !job.kind.is_batch_load()
            && job.primary_sample().is_some()
            && job
                .target_station
                .and_then(|s| self.station_idx(s))
                .is_some_and(|i| self.stations[i].physical_mode.is_some())
        {
            let Some(task) = job.task_id else { return };
            task
        } else {
            return;
        };
        if worker
            .cur_driver
            .as_ref()
            .is_none_or(|d| d.holding_end_gate || d.holding_for_recovery)
        {
            return;
        }
        let timing = self.workflow.timings.entry(task).or_default();
        let count = if worker.pather.moving {
            &mut timing.walk
        } else {
            &mut timing.manual
        };
        *count = count.saturating_add(1);
    }

    pub(in crate::world) fn reject_compromised_return(
        &mut self,
        i: usize,
        sample: SampleId,
        now: SimTick,
    ) -> bool {
        let task = self.tasks.get(i).id();
        if self.cancellation_requested(task)
            || !self
                .sample_idx(sample)
                .is_some_and(|s| self.samples[s].thermally_compromised)
        {
            return false;
        }
        self.tasks.mark_cancelled(i, now);
        self.logs.record(
            now,
            "quality_rejected",
            format!("[{task}] {sample} 温敏失活，实物已归位，不交付合格产出"),
        );
        true
    }
}
