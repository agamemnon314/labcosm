use super::super::World;
use crate::GridPos;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::CandidatePolicyMeta;
use crate::task::{AtomicTaskSpec, FacilityTarget, TaskKind, TaskNode};
use crate::time::SimTick;

#[derive(Clone, Copy)]
struct CoopPickSlot {
    is_preempt: bool,
    is_wait: bool,
    wid: WorkerId,
    w_idx: usize,
}

impl World {
    pub(super) fn try_launch_coop_station_task(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        t_idx: usize,
        task_id: TaskId,
        now: SimTick,
    ) -> Option<JobId> {
        let (spec, legacy_kind, assigned_worker, work_progress_ticks, auto_ticks) =
            match self.tasks.get(t_idx) {
                TaskNode::Atomic {
                    spec,
                    legacy_kind,
                    assigned_worker,
                    work_progress_ticks,
                    ..
                } => (
                    spec.clone(),
                    legacy_kind.clone(),
                    *assigned_worker,
                    *work_progress_ticks,
                    spec.time.auto_ticks,
                ),
                TaskNode::Composite { .. } => return None,
            };
        let count = usize::from(spec.personnel.worker_count.max(1));
        let remaining_work = spec
            .time
            .work_ticks
            .saturating_sub(work_progress_ticks)
            .max(1);

        if let Some(aw) = assigned_worker {
            self.worker_idx(aw)?;
        }
        let soft_penalty = self.eval_claim_time_gate(task_id, &spec, now).ok()?;
        self.check_reagent_availability(&spec.material.consumes, legacy_kind.as_ref())
            .ok()?;

        let mut chosen_station: Option<(StationId, Vec<CoopPickSlot>)> = None;
        for &sid in spec.candidate_stations() {
            if self.station_is_busy(sid) {
                continue;
            }
            let Some(st_idx) = self.station_idx(sid) else {
                continue;
            };
            let st_inter = self.stations[st_idx].interaction_pos;
            if crate::task::BatchController::check_machine_compatibility(
                sid,
                &self.stations[st_idx].machine_state,
                spec.facility.role,
                spec.facility.family_id,
            )
            .is_err()
            {
                continue;
            }
            if let Some(gang) = self.pick_coop_gang_for_target(
                cand_meta,
                task_id,
                &spec,
                legacy_kind.as_ref(),
                assigned_worker,
                Some(st_inter),
                count,
                now,
            ) {
                chosen_station = Some((sid, gang));
                break;
            }
        }
        let (sid, gang) = chosen_station?;

        let (lead_w_idx, lead_w_id, co_worker_slots) = self.commit_gang_selection(gang, now);
        self.wait_queue.remove_by_task(task_id);
        let lead_jid = self.launch_coop_station_worker_job(
            lead_w_idx,
            sid,
            task_id,
            spec.personnel.worker_count,
            true,
            remaining_work,
            auto_ticks,
            now,
        )?;
        let mut co_workers = Vec::with_capacity(co_worker_slots.len());
        for (cw_idx, cw_id) in co_worker_slots {
            let cw_jid = self.launch_coop_station_worker_job(
                cw_idx,
                sid,
                task_id,
                spec.personnel.worker_count,
                false,
                remaining_work,
                auto_ticks,
                now,
            )?;
            co_workers.push((cw_id, cw_jid));
        }
        self.tasks.mark_in_progress_coop(
            t_idx,
            lead_w_id,
            lead_jid,
            co_workers,
            Some(sid),
            soft_penalty,
            now,
        );
        Some(lead_jid)
    }

    pub(super) fn try_launch_coop_unbound_task(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        t_idx: usize,
        task_id: TaskId,
        now: SimTick,
    ) -> Option<JobId> {
        let (spec, legacy_kind, assigned_worker, work_progress_ticks) = match self.tasks.get(t_idx)
        {
            TaskNode::Atomic {
                spec,
                legacy_kind,
                assigned_worker,
                work_progress_ticks,
                ..
            } => (
                spec.clone(),
                legacy_kind.clone(),
                *assigned_worker,
                *work_progress_ticks,
            ),
            TaskNode::Composite { .. } => return None,
        };
        let count = usize::from(spec.personnel.worker_count.max(1));
        let work_pos = match spec.facility.target {
            FacilityTarget::Unbound { work_pos } => work_pos,
            _ => return None,
        };
        let remaining_work = spec
            .time
            .work_ticks
            .saturating_sub(work_progress_ticks)
            .max(1);
        if let Some(aw) = assigned_worker {
            self.worker_idx(aw)?;
        }
        if !spec.material.consumes.is_empty() {
            return None;
        }
        let soft_penalty = self.eval_claim_time_gate(task_id, &spec, now).ok()?;

        let gang = self.pick_coop_gang_for_target(
            cand_meta,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            assigned_worker,
            work_pos,
            count,
            now,
        )?;
        let (lead_w_idx, lead_w_id, co_worker_slots) = self.commit_gang_selection(gang, now);
        let (lead_jid, _) = crate::world::jobs::unbound_work::launch(
            self,
            lead_w_idx,
            task_id,
            work_pos,
            remaining_work,
            now,
        );
        let mut co_workers = Vec::with_capacity(co_worker_slots.len());
        for (cw_idx, cw_id) in co_worker_slots {
            let cw_dest = work_pos;
            let (cw_jid, _) = crate::world::jobs::unbound_work::launch_coop_coworker(
                self,
                cw_idx,
                task_id,
                cw_dest,
                remaining_work,
                now,
            );
            co_workers.push((cw_id, cw_jid));
        }
        self.tasks.mark_in_progress_coop(
            t_idx,
            lead_w_id,
            lead_jid,
            co_workers,
            None,
            soft_penalty,
            now,
        );
        Some(lead_jid)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_idle_coop_pool(
        &mut self,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        work_dest: Option<GridPos>,
        now: SimTick,
    ) -> Vec<(bool, bool, u64, WorkerId, usize)> {
        let req_att = spec.personnel.attention_permille.min(1000);
        let mut idle_pool: Vec<(bool, bool, u64, WorkerId, usize)> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some()
                || !w.is_on_duty(now)
                || !w.skills.satisfies(spec.personnel.required_skills)
                || w.available_attention_permille() < req_att
            {
                continue;
            }
            let wait_req = self.wait_queue.iter().find(|r| r.worker_id == w.id);
            if let Some(req) = wait_req
                && !self.station_is_busy(req.station_id)
            {
                continue;
            }
            let can_lead = self
                .check_task_preconditions(
                    w.pos,
                    w.skills,
                    w.available_attention_permille(),
                    false,
                    task_id,
                    spec,
                    legacy_kind,
                    now,
                )
                .is_ok();
            let dist = if let Some(dest) = work_dest {
                self.nav
                    .find_path(&mut self.path_ws.0, w.pos, dest)
                    .map_or(u64::MAX, |steps| steps.len() as u64)
            } else {
                0
            };
            if dist != u64::MAX {
                idle_pool.push((!can_lead, wait_req.is_some(), dist, w.id, w_idx));
            }
        }
        idle_pool
            .sort_by_key(|(not_lead, in_wait, dist, wid, _)| (*not_lead, *in_wait, *dist, *wid));
        idle_pool
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_coop_gang_for_target(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        assigned_worker: Option<WorkerId>,
        work_dest: Option<GridPos>,
        count: usize,
        now: SimTick,
    ) -> Option<Vec<CoopPickSlot>> {
        let mut idle_pool = self.collect_idle_coop_pool(task_id, spec, legacy_kind, work_dest, now);
        let mut selected: Vec<CoopPickSlot> = Vec::new();
        if let Some(aw) = assigned_worker {
            if let Some(pos) = idle_pool.iter().position(|(_, _, _, wid, _)| *wid == aw) {
                let entry = idle_pool.remove(pos);
                if entry.0 {
                    return None;
                }
                selected.push(CoopPickSlot {
                    is_preempt: false,
                    is_wait: entry.1,
                    wid: entry.3,
                    w_idx: entry.4,
                });
            } else {
                let slot =
                    self.find_coop_preempt_slot(cand_meta, spec, work_dest, Some(aw), now)?;
                selected.push(CoopPickSlot {
                    is_preempt: true,
                    is_wait: false,
                    wid: slot.wid,
                    w_idx: slot.w_idx,
                });
            }
        }

        for entry in idle_pool {
            if selected.len() >= count {
                break;
            }
            if selected.is_empty() && entry.0 {
                continue;
            }
            selected.push(CoopPickSlot {
                is_preempt: false,
                is_wait: entry.1,
                wid: entry.3,
                w_idx: entry.4,
            });
        }

        while selected.len() < count {
            let need_lead = selected.is_empty();
            let picked = self.find_coop_preempt_candidate(
                cand_meta,
                spec,
                legacy_kind,
                work_dest,
                need_lead,
                &selected,
                task_id,
                now,
            )?;
            selected.push(CoopPickSlot {
                is_preempt: true,
                is_wait: false,
                wid: picked.wid,
                w_idx: picked.w_idx,
            });
        }

        if selected.len() == count {
            Some(selected)
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn find_coop_preempt_candidate(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        work_dest: Option<GridPos>,
        need_lead: bool,
        already_selected: &[CoopPickSlot],
        task_id: TaskId,
        now: SimTick,
    ) -> Option<CoopPickSlot> {
        let mut chosen: Option<CoopPickSlot> = None;
        for w_idx in 0..self.workers.len() {
            let wid = self.workers[w_idx].id;
            if already_selected.iter().any(|s| s.wid == wid) {
                continue;
            }
            if !self.check_worker_preemptable_for_coop(cand_meta, w_idx, spec, now) {
                continue;
            }
            if need_lead
                && self
                    .check_task_preconditions(
                        self.workers[w_idx].pos,
                        self.workers[w_idx].skills,
                        1000u16
                            .saturating_sub(self.workers[w_idx].supervision_attention_permille()),
                        false,
                        task_id,
                        spec,
                        legacy_kind,
                        now,
                    )
                    .is_err()
            {
                continue;
            }
            if let Some(dest) = work_dest
                && self
                    .nav
                    .find_path(&mut self.path_ws.0, self.workers[w_idx].pos, dest)
                    .is_none()
            {
                continue;
            }
            let slot = CoopPickSlot {
                is_preempt: true,
                is_wait: false,
                wid,
                w_idx,
            };
            if chosen.as_ref().is_none_or(|c| slot.wid < c.wid) {
                chosen = Some(slot);
            }
        }
        chosen
    }

    fn find_coop_preempt_slot(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        spec: &AtomicTaskSpec,
        work_dest: Option<GridPos>,
        only_worker: Option<WorkerId>,
        now: SimTick,
    ) -> Option<CoopPickSlot> {
        for w_idx in 0..self.workers.len() {
            let wid = self.workers[w_idx].id;
            if only_worker.is_some_and(|aw| aw != wid) {
                continue;
            }
            if !self.check_worker_preemptable_for_coop(cand_meta, w_idx, spec, now) {
                continue;
            }
            if let Some(dest) = work_dest
                && self
                    .nav
                    .find_path(&mut self.path_ws.0, self.workers[w_idx].pos, dest)
                    .is_none()
            {
                continue;
            }
            return Some(CoopPickSlot {
                is_preempt: true,
                is_wait: false,
                wid,
                w_idx,
            });
        }
        None
    }

    fn check_worker_preemptable_for_coop(
        &self,
        cand_meta: &CandidatePolicyMeta,
        w_idx: usize,
        spec: &AtomicTaskSpec,
        now: SimTick,
    ) -> bool {
        let w = &self.workers[w_idx];
        if !w.is_on_duty(now) || !w.skills.satisfies(spec.personnel.required_skills) {
            return false;
        }
        let Some(job) = w.cur_job.as_ref() else {
            return false;
        };
        if !job.kind.supports_preempt_resume()
            || job.lease.tasks.len() > 1
            || w.total_carried_reagents() > 0
            || crate::material::Inventory::carried_sample_of(&self.samples, w.id).is_some()
        {
            return false;
        }
        let Some(driver) = w.cur_driver.as_ref() else {
            return false;
        };
        if driver.ended || driver.holding_end_gate {
            return false;
        }
        let Some(cur_tid) = job.task_id else {
            return false;
        };
        let Some(cur_t_idx) = self.tasks.index_of(cur_tid) else {
            return false;
        };
        let TaskNode::Atomic { spec: cur_spec, .. } = self.tasks.get(cur_t_idx) else {
            return false;
        };
        if cur_spec.personnel.worker_count > 1
            || cur_spec.time.interrupt_policy != crate::task::InterruptPolicy::PreemptResume
        {
            return false;
        }
        let freed_att = 1000u16.saturating_sub(w.supervision_attention_permille());
        if freed_att < spec.personnel.attention_permille.min(1000) {
            return false;
        }
        let cur_meta = self.task_policy_meta(cur_tid, vec![cur_tid], now);
        self.dispatch_policy.should_preempt(cand_meta, &cur_meta)
    }

    fn commit_gang_selection(
        &mut self,
        gang: Vec<CoopPickSlot>,
        now: SimTick,
    ) -> (usize, WorkerId, Vec<(usize, WorkerId)>) {
        let mut finalized = Vec::with_capacity(gang.len());
        for s in gang {
            if s.is_preempt {
                let job = self.workers[s.w_idx].cur_job.as_ref().expect("preempt job");
                let cur_tid = job.task_id.expect("preempt task_id");
                let cur_t_idx = self.tasks.index_of(cur_tid).expect("valid task_idx");
                let delta = self.workers[s.w_idx]
                    .cur_driver
                    .as_ref()
                    .and_then(|d| {
                        d.cur_toil()
                            .filter(|t| t.complete_mode == crate::job::ToilCompleteMode::Delay)
                            .map(|_| d.ticks_spent_this_toil)
                    })
                    .unwrap_or(0);
                self.suspend_worker_for_preemption(s.w_idx, cur_tid, cur_t_idx, delta, now);
            } else if s.is_wait {
                self.wait_queue.remove_by_worker(s.wid);
            }
            finalized.push((s.w_idx, s.wid));
        }
        let lead = finalized[0];
        let rest = finalized[1..].to_vec();
        (lead.0, lead.1, rest)
    }
}
