use super::super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::reservation::WaitRequest;
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;
use std::collections::HashSet;

impl World {
    pub(in crate::world) fn refresh_worker_requests(&mut self, now: SimTick) -> bool {
        let mut targeted_tasks: HashSet<TaskId> =
            self.wait_queue.iter().map(|r| r.task_id).collect();
        let waiting_workers: HashSet<WorkerId> =
            self.wait_queue.iter().map(|r| r.worker_id).collect();

        let mut worker_order: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.cur_job.is_none() && !waiting_workers.contains(&w.id))
            .map(|(idx, w)| (w.id, idx))
            .collect();
        worker_order.sort_by_key(|(wid, _)| *wid);

        let mut added = false;
        for (worker_id, w_idx) in worker_order {
            let worker_pos = self.workers[w_idx].pos;
            let mut candidate: Option<(TaskId, StationId)> = None;
            for t in self.tasks.iter() {
                if !matches!(t.status, TaskStatus::Pending)
                    || !t.auto_claim
                    || targeted_tasks.contains(&t.id)
                    || (t.assigned_worker.is_some() && t.assigned_worker != Some(worker_id))
                {
                    continue;
                }
                match &t.kind {
                    TaskKind::SampleProcess {
                        sample_id,
                        reagent_cost,
                        source_station,
                        ..
                    } => {
                        if self
                            .can_claim_sample_task(
                                worker_pos,
                                t.station_id,
                                *sample_id,
                                *reagent_cost,
                                *source_station,
                            )
                            .is_ok()
                        {
                            candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                    TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                        let Some(st_idx) = self.station_idx(t.station_id) else {
                            continue;
                        };
                        let st_inter = self.stations[st_idx].interaction_pos;
                        if self.nav.can_reach(worker_pos, st_inter) {
                            candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                }
            }
            if let Some((task_id, station_id)) = candidate {
                let req_id = self.ids.alloc_request_id();
                targeted_tasks.insert(task_id);
                self.wait_queue.submit(WaitRequest {
                    id: req_id,
                    worker_id,
                    task_id,
                    station_id,
                    submitted_tick: now,
                });
                added = true;
            }
        }
        // Phase 2 (anti-deadlock): if an idle worker is stalled waiting on a busy station
        // while another station is FREE and has an immediately claimable Pending task,
        // release the stalled WaitRequest and switch to the ready task so downstream/parallel
        // stations never starve when all workers are parked in wait_queue.
        let mut stalled_workers: Vec<(WorkerId, usize)> = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.cur_job.is_none()
                    && self
                        .wait_queue
                        .iter()
                        .any(|r| r.worker_id == w.id && self.station_is_busy(r.station_id))
            })
            .map(|(idx, w)| (w.id, idx))
            .collect();
        stalled_workers.sort_by_key(|(wid, _)| *wid);

        for (worker_id, w_idx) in stalled_workers {
            let worker_pos = self.workers[w_idx].pos;
            let mut ready_candidate: Option<(TaskId, StationId)> = None;
            for t in self.tasks.iter() {
                if !matches!(t.status, TaskStatus::Pending)
                    || !t.auto_claim
                    || targeted_tasks.contains(&t.id)
                    || (t.assigned_worker.is_some() && t.assigned_worker != Some(worker_id))
                    || self.station_is_busy(t.station_id)
                {
                    continue;
                }
                match &t.kind {
                    TaskKind::SampleProcess {
                        sample_id,
                        reagent_cost,
                        source_station,
                        ..
                    } => {
                        if self
                            .can_claim_sample_task(
                                worker_pos,
                                t.station_id,
                                *sample_id,
                                *reagent_cost,
                                *source_station,
                            )
                            .is_ok()
                        {
                            ready_candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                    TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                        let Some(st_idx) = self.station_idx(t.station_id) else {
                            continue;
                        };
                        let st_inter = self.stations[st_idx].interaction_pos;
                        if self.nav.can_reach(worker_pos, st_inter) {
                            ready_candidate = Some((t.id, t.station_id));
                            break;
                        }
                    }
                }
            }
            if let Some((task_id, station_id)) = ready_candidate {
                self.wait_queue.remove_by_worker(worker_id);
                let req_id = self.ids.alloc_request_id();
                targeted_tasks.insert(task_id);
                self.wait_queue.submit(WaitRequest {
                    id: req_id,
                    worker_id,
                    task_id,
                    station_id,
                    submitted_tick: now,
                });
                added = true;
            }
        }
        added
    }
}
