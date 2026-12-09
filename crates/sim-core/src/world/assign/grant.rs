use super::super::World;
use crate::ids::{JobId, TaskId};
use crate::task::{SampleFlowSpec, TaskKind, TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn grant_station_requests(
        &mut self,
        now: SimTick,
    ) -> Vec<(TaskId, JobId)> {
        let mut granted = Vec::new();
        let mut idx = 0;

        while idx < self.wait_queue.len() {
            let req = self.wait_queue.get(idx).clone();
            if self.station_is_busy(req.station_id) {
                idx += 1;
                continue;
            }
            let Some(w_idx) = self.worker_idx(req.worker_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            if self.workers[w_idx].cur_job.is_some()
                || !self.workers[w_idx].is_available_for_work(now)
            {
                idx += 1;
                continue;
            }
            let Some(t_idx) = self.tasks.index_of(req.task_id) else {
                self.wait_queue.remove(idx);
                continue;
            };
            let TaskNode::Atomic {
                spec,
                legacy_kind,
                assigned_worker,
                status,
                ..
            } = self.tasks.get(t_idx)
            else {
                self.wait_queue.remove(idx);
                continue;
            };
            if !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. })
                || spec.personnel.worker_count != 1
            {
                self.wait_queue.remove(idx);
                continue;
            }
            if let Some(assigned) = assigned_worker
                && *assigned != req.worker_id
            {
                self.wait_queue.remove(idx);
                continue;
            }

            let spec_clone = spec.clone();
            let legacy_clone = legacy_kind.clone();
            let has_sample = !matches!(spec_clone.material.sample_flow, SampleFlowSpec::None);
            let worker_pos = self.workers[w_idx].pos;
            let worker_skills = self.workers[w_idx].skills;
            let worker_avail_att = self.workers[w_idx].available_attention_permille();
            let Ok((resolved_station, soft_penalty)) = self.check_task_preconditions(
                Some(req.worker_id),
                worker_pos,
                worker_skills,
                worker_avail_att,
                false,
                req.task_id,
                &spec_clone,
                legacy_clone.as_ref(),
                now,
            ) else {
                self.wait_queue.remove(idx);
                continue;
            };
            let target_station = resolved_station.unwrap_or(req.station_id);
            let kind = self
                .tasks
                .find_record(req.task_id)
                .map(|r| r.kind)
                .unwrap_or(TaskKind::ManualCheck {
                    duration_ticks: spec_clone.time.work_ticks.max(1),
                });

            let Some(steps) = self.resolve_grant_walk_steps(
                worker_pos,
                target_station,
                has_sample,
                !spec_clone.material.consumes.is_empty(),
            ) else {
                self.wait_queue.remove(idx);
                continue;
            };

            self.wait_queue.remove(idx);
            let Some((job_id, _)) =
                self.launch_task_job(w_idx, target_station, Some(req.task_id), kind, steps, now)
            else {
                continue;
            };
            self.tasks.mark_in_progress(
                t_idx,
                req.worker_id,
                job_id,
                Some(target_station),
                soft_penalty,
                now,
            );
            self.wait_queue.remove_by_task(req.task_id);
            granted.push((req.task_id, job_id));
        }
        granted
    }

    pub(super) fn resolve_grant_walk_steps(
        &mut self,
        worker_pos: crate::GridPos,
        target_station: crate::ids::StationId,
        has_sample: bool,
        has_reagents: bool,
    ) -> Option<Vec<crate::GridPos>> {
        if has_sample || has_reagents {
            return Some(Vec::new());
        }
        let st_inter =
            self.stations[self.station_idx(target_station).expect("valid station")].interaction_pos;
        self.nav
            .find_path(&mut self.path_ws.0, worker_pos, st_inter)
    }
}
