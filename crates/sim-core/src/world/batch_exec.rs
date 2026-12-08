use super::World;
use crate::ids::{FamilyId, JobId, ReagentId, SampleId, SkillMask, StationId, TaskId, WorkerId};
use crate::material::ReagentLedger;
use crate::task::precedence::{GateOutcome, eval_start_gates};
use crate::task::{
    BatchController, BatchProcessMode, FacilityRole, ReagentAmount, SampleFlowSpec, TaskNode,
    TaskStatus,
};
use crate::time::SimTick;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug)]
pub(in crate::world) struct BatchCohortPlan {
    pub station_id: StationId,
    pub member_tasks: Vec<TaskId>,
    pub total_units: u32,
    pub min_units: u32,
    pub earliest_dispatch_tick: Option<SimTick>,
    pub is_ready_to_launch: bool,
    pub required_skills: SkillMask,
    pub assigned_worker: Option<WorkerId>,
    pub consumes: Vec<ReagentAmount>,
}

impl World {
    pub(in crate::world) fn is_batch_station(&self, station_id: StationId) -> bool {
        self.station_idx(station_id)
            .is_some_and(|i| !matches!(self.stations[i].batch_spec.mode, BatchProcessMode::Single))
    }

    pub(in crate::world) fn batch_earliest_wakeup_tick(
        &self,
        task_id: TaskId,
        created_tick: SimTick,
        release_tick: SimTick,
    ) -> SimTick {
        let mut t = created_tick.max(release_tick);
        for edge in self.tasks.incoming_edges(task_id) {
            let Some(pred) = self.tasks.find_node(edge.from) else {
                continue;
            };
            let ep_tick = match edge.kind {
                crate::task::PrecedenceKind::EndToStart => pred.completed_tick(),
                crate::task::PrecedenceKind::StartToStart => pred.started_tick(),
                _ => None,
            };
            if let Some(pt) = ep_tick {
                let sat = if edge.min_lag >= 0 {
                    pt.0.saturating_add(edge.min_lag as u64)
                } else {
                    pt.0.saturating_sub(edge.min_lag.unsigned_abs())
                };
                t = t.max(SimTick(sat));
            }
        }
        t
    }

    pub(in crate::world) fn evaluate_batch_cohort(
        &self,
        station_id: StationId,
        family_id: Option<FamilyId>,
        now: SimTick,
    ) -> BatchCohortPlan {
        let Some(st_idx) = self.station_idx(station_id) else {
            return BatchCohortPlan {
                station_id,
                member_tasks: Vec::new(),
                total_units: 0,
                min_units: 1,
                earliest_dispatch_tick: None,
                is_ready_to_launch: false,
                required_skills: SkillMask::NONE,
                assigned_worker: None,
                consumes: Vec::new(),
            };
        };
        let st = &self.stations[st_idx];
        let mut cap = st.batch_spec.capacity_units.max(1);
        if matches!(st.batch_spec.mode, BatchProcessMode::SerialBatch { .. })
            && let Some(rem) =
                BatchController::remaining_cycles_before_cip(&st.batch_spec, &st.machine_state)
        {
            cap = cap.min(rem);
        }

        let mut total_units = 0u32;
        let mut min_units = 1u32;
        let mut earliest_deadline: Option<SimTick> = None;
        let mut required_skills = SkillMask::NONE;
        let mut assigned_worker: Option<WorkerId> = None;
        let mut member_tasks = Vec::new();
        let mut used_samples = HashSet::new();
        let mut reagent_totals: BTreeMap<ReagentId, u32> = BTreeMap::new();

        for node in self.tasks.iter_nodes() {
            let TaskNode::Atomic {
                id,
                spec,
                auto_claim,
                assigned_worker: aw,
                status: TaskStatus::Pending,
                created_tick,
                ..
            } = node
            else {
                continue;
            };
            if !*auto_claim
                || spec.facility.role != FacilityRole::Process
                || !spec.candidate_stations().contains(&station_id)
                || spec.facility.family_id != family_id
                || now < spec.time.release_tick
                || !matches!(
                    eval_start_gates(&self.tasks, *id, now),
                    GateOutcome::Open { .. }
                )
                || !self.member_sample_and_worker_ok(
                    station_id,
                    spec,
                    *aw,
                    assigned_worker,
                    &mut used_samples,
                )
            {
                continue;
            }
            let units = spec.facility.batch.units.max(1);
            if total_units.saturating_add(units) > cap
                || !self.try_add_reagents(&mut reagent_totals, &spec.material.consumes)
            {
                continue;
            }

            assigned_worker = assigned_worker.or(*aw);
            total_units = total_units.saturating_add(units);
            min_units = min_units.max(spec.facility.batch.min_batch_units.max(units));
            required_skills = required_skills.with(spec.personnel.required_skills);
            member_tasks.push(*id);

            if let Some(wait_w) = spec.facility.batch.max_wait_ticks {
                let ready_since =
                    self.batch_earliest_wakeup_tick(*id, *created_tick, spec.time.release_tick);
                let deadline = SimTick(ready_since.0.saturating_add(wait_w));
                earliest_deadline =
                    Some(earliest_deadline.map_or(deadline, |cur| cur.min(deadline)));
            }
        }

        let is_ready_to_launch = !member_tasks.is_empty()
            && (total_units >= min_units || earliest_deadline.is_some_and(|d| now >= d));
        let consumes = reagent_totals
            .into_iter()
            .map(|(reagent_id, amount)| ReagentAmount { reagent_id, amount })
            .collect();

        BatchCohortPlan {
            station_id,
            member_tasks,
            total_units,
            min_units,
            earliest_dispatch_tick: earliest_deadline,
            is_ready_to_launch,
            required_skills,
            assigned_worker,
            consumes,
        }
    }

    fn try_add_reagents(
        &self,
        totals: &mut BTreeMap<ReagentId, u32>,
        consumes: &[ReagentAmount],
    ) -> bool {
        let mut next_reagents = totals.clone();
        if !self.accumulate_member_reagents(&mut next_reagents, consumes) {
            return false;
        }
        *totals = next_reagents;
        true
    }

    fn member_sample_and_worker_ok(
        &self,
        station_id: StationId,
        spec: &crate::task::AtomicTaskSpec,
        candidate_aw: Option<WorkerId>,
        cohort_aw: Option<WorkerId>,
        used_samples: &mut HashSet<SampleId>,
    ) -> bool {
        if let (Some(a), Some(b)) = (cohort_aw, candidate_aw)
            && a != b
        {
            return false;
        }
        let Some(st_idx) = self.station_idx(station_id) else {
            return false;
        };
        let st_inter = self.stations[st_idx].interaction_pos;
        if let SampleFlowSpec::Single {
            sample_id,
            source_station,
            ..
        } = spec.material.sample_flow
        {
            if used_samples.contains(&sample_id) {
                return false;
            }
            let Ok(pos) = self.resolve_sample_pickup(sample_id, source_station) else {
                return false;
            };
            if spec.personnel.worker_count > 0 && !self.nav.can_reach(pos, st_inter) {
                return false;
            }
            used_samples.insert(sample_id);
        }
        true
    }

    fn accumulate_member_reagents(
        &self,
        totals: &mut BTreeMap<ReagentId, u32>,
        consumes: &[ReagentAmount],
    ) -> bool {
        for r in consumes {
            if r.amount == 0 {
                continue;
            }
            let next = totals
                .get(&r.reagent_id)
                .copied()
                .unwrap_or(0)
                .saturating_add(r.amount);
            let avail = self
                .reagents
                .get(&r.reagent_id)
                .map_or(0, ReagentLedger::reservable);
            if avail < next {
                return false;
            }
            totals.insert(r.reagent_id, next);
        }
        true
    }

    pub(in crate::world) fn dispatch_batch_stations(
        &mut self,
        now: SimTick,
    ) -> Vec<(TaskId, JobId)> {
        let mut launched = Vec::new();
        let station_ids: Vec<StationId> = {
            let mut ids: Vec<StationId> = self
                .stations
                .iter()
                .filter(|s| !matches!(s.batch_spec.mode, BatchProcessMode::Single))
                .map(|s| s.id)
                .collect();
            ids.sort();
            ids
        };

        for sid in station_ids {
            if self.station_is_busy(sid) {
                continue;
            }
            let mut scored_families: Vec<(i64, Option<FamilyId>, BatchCohortPlan)> = self
                .pending_families_for_station(sid)
                .into_iter()
                .filter_map(|fam| {
                    let st_idx = self.station_idx(sid).expect("valid station");
                    BatchController::check_machine_compatibility(
                        sid,
                        &self.stations[st_idx].machine_state,
                        FacilityRole::Process,
                        fam,
                    )
                    .ok()?;
                    let plan = self.evaluate_batch_cohort(sid, fam, now);
                    if !plan.is_ready_to_launch {
                        return None;
                    }
                    let count = plan.member_tasks.len();
                    let util = plan
                        .member_tasks
                        .iter()
                        .map(|&tid| self.task_utility(tid, count, now))
                        .max()
                        .unwrap_or(0);
                    Some((util, fam, plan))
                })
                .collect();
            scored_families.sort_by_key(|(u, fam, _)| (std::cmp::Reverse(*u), *fam));
            for (_, _, plan) in scored_families {
                let req_att = plan
                    .member_tasks
                    .first()
                    .and_then(|&tid| self.tasks.find_node(tid))
                    .and_then(|n| match n {
                        TaskNode::Atomic { spec, .. } => {
                            Some(spec.personnel.attention_permille.min(1000))
                        }
                        TaskNode::Composite { .. } => None,
                    })
                    .unwrap_or(1000);
                let Some((drafted, w_idx, w_id)) = self.pick_batch_worker(&plan, req_att) else {
                    continue;
                };
                if drafted {
                    self.wait_queue.remove_by_worker(w_id);
                }
                let (job_id, member_ids) = super::jobs::batch_load::launch(self, w_idx, &plan, now);
                for tid in member_ids {
                    self.wait_queue.remove_by_task(tid);
                    if let Some(ti) = self.tasks.index_of(tid) {
                        let soft = match eval_start_gates(&self.tasks, tid, now) {
                            GateOutcome::Open { soft_penalty_milli } => soft_penalty_milli,
                            _ => 0,
                        };
                        self.tasks
                            .mark_in_progress(ti, w_id, job_id, Some(sid), soft, now);
                    }
                    launched.push((tid, job_id));
                }
                break;
            }
        }
        launched
    }

    fn pending_families_for_station(&self, station_id: StationId) -> Vec<Option<FamilyId>> {
        let mut seen = Vec::new();
        for node in self.tasks.iter_nodes() {
            if let TaskNode::Atomic {
                spec,
                status: TaskStatus::Pending,
                auto_claim: true,
                ..
            } = node
                && spec.facility.role == FacilityRole::Process
                && spec.candidate_stations().contains(&station_id)
                && !seen.contains(&spec.facility.family_id)
            {
                seen.push(spec.facility.family_id);
            }
        }
        seen
    }

    fn pick_batch_worker(
        &mut self,
        plan: &BatchCohortPlan,
        req_attention: u16,
    ) -> Option<(bool, usize, WorkerId)> {
        let st_inter = self.stations[self.station_idx(plan.station_id)?].interaction_pos;
        let mut eligible: Vec<(bool, u64, WorkerId, usize)> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some()
                || !w.skills.satisfies(plan.required_skills)
                || w.available_attention_permille() < req_attention
            {
                continue;
            }
            if let Some(aw) = plan.assigned_worker
                && aw != w.id
            {
                continue;
            }
            let wait_req = self.wait_queue.iter().find(|r| r.worker_id == w.id);
            if let Some(req) = wait_req
                && !self.station_is_busy(req.station_id)
            {
                continue;
            }
            if !self.nav.can_reach(w.pos, st_inter) {
                continue;
            }
            let dist = self
                .nav
                .find_path(&mut self.path_ws.0, w.pos, st_inter)
                .map_or(u64::MAX, |p| p.len() as u64);
            if dist == u64::MAX {
                continue;
            }
            eligible.push((wait_req.is_some(), dist, w.id, w_idx));
        }
        eligible.sort_by_key(|(in_wait, dist, wid, _)| (*in_wait, *dist, *wid));
        eligible
            .first()
            .map(|&(in_wait, _, wid, w_idx)| (in_wait, w_idx, wid))
    }
}
