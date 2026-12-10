use super::super::World;
use crate::ids::{SampleId, StationId, TaskId, WorkerId};
use crate::material::Inventory;
use crate::scenario::GridPos;
use crate::task::{SampleFlowSpec, TaskNode, TaskStatus};
use crate::time::SimTick;

type UnloadCandidate = (usize, TaskId, StationId, SampleId, u64);

impl World {
    /// Cancellation recovery uses the station skill and credential gates, even for zero-attention dispatch.
    pub(in crate::world) fn dispatch_cancelling_unloads(&mut self, now: SimTick) {
        for (_t_idx, task_id, st_id, sample_id, unload_ticks) in
            self.collect_cancelling_unload_candidates()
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
            let Some((drafted_from_wait, w_id, w_idx)) =
                self.pick_unload_worker(st_id, st_inter, 0, None)
            else {
                continue;
            };
            if drafted_from_wait {
                self.expect_wf_mut().wait_queue.remove_by_worker(w_id);
            }
            self.launch_sample_unload_job(w_idx, task_id, st_id, sample_id, unload_ticks, 0, now);
        }
    }

    pub(super) fn collect_normal_unload_candidates(&self) -> Vec<UnloadCandidate> {
        self.collect_unload_candidates(false)
    }

    fn collect_cancelling_unload_candidates(&self) -> Vec<UnloadCandidate> {
        self.collect_unload_candidates(true)
    }

    fn collect_unload_candidates(&self, only_cancelling: bool) -> Vec<UnloadCandidate> {
        self.expect_wf()
            .tasks
            .iter_nodes()
            .enumerate()
            .filter_map(|(idx, node)| {
                let TaskNode::Atomic {
                    id,
                    spec,
                    status,
                    cancel_requested,
                    ..
                } = node
                else {
                    return None;
                };
                let SampleFlowSpec::Single {
                    sample_id,
                    source_station,
                    ..
                } = spec.material.sample_flow
                else {
                    return None;
                };
                let bound_st = node.effective_station()?;
                if self
                    .workers
                    .iter()
                    .any(|w| w.cur_job.as_ref().and_then(|j| self.wf_job_task(j.id)) == Some(*id))
                {
                    return None;
                }
                let unload_st_id =
                    if !only_cancelling && matches!(status, TaskStatus::AwaitingUnload { .. }) {
                        bound_st
                    } else if only_cancelling
                        && *cancel_requested
                        && matches!(status, TaskStatus::Cancelling { .. })
                    {
                        if self.sample_available_to_unload(bound_st, sample_id) {
                            bound_st
                        } else if let Some(src) = source_station
                            && Inventory::output_samples_of(&self.samples, src).contains(&sample_id)
                        {
                            src
                        } else {
                            return None;
                        }
                    } else {
                        return None;
                    };
                if self.sample_available_to_unload(unload_st_id, sample_id)
                    && !self.reservations.is_reserved(unload_st_id)
                {
                    Some((idx, *id, unload_st_id, sample_id, spec.time.unload_ticks))
                } else {
                    None
                }
            })
            .collect()
    }

    pub(super) fn pick_unload_worker(
        &mut self,
        station_id: StationId,
        st_inter: GridPos,
        required_attention: u16,
        require_on_duty_at: Option<SimTick>,
    ) -> Option<(bool, WorkerId, usize)> {
        let candidate_workers: Vec<(bool, WorkerId, usize, GridPos)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.cur_job.is_none()
                    && !w.pather.moving
                    && Inventory::carried_samples_of(&self.samples, w.id).len()
                        < w.tray_capacity as usize
                    && self
                        .credential_gate(w.id, station_id, crate::ActionPhase::Start)
                        .is_ok()
                    && self
                        .station_idx(station_id)
                        .is_some_and(|i| w.skills.satisfies(self.stations[i].required_skills))
                    && w.available_attention_permille() >= required_attention
                    && require_on_duty_at.is_none_or(|now| w.is_available_for_work(now))
            })
            .filter_map(|(w_idx, w)| {
                let wait_req = self
                    .expect_wf()
                    .wait_queue
                    .iter()
                    .find(|r| r.worker_id == w.id);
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
                    .map(|steps| (in_wait, self.nav.path_ticks(&steps), wid, w_idx))
            })
            .collect();
        idle_workers.sort_by_key(|(in_wait, dist, wid, _)| (*in_wait, *dist, *wid));
        idle_workers
            .first()
            .map(|&(in_wait, _, wid, w_idx)| (in_wait, wid, w_idx))
    }
}
