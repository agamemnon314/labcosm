use super::super::World;
use crate::ids::{SkillMask, StationId, TaskId, WorkerId};
use crate::reservation::WaitRequest;
use crate::task::{FacilityTarget, SampleFlowSpec, TaskNode, TaskStatus};
use crate::time::SimTick;
use std::collections::HashSet;

impl World {
    pub(in crate::world) fn refresh_worker_requests(&mut self, now: SimTick) -> bool {
        let mut targeted_tasks: HashSet<TaskId> = self
            .expect_wf()
            .wait_queue
            .iter()
            .map(|r| r.task_id)
            .collect();
        let waiting_workers: HashSet<WorkerId> = self
            .expect_wf()
            .wait_queue
            .iter()
            .map(|r| r.worker_id)
            .collect();

        let mut worker_order: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.cur_job.is_none()
                    && w.is_available_for_work(now)
                    && !waiting_workers.contains(&w.id)
            })
            .map(|(idx, w)| (w.id, idx))
            .collect();
        worker_order.sort_by_key(|(wid, _)| *wid);

        let mut added = false;
        for (worker_id, w_idx) in worker_order {
            let worker_pos = self.workers[w_idx].pos;
            let worker_skills = self.workers[w_idx].skills;
            let worker_avail_att = self.workers[w_idx].available_attention_permille();
            if let Some((task_id, station_id)) = self.find_claimable_station_task(
                worker_id,
                worker_pos,
                worker_skills,
                worker_avail_att,
                &targeted_tasks,
                false,
                now,
            ) {
                targeted_tasks.insert(task_id);
                self.submit_wait_request(worker_id, task_id, station_id, now);
                added = true;
            }
        }

        // Phase 2 (anti-deadlock): release stalled wait requests when another station is free and ready.
        let mut stalled_workers: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.cur_job.is_none()
                    && w.is_available_for_work(now)
                    && self
                        .expect_wf()
                        .wait_queue
                        .iter()
                        .any(|r| r.worker_id == w.id && self.station_is_busy(r.station_id))
            })
            .map(|(idx, w)| (w.id, idx))
            .collect();
        stalled_workers.sort_by_key(|(wid, _)| *wid);

        for (worker_id, w_idx) in stalled_workers {
            let worker_pos = self.workers[w_idx].pos;
            let worker_skills = self.workers[w_idx].skills;
            let worker_avail_att = self.workers[w_idx].available_attention_permille();
            if let Some((task_id, station_id)) = self.find_claimable_station_task(
                worker_id,
                worker_pos,
                worker_skills,
                worker_avail_att,
                &targeted_tasks,
                true,
                now,
            ) {
                self.expect_wf_mut().wait_queue.remove_by_worker(worker_id);
                targeted_tasks.insert(task_id);
                self.submit_wait_request(worker_id, task_id, station_id, now);
                added = true;
            }
        }
        added
    }

    #[allow(clippy::too_many_arguments)]
    fn find_claimable_station_task(
        &self,
        worker_id: WorkerId,
        worker_pos: crate::GridPos,
        worker_skills: SkillMask,
        worker_avail_att: u16,
        targeted_tasks: &HashSet<TaskId>,
        skip_busy_stations: bool,
        now: SimTick,
    ) -> Option<(TaskId, StationId)> {
        let mut best: Option<(i64, TaskId, StationId)> = None;
        for &id in self.expect_wf().tasks.ready_set() {
            let Some(TaskNode::Atomic {
                spec,
                legacy_kind,
                assigned_worker,
                auto_claim,
                status,
                ..
            }) = self.expect_wf().tasks.find_node(id)
            else {
                continue;
            };
            if matches!(spec.facility.target, FacilityTarget::Unbound { .. })
                || !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. })
                || !*auto_claim
                || spec.personnel.worker_count != 1
                || targeted_tasks.contains(&id)
                || (assigned_worker.is_some() && *assigned_worker != Some(worker_id))
                || (spec.facility.role == crate::task::FacilityRole::Process
                    && spec
                        .primary_station_hint()
                        .is_some_and(|sid| self.is_batch_station(sid)))
            {
                continue;
            }
            let allow_busy_station =
                matches!(spec.material.sample_flow, SampleFlowSpec::None) && !skip_busy_stations;
            if let Ok((Some(station_id), _)) = self.check_task_preconditions(
                Some(worker_id),
                worker_pos,
                worker_skills,
                worker_avail_att,
                allow_busy_station,
                id,
                spec,
                legacy_kind.as_ref(),
                now,
            ) {
                let util = self.task_utility(id, 1, now);
                if best.is_none_or(|(bu, btid, _)| {
                    (util, std::cmp::Reverse(id)) > (bu, std::cmp::Reverse(btid))
                }) {
                    best = Some((util, id, station_id));
                }
            }
        }
        best.map(|(_, tid, sid)| (tid, sid))
    }

    fn submit_wait_request(
        &mut self,
        worker_id: WorkerId,
        task_id: TaskId,
        station_id: StationId,
        now: SimTick,
    ) {
        let req_id = self.ids.alloc_request_id();
        self.expect_wf_mut().wait_queue.submit(WaitRequest {
            id: req_id,
            worker_id,
            task_id,
            station_id,
            submitted_tick: now,
        });
    }
}
