use super::super::World;
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::scenario::GridPos;
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn dispatch_awaiting_unloads(&mut self, now: SimTick) {
        let candidates: Vec<(usize, TaskId, StationId, SampleId, u64)> = self
            .tasks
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
                    if self
                        .station_idx(t.station_id)
                        .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    {
                        t.station_id
                    } else if let Some(src) = source_station
                        && self
                            .station_idx(src)
                            .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    {
                        src
                    } else {
                        return None;
                    }
                } else {
                    return None;
                };
                if self
                    .station_idx(unload_st_id)
                    .is_some_and(|si| self.stations[si].output_sample == Some(sample_id))
                    && !self.reservations.is_reserved(unload_st_id)
                {
                    Some((idx, t.id, unload_st_id, sample_id, unload_ticks))
                } else {
                    None
                }
            })
            .collect();

        for (t_idx, task_id, st_id, sample_id, unload_ticks) in candidates {
            if self.reservations.is_reserved(st_id) {
                continue;
            }
            let st_inter =
                self.stations[self.station_idx(st_id).expect("valid station")].interaction_pos;
            let Some(s_idx) = self.sample_idx(sample_id) else {
                continue;
            };
            let home_slot = self.samples[s_idx].home_slot;
            let Some(sl_idx) = self.slot_idx(home_slot) else {
                continue;
            };
            let home_pos = self.storage_slots[sl_idx].interaction_pos;
            if !self.nav.can_reach(st_inter, home_pos) {
                continue;
            }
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
            let Some((drafted_from_wait, _, w_id, w_idx)) = idle_workers.first().copied() else {
                continue;
            };
            if drafted_from_wait {
                self.wait_queue.retain(|r| r.worker_id != w_id);
            }
            self.launch_sample_unload_job(w_idx, task_id, st_id, sample_id, unload_ticks, now);
            let job_id = self.workers[w_idx]
                .cur_job
                .as_ref()
                .map_or(JobId(0), |j| j.id);
            if !self.tasks[t_idx].cancel_requested && job_id.0 != 0 {
                self.tasks[t_idx].status = TaskStatus::InProgress {
                    worker_id: w_id,
                    job_id,
                    started_tick: now,
                };
            }
        }
    }
}
