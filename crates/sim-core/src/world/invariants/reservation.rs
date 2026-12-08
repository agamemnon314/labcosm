use super::super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::job::{JOB_DEF_SAFE_RETURN, JOB_DEF_SAMPLE_UNLOAD_RETURN};
use crate::task::TaskStatus;
use std::collections::HashSet;

impl World {
    pub(super) fn validate_reservation_invariants(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_workers: &HashSet<WorkerId>,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        for w in &self.workers {
            if let Some(job) = &w.cur_job {
                if job.id.0 >= self.ids.next_job_id {
                    return Err(format!(
                        "worker {} active job {} exceeds next_job_id {}",
                        w.id, job.id, self.ids.next_job_id
                    ));
                }
                if !seen_stations.contains(&job.target_station) {
                    return Err(format!(
                        "worker {} job {} targets unknown station {}",
                        w.id, job.id, job.target_station
                    ));
                }
                let needs_reservation = match job.def_id.0.as_str() {
                    JOB_DEF_SAFE_RETURN => false,
                    JOB_DEF_SAMPLE_UNLOAD_RETURN => w.carried_sample.is_none(),
                    _ => true,
                };
                if needs_reservation {
                    let Some(res) = self.reservations.reserved_by(job.target_station) else {
                        return Err(format!(
                            "worker {} job {} missing reservation on station {}",
                            w.id, job.id, job.target_station
                        ));
                    };
                    if res.claimant != w.id || res.job_id != job.id {
                        return Err(format!(
                            "worker {} job {} reservation mismatch on station {}",
                            w.id, job.id, job.target_station
                        ));
                    }
                }
            }
        }
        let mut seen_reserved_stations = HashSet::new();
        for res in self.reservations.all() {
            if !seen_stations.contains(&res.station_id) {
                return Err(format!(
                    "reservation references unknown station {}",
                    res.station_id
                ));
            }
            if !seen_reserved_stations.insert(res.station_id) {
                return Err(format!(
                    "duplicate reservation for capacity-1 station {}",
                    res.station_id
                ));
            }
            if res.job_id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "reservation job {} exceeds next_job_id {}",
                    res.job_id, self.ids.next_job_id
                ));
            }
            let Some(wi) = self.worker_idx(res.claimant) else {
                return Err(format!(
                    "reservation references unknown worker {}",
                    res.claimant
                ));
            };
            let Some(job) = &self.workers[wi].cur_job else {
                return Err(format!(
                    "orphan reservation on station {} for idle worker {}",
                    res.station_id, res.claimant
                ));
            };
            if job.id != res.job_id || job.target_station != res.station_id {
                return Err(format!(
                    "reservation on station {} ({}, {}) mismatches worker active job ({}, {})",
                    res.station_id, res.claimant, res.job_id, job.target_station, job.id
                ));
            }
            if let Some(tid) = res.task_id {
                let Some(t) = self.tasks.iter().find(|t| t.id == tid) else {
                    return Err(format!("reservation references unknown task {tid}"));
                };
                if matches!(
                    t.status,
                    TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
                ) {
                    return Err(format!("reservation references terminal task {tid}"));
                }
            }
        }
        let mut seen_requests = HashSet::new();
        for req in &self.wait_queue {
            if !seen_requests.insert(req.id) {
                return Err(format!("duplicate wait request id {}", req.id));
            }
            if req.id.0 >= self.ids.next_request_id {
                return Err(format!(
                    "wait request {} exceeds next_request_id {}",
                    req.id, self.ids.next_request_id
                ));
            }
            if !seen_workers.contains(&req.worker_id) {
                return Err(format!(
                    "wait request {} references unknown worker {}",
                    req.id, req.worker_id
                ));
            }
            if !seen_stations.contains(&req.station_id) {
                return Err(format!(
                    "wait request {} references unknown station {}",
                    req.id, req.station_id
                ));
            }
            if !seen_tasks.contains(&req.task_id) {
                return Err(format!(
                    "wait request {} references unknown task {}",
                    req.id, req.task_id
                ));
            }
        }
        Ok(())
    }
}
