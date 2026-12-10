use super::super::World;
use crate::GridPos;
use crate::ids::{JobId, StationId, TaskId, WorkerId};
use crate::job::CandidatePolicyMeta;
use crate::task::{FacilityTarget, TaskNode};
use crate::time::SimTick;

#[derive(Clone, Copy)]
pub(super) struct CoopPickSlot {
    pub(super) is_preempt: bool,
    pub(super) is_wait: bool,
    pub(super) wid: WorkerId,
    pub(super) w_idx: usize,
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
            match self.expect_wf().tasks.get(t_idx) {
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

        let (sid, gang) = self.pick_coop_station_and_gang(
            cand_meta,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            assigned_worker,
            count,
            now,
        )?;

        let (lead_w_idx, lead_w_id, co_worker_slots) = self.commit_gang_selection(gang, now);
        self.expect_wf_mut().wait_queue.remove_by_task(task_id);
        let group = crate::CoopGroupId(self.ids.next_job_id);
        let lead_jid = self.launch_coop_station_worker_job(
            lead_w_idx,
            sid,
            Some(task_id),
            group,
            spec.personnel.worker_count,
            0,
            remaining_work,
            auto_ticks,
            now,
        )?;
        let mut co_workers = Vec::with_capacity(co_worker_slots.len());
        for (idx, (cw_idx, cw_id)) in co_worker_slots.into_iter().enumerate() {
            let cw_jid = self.launch_coop_station_worker_job(
                cw_idx,
                sid,
                Some(task_id),
                group,
                spec.personnel.worker_count,
                idx + 1,
                remaining_work,
                auto_ticks,
                now,
            )?;
            co_workers.push((cw_id, cw_jid));
        }
        self.register_group(Some(sid), (lead_w_id, lead_jid), &co_workers);
        self.expect_wf_mut().tasks.mark_in_progress_coop(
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
        let (spec, legacy_kind, assigned_worker, work_progress_ticks) =
            match self.expect_wf().tasks.get(t_idx) {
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
        if let Some(pos) = work_pos {
            self.check_room_cleanliness_gate(pos, spec.facility.role)
                .ok()?;
        }

        let slot_targets = work_pos.map(|p| vec![p; count]);
        let gang = self.pick_coop_gang_for_target(
            cand_meta,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            assigned_worker,
            slot_targets.as_deref(),
            count,
            now,
        )?;
        let (lead_w_idx, lead_w_id, co_worker_slots) = self.commit_gang_selection(gang, now);
        self.expect_wf_mut().wait_queue.remove_by_task(task_id);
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
        self.register_group(None, (lead_w_id, lead_jid), &co_workers);
        self.expect_wf_mut().tasks.mark_in_progress_coop(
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

    fn commit_gang_selection(
        &mut self,
        gang: Vec<CoopPickSlot>,
        now: SimTick,
    ) -> (usize, WorkerId, Vec<(usize, WorkerId)>) {
        let mut finalized = Vec::with_capacity(gang.len());
        for s in gang {
            if s.is_preempt {
                let job = self.workers[s.w_idx].cur_job.as_ref().expect("preempt job");
                let cur_tid = self.wf_job_task(job.id).expect("preempt task_id");
                let cur_t_idx = self
                    .expect_wf()
                    .tasks
                    .index_of(cur_tid)
                    .expect("valid task_idx");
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
                self.expect_wf_mut().wait_queue.remove_by_worker(s.wid);
            }
            finalized.push((s.w_idx, s.wid));
        }
        let lead = finalized[0];
        let rest = finalized[1..].to_vec();
        (lead.0, lead.1, rest)
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_coop_station_and_gang(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        task_id: TaskId,
        spec: &crate::task::AtomicTaskSpec,
        legacy_kind: Option<&crate::task::TaskKind>,
        assigned_worker: Option<WorkerId>,
        count: usize,
        now: SimTick,
    ) -> Option<(StationId, Vec<CoopPickSlot>)> {
        for &sid in spec.candidate_stations() {
            if self.station_is_busy(sid) {
                continue;
            }
            let Some(st_idx) = self.station_idx(sid) else {
                continue;
            };
            if crate::task::BatchController::check_machine_compatibility(
                sid,
                &self.stations[st_idx].machine_state,
                spec.facility.role,
                spec.facility.family_id,
            )
            .is_err()
                || self
                    .check_room_cleanliness_gate(
                        self.stations[st_idx].footprint_pos,
                        spec.facility.role,
                    )
                    .is_err()
            {
                continue;
            }
            let slot_targets: Vec<GridPos> = (0..count)
                .map(|slot_idx| self.stations[st_idx].interaction_spot_for_slot(slot_idx))
                .collect();
            if let Some(gang) = self.pick_coop_gang_for_target(
                cand_meta,
                task_id,
                spec,
                legacy_kind,
                assigned_worker,
                Some(&slot_targets),
                count,
                now,
            ) && gang.iter().all(|s| {
                self.credential_gate(s.wid, sid, crate::ActionPhase::Start)
                    .is_ok()
                    && self.workers[s.w_idx]
                        .skills
                        .satisfies(self.stations[st_idx].required_skills)
            }) {
                return Some((sid, gang));
            }
        }
        None
    }
}
