use super::super::World;
use crate::ids::{JobId, TaskId};
use crate::task::{TaskKind, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn grant_station_requests(
        &mut self,
        now: SimTick,
    ) -> Vec<(TaskId, JobId)> {
        let mut granted = Vec::new();
        let mut idx = 0;

        while idx < self.wait_queue.len() {
            let req = self.wait_queue[idx].clone();
            if self.station_is_busy(req.station_id) {
                idx += 1;
                continue;
            }
            let Some(w_idx) = self.worker_idx(req.worker_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            if self.workers[w_idx].cur_job.is_some() {
                idx += 1;
                continue;
            }
            let Some(t_idx) = self.tasks.iter().position(|t| t.id == req.task_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            if !matches!(self.tasks[t_idx].status, TaskStatus::Pending) {
                self.wait_queue.remove(idx);
                continue;
            }
            if let Some(assigned) = self.tasks[t_idx].assigned_worker
                && assigned != req.worker_id
            {
                self.wait_queue.remove(idx);
                continue;
            }

            let kind = self.tasks[t_idx].kind.clone();
            if let TaskKind::SampleProcess {
                sample_id,
                reagent_cost,
                source_station,
                ..
            } = kind
            {
                if self
                    .can_claim_sample_task(
                        self.workers[w_idx].pos,
                        req.station_id,
                        sample_id,
                        reagent_cost,
                        source_station,
                    )
                    .is_err()
                {
                    self.wait_queue.remove(idx);
                    continue;
                }
                self.wait_queue.remove(idx);
                let (job_id, _) = self.launch_task_job(
                    w_idx,
                    req.station_id,
                    Some(req.task_id),
                    kind,
                    Vec::new(),
                    now,
                );
                self.tasks[t_idx].status = TaskStatus::InProgress {
                    worker_id: req.worker_id,
                    job_id,
                    started_tick: now,
                };
                self.wait_queue.retain(|r| r.task_id != req.task_id);
                granted.push((req.task_id, job_id));
                continue;
            }

            let worker_pos = self.workers[w_idx].pos;
            let st_inter = self.stations[self.station_idx(req.station_id).expect("valid station")]
                .interaction_pos;
            let Some(steps) = self
                .nav
                .find_path(&mut self.path_ws.0, worker_pos, st_inter)
            else {
                self.wait_queue.remove(idx);
                continue;
            };

            self.wait_queue.remove(idx);
            let (job_id, _) =
                self.launch_task_job(w_idx, req.station_id, Some(req.task_id), kind, steps, now);
            self.tasks[t_idx].status = TaskStatus::InProgress {
                worker_id: req.worker_id,
                job_id,
                started_tick: now,
            };
            self.wait_queue.retain(|r| r.task_id != req.task_id);
            granted.push((req.task_id, job_id));
        }
        granted
    }
}
