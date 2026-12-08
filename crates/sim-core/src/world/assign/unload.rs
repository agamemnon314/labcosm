use super::super::World;
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::material::Inventory;
use crate::scenario::GridPos;
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;

type UnloadCandidate = (usize, TaskId, StationId, SampleId, u64);

impl World {
    pub(in crate::world) fn dispatch_awaiting_unloads(&mut self, now: SimTick) {
        for (t_idx, task_id, st_id, sample_id, unload_ticks) in
            self.collect_awaiting_unload_candidates()
        {
            if self.reservations.is_reserved(st_id) {
                continue;
            }
            let st_inter =
                self.stations[self.station_idx(st_id).expect("valid station")].interaction_pos;
            let Some(home_pos) = self
                .sample_idx(sample_id)
                .and_then(|s_idx| self.slot_idx(self.samples[s_idx].home_slot))
                .map(|sl_idx| self.storage_slots[sl_idx].interaction_pos)
            else {
                continue;
            };
            if !self.nav.can_reach(st_inter, home_pos) {
                continue;
            }
            let Some((drafted_from_wait, w_id, w_idx)) = self.pick_unload_worker(st_inter) else {
                continue;
            };
            if drafted_from_wait {
                self.wait_queue.remove_by_worker(w_id);
            }
            self.launch_sample_unload_job(w_idx, task_id, st_id, sample_id, unload_ticks, now);
            let job_id = self.workers[w_idx]
                .cur_job
                .as_ref()
                .map_or(JobId(0), |j| j.id);
            if !self.tasks.get(t_idx).cancel_requested && job_id.0 != 0 {
                self.tasks.mark_in_progress(t_idx, w_id, job_id, now);
            }
        }
    }

    fn collect_awaiting_unload_candidates(&self) -> Vec<UnloadCandidate> {
        self.tasks
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                let TaskKind::SampleProcess {
                    sample_id,
                    unload_ticks,
                    source_station,
                    ..
                } = t.kind
                else {
                    return None;
                };
                if self
                    .workers
                    .iter()
                    .any(|w| w.cur_job.as_ref().and_then(|j| j.task_id) == Some(t.id))
                {
                    return None;
                }
                let unload_st_id = if matches!(t.status, TaskStatus::AwaitingUnload { .. }) {
                    t.station_id
                } else if t.cancel_requested && matches!(t.status, TaskStatus::Cancelling { .. }) {
                    if Inventory::output_sample_of(&self.samples, t.station_id) == Some(sample_id) {
                        t.station_id
                    } else if let Some(src) = source_station
                        && Inventory::output_sample_of(&self.samples, src) == Some(sample_id)
                    {
                        src
                    } else {
                        return None;
                    }
                } else {
                    return None;
                };
                if Inventory::output_sample_of(&self.samples, unload_st_id) == Some(sample_id)
                    && !self.reservations.is_reserved(unload_st_id)
                {
                    Some((idx, t.id, unload_st_id, sample_id, unload_ticks))
                } else {
                    None
                }
            })
            .collect()
    }

    fn pick_unload_worker(&mut self, st_inter: GridPos) -> Option<(bool, WorkerId, usize)> {
        let candidate_workers: Vec<(bool, WorkerId, usize, GridPos)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.cur_job.is_none())
            .filter_map(|(w_idx, w)| {
                let wait_req = self.wait_queue.iter().find(|r| r.worker_id == w.id);
                // Allow drafting a waiting worker only when their waited station is blocked/busy
                // (otherwise grant_station_requests would have already served them).
                if let Some(req) = wait_req
                    && !self.station_is_busy(req.station_id)
                {
                    return None;
                }
                if !self.nav.can_reach(w.pos, st_inter) {
                    return None;
                }
                Some((wait_req.is_some(), w.id, w_idx, w.pos))
            })
            .collect();
        let mut idle_workers: Vec<(bool, u64, WorkerId, usize)> = candidate_workers
            .into_iter()
            .filter_map(|(in_wait, wid, w_idx, wpos)| {
                self.nav
                    .find_path(&mut self.path_ws.0, wpos, st_inter)
                    .map(|steps| (in_wait, steps.len() as u64, wid, w_idx))
            })
            .collect();
        idle_workers.sort_by_key(|(in_wait, dist, wid, _)| (*in_wait, *dist, *wid));
        idle_workers
            .first()
            .map(|&(in_wait, _, wid, w_idx)| (in_wait, wid, w_idx))
    }
}
