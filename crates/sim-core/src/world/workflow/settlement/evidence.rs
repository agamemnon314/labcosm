use super::{E, Origin};
use crate::{SampleId, StationId, TaskStatus, World};
use std::collections::HashSet;

impl World {
    fn valid_physical_source(
        &self,
        origin: Origin,
        source: usize,
        ready: usize,
        sample: Option<SampleId>,
        station: StationId,
    ) -> bool {
        let events = self.physical_events();
        let (Some(done), Some(available)) = (events.get(source), events.get(ready)) else {
            return false;
        };
        if ready < source || available.tick < done.tick || available.tick > self.now_tick() {
            return false;
        }
        let matches_source = match origin {
            Origin::Process(process) => {
                done.kind == E::ProcessPhysicallyCompleted { station, process }
            }
            Origin::Batch { process, member } => {
                done.kind
                    == E::BatchMemberCompleted {
                        station,
                        process,
                        member,
                        sample,
                    }
            }
        };
        matches_source
            && sample.map_or(ready == source, |s| {
                self.sample_idx(s).is_some()
                    && available.kind == E::OutputAvailable { station, sample: s }
                    && !events[source + 1..ready]
                        .iter()
                        .any(|e| e.kind == available.kind)
            })
    }

    pub(in crate::world) fn validate_settlements(&self) -> Result<(), String> {
        let mut used = HashSet::new();
        let events = self.physical_events();
        for n in self.expect_wf().tasks.iter_nodes() {
            if let Some(TaskStatus::AwaitingUnload {
                station_id,
                sample_id,
                ..
            }) = n.atomic_status()
                && self
                    .expect_wf()
                    .adapter
                    .pending
                    .get(&n.id())
                    .is_none_or(|p| {
                        p.sample != Some(*sample_id) || p.record.station_id != Some(*station_id)
                    })
            {
                return Err(format!("missing return receipt for {}", n.id()));
            }
        }
        for w in &self.workers {
            if let Some(job) = &w.cur_job
                && let Some(task) = self.wf_job_task(job.id)
                && !self.cancellation_requested(task)
                && (job.kind.is_unload_return() || self.has_return_route(job.id))
                && !self.expect_wf().adapter.pending.contains_key(&task)
            {
                return Err(format!("missing active return receipt for {task}"));
            }
        }
        for (&task, p) in &self.expect_wf().adapter.pending {
            let node = self
                .expect_wf()
                .tasks
                .find_node(task)
                .ok_or_else(|| format!("unknown order {task}"))?;
            let Some(station) = p.record.station_id else {
                return Err(format!("missing equipment for {task}"));
            };
            let holding = matches!(node.atomic_status(),Some(TaskStatus::HoldingForEndGate{station_id:Some(s),worker_id:None,job_id:None,..}) if *s==station);
            let valid_delivery=p.delivered.is_none_or(|k|events.get(k).is_some_and(|e|k>=p.ready && e.tick<=self.now_tick()
                && (k==p.ready && (p.sample.is_none() || p.handoff) || matches!(e.kind,E::SamplePlaced{sample,..} if Some(sample)==p.sample))));
            if !used.insert(p.source)
                || !self.valid_physical_source(p.origin, p.source, p.ready, p.sample, station)
                || node.is_terminal()
                || p.record.task_id != Some(task)
                || holding != p.delivered.is_some()
                || p.record.completed_tick < events[p.ready].tick
                || p.record.completed_tick > self.now_tick()
                || p.manual.is_some_and(|(w, j)| {
                    self.worker_idx(w).is_none()
                        || p.sample
                            .is_none_or(|s| self.custody_receipt(s, w) != Some(j))
                })
                || !valid_delivery
            {
                return Err(format!("invalid settlement for {task}"));
            }
        }
        for (&sample, h) in &self.expect_wf().adapter.handoffs {
            if !self.valid_physical_source(h.origin, h.source, h.ready, Some(sample), h.station)
                || h.history == 0
                || self.samples[self.sample_idx(sample).expect("validated sample")]
                    .completed_stations
                    .get(h.history - 1)
                    != Some(&h.station)
                || !matches!(
                    self.expect_wf()
                        .tasks
                        .find_node(h.task)
                        .and_then(|n| n.atomic_status()),
                    Some(TaskStatus::Completed { .. })
                )
            {
                return Err(format!("invalid handoff for {sample}"));
            }
        }
        Ok(())
    }
}
