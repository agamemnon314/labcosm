use super::super::World;
use crate::ids::{StationId, TaskId, WorkerId};
use crate::material::Inventory;
use std::collections::HashSet;

impl World {
    pub(super) fn validate_reservation_invariants(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_workers: &HashSet<WorkerId>,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        self.validate_worker_job_reservations(seen_stations, seen_tasks)?;
        self.validate_station_reservation_table(seen_stations)?;
        self.validate_wait_requests(seen_stations, seen_workers, seen_tasks)
    }

    fn validate_worker_job_reservations(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        for w in &self.workers {
            if w.active_attention_permille() > 1000 {
                return Err(format!(
                    "worker {} total attention {} exceeds 1000‰",
                    w.id,
                    w.active_attention_permille()
                ));
            }
            let Some(job) = &w.cur_job else {
                continue;
            };
            if job.id.0 >= self.ids.next_job_id {
                return Err(format!(
                    "worker {} active job {} exceeds next_job_id {}",
                    w.id, job.id, self.ids.next_job_id
                ));
            }
            for tid in &job.lease.tasks {
                if !seen_tasks.contains(tid) {
                    return Err(format!(
                        "worker {} job {} lease references unknown task {tid}",
                        w.id, job.id
                    ));
                }
            }
            for &smp_id in &job.lease.samples {
                let Some(si) = self.sample_idx(smp_id) else {
                    return Err(format!(
                        "worker {} job {} lease references unknown sample {smp_id}",
                        w.id, job.id
                    ));
                };
                if self.samples[si].claim != Some(crate::MaterialClaim::Job(job.id))
                    || self.samples[si]
                        .task_ref
                        .is_some_and(|t| !job.lease.tasks.contains(&t))
                {
                    return Err(format!(
                        "worker {} job {} lease sample {smp_id} owner mismatch",
                        w.id, job.id
                    ));
                }
            }
            let carrying_sample = Inventory::carried_sample_of(&self.samples, w.id).is_some();
            let should_hold_station = job.kind.requires_station_reservation(carrying_sample);
            if let Some(st_id) = job.lease.station {
                if !seen_stations.contains(&st_id) {
                    return Err(format!(
                        "worker {} job {} lease references unknown station {st_id}",
                        w.id, job.id
                    ));
                }
                if job.target_station != Some(st_id) || !should_hold_station {
                    return Err(format!(
                        "worker {} job {} lease station {st_id} violates target/kind state",
                        w.id, job.id
                    ));
                }
                let Some(res) = self.reservations.reserved_by_claimant(st_id, w.id) else {
                    return Err(format!(
                        "worker {} job {} lease holds station {st_id} without reservation",
                        w.id, job.id
                    ));
                };
                if res.job_id != job.id {
                    return Err(format!(
                        "worker {} job {} reservation mismatch on station {st_id}",
                        w.id, job.id
                    ));
                }
            } else {
                if should_hold_station {
                    return Err(format!(
                        "worker {} job {} requires station lease while holding none",
                        w.id, job.id
                    ));
                }
                if let Some(res) = self
                    .reservations
                    .all()
                    .iter()
                    .find(|r| r.claimant == w.id && r.job_id == job.id)
                {
                    return Err(format!(
                        "worker {} job {} holds orphan reservation on station {}",
                        w.id, job.id, res.station_id
                    ));
                }
            }
            if let Some(st_id) = job.target_station
                && !seen_stations.contains(&st_id)
            {
                return Err(format!(
                    "worker {} job {} targets unknown station {st_id}",
                    w.id, job.id
                ));
            }
        }
        Ok(())
    }

    fn validate_station_reservation_table(
        &self,
        seen_stations: &HashSet<StationId>,
    ) -> Result<(), String> {
        use std::collections::HashMap;
        let mut per_station: HashMap<StationId, Vec<&crate::reservation::StationReservation>> =
            HashMap::new();
        for res in self.reservations.all() {
            if !seen_stations.contains(&res.station_id) {
                return Err(format!(
                    "reservation references unknown station {}",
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
            if job.id != res.job_id
                || job.target_station != Some(res.station_id)
                || job.lease.station != Some(res.station_id)
            {
                return Err(format!(
                    "reservation on station {} ({}, {}) mismatches worker active job ({:?}, {:?}, {})",
                    res.station_id,
                    res.claimant,
                    res.job_id,
                    job.target_station,
                    job.lease.station,
                    job.id
                ));
            }
            if let Some(tid) = res.task_id {
                let Some(node) = self.tasks.find_node(tid) else {
                    return Err(format!("reservation references unknown task {tid}"));
                };
                if node.is_terminal() {
                    return Err(format!("reservation references terminal task {tid}"));
                }
            }
            per_station.entry(res.station_id).or_default().push(res);
        }
        for (sid, list) in per_station {
            let max_c = list[0].max_claimants.max(1);
            if list.len() > usize::from(max_c) {
                return Err(format!(
                    "station {sid} reservations {} exceed max_claimants {max_c}",
                    list.len()
                ));
            }
            let mut claimants = HashSet::new();
            for r in &list {
                if !claimants.insert(r.claimant) {
                    return Err(format!(
                        "duplicate claimant {} on station {sid}",
                        r.claimant
                    ));
                }
                if r.max_claimants != max_c || r.task_id != list[0].task_id {
                    return Err(format!(
                        "mismatched multi-claimant reservation on station {sid}"
                    ));
                }
            }
            if max_c > 1 {
                let Some(tid) = list[0].task_id else {
                    return Err(format!(
                        "multi-claimant reservation on station {sid} requires task_id"
                    ));
                };
                let Some(crate::task::TaskNode::Atomic { spec, .. }) = self.tasks.find_node(tid)
                else {
                    return Err(format!("multi-claimant task {tid} missing atomic node"));
                };
                if spec.personnel.worker_count != max_c {
                    return Err(format!(
                        "station {sid} max_claimants {max_c} != task {tid} worker_count {}",
                        spec.personnel.worker_count
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_wait_requests(
        &self,
        seen_stations: &HashSet<StationId>,
        seen_workers: &HashSet<WorkerId>,
        seen_tasks: &HashSet<TaskId>,
    ) -> Result<(), String> {
        let mut seen_requests = HashSet::new();
        for req in self.wait_queue.iter() {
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
