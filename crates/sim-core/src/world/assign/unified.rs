use super::super::World;
use crate::GridPos;
use crate::ids::{FamilyId, JobId, SampleId, StationId, TaskId, WorkerId};
use crate::job::{CandidatePolicyMeta, UNLOAD_ATTENTION_PERMILLE};
use crate::task::precedence::{GateOutcome, eval_start_gates};
use crate::task::{
    AtomicTaskSpec, FacilityRole, FacilityTarget, SampleFlowSpec, TaskKind, TaskNode, TaskStatus,
};
use crate::time::SimTick;
use crate::world::batch_exec::BatchCohortPlan;

#[derive(Clone)]
pub(super) struct UnifiedCandidate {
    pub meta: CandidatePolicyMeta,
    pub kind: UnifiedCandidateKind,
}

#[derive(Clone)]
pub(super) enum UnifiedCandidateKind {
    NormalUnload {
        t_idx: usize,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        unload_ticks: u64,
    },
    BatchCohort {
        station_id: StationId,
        family_id: Option<FamilyId>,
    },
    StationTask {
        t_idx: usize,
        task_id: TaskId,
    },
    UnboundTask {
        t_idx: usize,
        task_id: TaskId,
    },
}

impl World {
    pub(in crate::world) fn dispatch_unified_candidates(
        &mut self,
        now: SimTick,
    ) -> Vec<(TaskId, JobId)> {
        let mut candidates = self.collect_unified_candidates(now);
        candidates.sort_by_cached_key(|c| self.expect_wf().dispatch_policy.rank_key(&c.meta));

        let mut launched = Vec::new();
        for cand in candidates {
            match cand.kind {
                UnifiedCandidateKind::NormalUnload {
                    t_idx,
                    task_id,
                    station_id,
                    sample_id,
                    unload_ticks,
                } => {
                    if let Some(job_id) = self.try_launch_normal_unload(
                        &cand.meta,
                        t_idx,
                        task_id,
                        station_id,
                        sample_id,
                        unload_ticks,
                        now,
                    ) {
                        launched.push((task_id, job_id));
                    }
                }
                UnifiedCandidateKind::BatchCohort {
                    station_id,
                    family_id,
                } => {
                    launched.extend(
                        self.try_launch_batch_cohort(&cand.meta, station_id, family_id, now),
                    );
                }
                UnifiedCandidateKind::StationTask { t_idx, task_id } => {
                    if let Some(job_id) =
                        self.try_launch_station_task(&cand.meta, t_idx, task_id, now)
                    {
                        launched.push((task_id, job_id));
                    }
                }
                UnifiedCandidateKind::UnboundTask { t_idx, task_id } => {
                    if let Some(job_id) =
                        self.try_launch_unbound_task(&cand.meta, t_idx, task_id, now)
                    {
                        launched.push((task_id, job_id));
                    }
                }
            }
        }
        launched
    }

    #[allow(clippy::too_many_arguments)]
    fn try_launch_normal_unload(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        t_idx: usize,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        unload_ticks: u64,
        now: SimTick,
    ) -> Option<JobId> {
        if !matches!(
            self.expect_wf().tasks.get(t_idx).atomic_status(),
            Some(TaskStatus::AwaitingUnload { .. })
        ) || self.reservations.is_reserved(station_id)
            || !self.sample_available_to_unload(station_id, sample_id)
        {
            return None;
        }
        let st_inter =
            self.stations[self.station_idx(station_id).expect("valid station")].interaction_pos;
        let home_pos = self
            .sample_idx(sample_id)
            .and_then(|s_idx| self.slot_idx(self.samples[s_idx].home_slot))
            .map(|sl_idx| self.storage_slots[sl_idx].interaction_pos)?;
        if !self.nav.can_reach(st_inter, home_pos) {
            return None;
        }

        let (drafted, w_id, w_idx) = if let Some(idle) =
            self.pick_unload_worker(station_id, st_inter, UNLOAD_ATTENTION_PERMILLE, Some(now))
        {
            idle
        } else {
            let (p_idx, cur_tid, cur_t_idx, delta) = self.find_preempt_target(
                cand_meta,
                |world, wi, freed_att, _| {
                    world
                        .credential_gate(
                            world.workers[wi].id,
                            station_id,
                            crate::ActionPhase::Start,
                        )
                        .is_ok()
                        && world.tray_space(wi) > 0
                        && freed_att >= UNLOAD_ATTENTION_PERMILLE
                        && world.nav.can_reach(world.workers[wi].pos, st_inter)
                },
                now,
            )?;
            self.suspend_worker_for_preemption(p_idx, cur_tid, cur_t_idx, delta, now);
            (false, self.workers[p_idx].id, p_idx)
        };
        if drafted {
            self.expect_wf_mut().wait_queue.remove_by_worker(w_id);
        }
        self.launch_sample_unload_job(
            w_idx,
            task_id,
            station_id,
            sample_id,
            unload_ticks,
            UNLOAD_ATTENTION_PERMILLE,
            now,
        );
        let job_id = self.workers[w_idx].cur_job.as_ref().map(|j| j.id)?;
        self.expect_wf_mut()
            .tasks
            .mark_in_progress(t_idx, w_id, job_id, Some(station_id), 0, now);
        Some(job_id)
    }

    fn try_launch_batch_cohort(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        station_id: StationId,
        family_id: Option<FamilyId>,
        now: SimTick,
    ) -> Vec<(TaskId, JobId)> {
        if self.station_is_busy(station_id) {
            return Vec::new();
        }
        let st_idx = self.station_idx(station_id).expect("valid station");
        if self
            .check_facility_environment_gate(station_id, FacilityRole::Process, family_id)
            .is_err()
        {
            return Vec::new();
        }
        let plan = self.evaluate_batch_cohort(station_id, family_id, now);
        if !plan.is_ready_to_launch || plan.member_tasks.is_empty() {
            return Vec::new();
        }
        let req_att = self.batch_cohort_attention_permille(&plan);
        let st_inter = self.stations[st_idx].interaction_pos;
        let first_target = self.first_physical_target_for_batch(&plan, st_inter);

        let (drafted, w_idx, w_id) = if let Some(idle) =
            self.pick_idle_worker_for_batch(&plan, req_att, st_inter, first_target, now)
        {
            idle
        } else if let Some((p_idx, cur_tid, cur_t_idx, delta)) = self.find_preempt_target(
            cand_meta,
            |world, wi, freed_att, _| {
                let w = &world.workers[wi];
                world
                    .credential_gate(w.id, station_id, crate::ActionPhase::Start)
                    .is_ok()
                    && world.batch_tray_available(&plan, wi)
                    && w.skills.satisfies(plan.required_skills)
                    && freed_att >= req_att
                    && plan.assigned_worker.is_none_or(|aw| aw == w.id)
                    && world.nav.can_reach(w.pos, st_inter)
            },
            now,
        ) {
            self.suspend_worker_for_preemption(p_idx, cur_tid, cur_t_idx, delta, now);
            (false, p_idx, self.workers[p_idx].id)
        } else {
            return Vec::new();
        };
        if drafted {
            self.expect_wf_mut().wait_queue.remove_by_worker(w_id);
        }
        let (job_id, member_ids) = crate::world::jobs::batch_load::launch(self, w_idx, &plan, now);
        let mut out = Vec::with_capacity(member_ids.len());
        for tid in member_ids {
            self.expect_wf_mut().wait_queue.remove_by_task(tid);
            if let Some(ti) = self.expect_wf().tasks.index_of(tid) {
                let soft = match eval_start_gates(&self.expect_wf().tasks, tid, now) {
                    GateOutcome::Open { soft_penalty_milli } => soft_penalty_milli,
                    _ => 0,
                };
                self.expect_wf_mut().tasks.mark_in_progress(
                    ti,
                    w_id,
                    job_id,
                    Some(station_id),
                    soft,
                    now,
                );
            }
            out.push((tid, job_id));
        }
        out
    }

    fn try_launch_station_task(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        t_idx: usize,
        task_id: TaskId,
        now: SimTick,
    ) -> Option<JobId> {
        let (spec, legacy_kind, assigned_worker, status) = match self.expect_wf().tasks.get(t_idx) {
            TaskNode::Atomic {
                spec,
                legacy_kind,
                assigned_worker,
                status,
                ..
            } => (
                spec.clone(),
                legacy_kind.clone(),
                *assigned_worker,
                status.clone(),
            ),
            TaskNode::Composite { .. } => return None,
        };
        if !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. }) {
            return None;
        }
        if spec.personnel.worker_count > 1 {
            return self.try_launch_coop_station_task(cand_meta, t_idx, task_id, now);
        }
        let (drafted, w_id, w_idx, sid_opt, soft_penalty) = self.select_worker_for_atomic_task(
            cand_meta,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            assigned_worker,
            None,
            true,
            now,
        )?;
        let target_station = sid_opt?;
        if drafted {
            self.expect_wf_mut().wait_queue.remove_by_worker(w_id);
        }
        self.expect_wf_mut().wait_queue.remove_by_task(task_id);
        let kind = self
            .expect_wf()
            .tasks
            .find_record(task_id)
            .map(|r| r.kind)
            .unwrap_or(TaskKind::ManualCheck {
                duration_ticks: spec.time.work_ticks.max(1),
            });
        let has_sample = !matches!(spec.material.sample_flow, SampleFlowSpec::None);
        let steps = self.resolve_grant_walk_steps(
            self.workers[w_idx].pos,
            target_station,
            has_sample,
            !spec.material.consumes.is_empty(),
        )?;
        let (job_id, _) =
            self.launch_task_job(w_idx, target_station, Some(task_id), kind, steps, now)?;
        self.expect_wf_mut().tasks.mark_in_progress(
            t_idx,
            w_id,
            job_id,
            Some(target_station),
            soft_penalty,
            now,
        );
        Some(job_id)
    }

    fn try_launch_unbound_task(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        t_idx: usize,
        task_id: TaskId,
        now: SimTick,
    ) -> Option<JobId> {
        let (spec, legacy_kind, assigned_worker, work_progress_ticks, status) =
            match self.expect_wf().tasks.get(t_idx) {
                TaskNode::Atomic {
                    spec,
                    legacy_kind,
                    assigned_worker,
                    work_progress_ticks,
                    status,
                    ..
                } => (
                    spec.clone(),
                    legacy_kind.clone(),
                    *assigned_worker,
                    *work_progress_ticks,
                    status.clone(),
                ),
                TaskNode::Composite { .. } => return None,
            };
        if !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. }) {
            return None;
        }
        if spec.personnel.worker_count > 1 {
            return self.try_launch_coop_unbound_task(cand_meta, t_idx, task_id, now);
        }
        let work_pos = match spec.facility.target {
            FacilityTarget::Unbound { work_pos } => work_pos,
            _ => return None,
        };
        let (drafted, w_id, w_idx, _, soft_penalty) = self.select_worker_for_atomic_task(
            cand_meta,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            assigned_worker,
            work_pos,
            false,
            now,
        )?;
        if drafted {
            self.expect_wf_mut().wait_queue.remove_by_worker(w_id);
        }
        let remaining_ticks = spec
            .time
            .work_ticks
            .saturating_sub(work_progress_ticks)
            .max(1);
        let (job_id, _) = crate::world::jobs::unbound_work::launch(
            self,
            w_idx,
            task_id,
            work_pos,
            remaining_ticks,
            now,
        );
        self.expect_wf_mut()
            .tasks
            .mark_in_progress(t_idx, w_id, job_id, None, soft_penalty, now);
        Some(job_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn select_worker_for_atomic_task(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        assigned_worker: Option<WorkerId>,
        work_pos: Option<GridPos>,
        allow_same_station_preempt: bool,
        now: SimTick,
    ) -> Option<(bool, WorkerId, usize, Option<StationId>, i64)> {
        let mut eligible: Vec<(bool, u64, WorkerId, usize, Option<StationId>, i64)> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some()
                || !w.is_available_for_work(now)
                || assigned_worker.is_some_and(|aw| aw != w.id)
            {
                continue;
            }
            let wait_req = self
                .expect_wf()
                .wait_queue
                .iter()
                .find(|r| r.worker_id == w.id);
            let in_wait = wait_req.is_some();
            if let Some(req) = wait_req
                && !self.station_is_busy(req.station_id)
            {
                continue;
            }
            let Ok((sid_opt, soft)) = self.check_task_preconditions(
                Some(w.id),
                w.pos,
                w.skills,
                w.available_attention_permille(),
                false,
                task_id,
                spec,
                legacy_kind,
                now,
            ) else {
                continue;
            };
            let target_pos = self
                .first_physical_target_for_spec(spec, sid_opt)
                .or(work_pos);
            let dist = target_pos.map_or(0, |p| {
                self.nav
                    .find_path(&mut self.path_ws.0, w.pos, p)
                    .map_or(u64::MAX, |steps| self.nav.path_ticks(&steps))
            });
            if dist != u64::MAX {
                let rank_dist = if allow_same_station_preempt { 0 } else { dist };
                eligible.push((in_wait, rank_dist, w.id, w_idx, sid_opt, soft));
            }
        }
        eligible.sort_by_key(|(in_wait, dist, wid, ..)| (*in_wait, *dist, *wid));
        if let Some(&(in_wait, _, wid, w_idx, sid_opt, soft)) = eligible.first() {
            return Some((in_wait, wid, w_idx, sid_opt, soft));
        }
        let (p_idx, cur_tid, cur_t_idx, delta) = self.find_preempt_target(
            cand_meta,
            |world, wi, freed_att, freed_st| {
                let w = &world.workers[wi];
                if assigned_worker.is_some_and(|aw| aw != w.id)
                    || (!matches!(spec.material.sample_flow, SampleFlowSpec::None)
                        && world.tray_space(wi) == 0)
                {
                    return false;
                }
                let allow_busy = allow_same_station_preempt
                    && freed_st.is_some_and(|fs| spec.candidate_stations().contains(&fs));
                world
                    .check_task_preconditions(
                        Some(w.id),
                        w.pos,
                        w.skills,
                        freed_att,
                        allow_busy,
                        task_id,
                        spec,
                        legacy_kind,
                        now,
                    )
                    .is_ok()
            },
            now,
        )?;
        self.suspend_worker_for_preemption(p_idx, cur_tid, cur_t_idx, delta, now);
        let w = &self.workers[p_idx];
        let (sid_opt, soft) = self
            .check_task_preconditions(
                Some(w.id),
                w.pos,
                w.skills,
                w.available_attention_permille(),
                false,
                task_id,
                spec,
                legacy_kind,
                now,
            )
            .ok()?;
        Some((false, self.workers[p_idx].id, p_idx, sid_opt, soft))
    }

    fn batch_tray_available(&self, plan: &BatchCohortPlan, w: usize) -> bool {
        let space = self.tray_space(w);
        space > 0
            && (!self
                .equipment(plan.station_id)
                .is_some_and(|c| c.operation.is_some())
                || plan.member_tasks.len() <= space as usize)
    }
    fn pick_idle_worker_for_batch(
        &mut self,
        plan: &BatchCohortPlan,
        req_attention: u16,
        st_inter: GridPos,
        first_target: GridPos,
        now: SimTick,
    ) -> Option<(bool, usize, WorkerId)> {
        let mut eligible: Vec<(bool, u64, WorkerId, usize)> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some()
                || !w.is_available_for_work(now)
                || self
                    .credential_gate(w.id, plan.station_id, crate::ActionPhase::Start)
                    .is_err()
                || !self.batch_tray_available(plan, w_idx)
                || !w.skills.satisfies(plan.required_skills)
                || w.available_attention_permille() < req_attention
                || plan.assigned_worker.is_some_and(|aw| aw != w.id)
            {
                continue;
            }
            let wait_req = self
                .expect_wf()
                .wait_queue
                .iter()
                .find(|r| r.worker_id == w.id);
            let in_wait = wait_req.is_some();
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
                .find_path(&mut self.path_ws.0, w.pos, first_target)
                .map_or(u64::MAX, |p| p.len() as u64);
            if dist != u64::MAX {
                eligible.push((in_wait, dist, w.id, w_idx));
            }
        }
        eligible.sort_by_key(|(in_wait, dist, wid, _)| (*in_wait, *dist, *wid));
        eligible
            .first()
            .map(|&(in_wait, _, wid, w_idx)| (in_wait, w_idx, wid))
    }
}
