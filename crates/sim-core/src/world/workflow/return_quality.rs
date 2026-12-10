use crate::{JobId, SampleId, SimTick, World};

impl World {
    pub(in crate::world) fn account_route_interval(&mut self, w: usize) {
        let worker = &self.workers[w];
        let Some(job) = &worker.cur_job else { return };
        let id: JobId = job.id;
        let task = if let Some(route) = self.expect_wf().adapter.routes.get(&id) {
            route.task
        } else if job.kind.requires_mode()
            && !job.kind.is_batch_load()
            && job.primary_sample().is_some()
            && job
                .target_station
                .and_then(|s| self.station_idx(s))
                .is_some_and(|i| self.stations[i].physical_mode.is_some())
        {
            let Some(task) = self.wf_job_task(id) else {
                return;
            };
            task
        } else {
            return;
        };
        let holding = self.wf_is_job_holding_end_gate(id);
        if holding
            || worker
                .cur_driver
                .as_ref()
                .is_none_or(|d| d.holding_for_recovery)
        {
            return;
        }
        let is_moving = worker.pather.moving;
        let timing = self
            .expect_wf_mut()
            .adapter
            .timings
            .entry(task)
            .or_default();
        let count = if is_moving {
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
        let task = self.expect_wf().tasks.get(i).id();
        if self.cancellation_requested(task)
            || !self
                .sample_idx(sample)
                .is_some_and(|s| self.samples[s].thermally_compromised)
        {
            return false;
        }
        self.expect_wf_mut().tasks.mark_cancelled(i, now);
        self.logs.record(
            now,
            "quality_rejected",
            format!("[{task}] {sample} 温敏失活，不交付合格产出"),
        );
        true
    }
}
