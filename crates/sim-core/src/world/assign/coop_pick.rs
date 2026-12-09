use super::super::World;
use super::coop::CoopPickSlot;
use crate::GridPos;
use crate::ids::{TaskId, WorkerId};
use crate::job::CandidatePolicyMeta;
use crate::task::{AtomicTaskSpec, TaskKind, TaskNode};
use crate::time::SimTick;

pub(super) type IdlePoolEntry = (bool, bool, u64, WorkerId, usize);

impl World {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_coop_gang_for_target(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        assigned_worker: Option<WorkerId>,
        slot_targets: Option<&[GridPos]>,
        count: usize,
        now: SimTick,
    ) -> Option<Vec<CoopPickSlot>> {
        let lead_dest = slot_targets.and_then(|t| t.first().copied());
        let distinct_spots = slot_targets.is_some_and(|t| t.iter().any(|&p| Some(p) != lead_dest));
        let mut idle_pool =
            self.collect_idle_coop_pool(task_id, spec, legacy_kind, lead_dest, distinct_spots, now);
        let mut slots: Vec<Option<CoopPickSlot>> = vec![None; count];
        let mut chosen_ids: Vec<CoopPickSlot> = Vec::with_capacity(count);
        if !self.pick_coop_lead_from_assigned_or_idle(
            cand_meta,
            spec,
            assigned_worker,
            lead_dest,
            &mut idle_pool,
            &mut slots[0],
            &mut chosen_ids,
            now,
        ) {
            return None;
        }
        self.fill_coop_idle_coworkers(
            slot_targets,
            distinct_spots,
            &mut idle_pool,
            &mut slots,
            &mut chosen_ids,
        );
        for (slot_idx, slot_out) in slots.iter_mut().enumerate() {
            if slot_out.is_some() {
                continue;
            }
            let slot_dest = slot_targets.and_then(|t| t.get(slot_idx).copied());
            let picked = self.find_coop_preempt_candidate(
                cand_meta,
                spec,
                legacy_kind,
                slot_dest,
                slot_idx == 0,
                &chosen_ids,
                task_id,
                now,
            )?;
            let s = CoopPickSlot {
                is_preempt: true,
                is_wait: false,
                wid: picked.wid,
                w_idx: picked.w_idx,
            };
            *slot_out = Some(s);
            chosen_ids.push(s);
        }
        slots.into_iter().collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_coop_lead_from_assigned_or_idle(
        &mut self,
        cand_meta: &CandidatePolicyMeta,
        spec: &AtomicTaskSpec,
        assigned_worker: Option<WorkerId>,
        lead_dest: Option<GridPos>,
        idle_pool: &mut Vec<IdlePoolEntry>,
        lead_slot: &mut Option<CoopPickSlot>,
        chosen_ids: &mut Vec<CoopPickSlot>,
        now: SimTick,
    ) -> bool {
        if let Some(aw) = assigned_worker {
            if let Some(pos) = idle_pool
                .iter()
                .position(|(_, _, dist, wid, _)| *wid == aw && *dist != u64::MAX)
            {
                let entry = idle_pool.remove(pos);
                if entry.0 {
                    return false;
                }
                let s = CoopPickSlot {
                    is_preempt: false,
                    is_wait: entry.1,
                    wid: entry.3,
                    w_idx: entry.4,
                };
                *lead_slot = Some(s);
                chosen_ids.push(s);
                return true;
            }
            let Some(s) = self.find_coop_preempt_slot(cand_meta, spec, lead_dest, Some(aw), now)
            else {
                return false;
            };
            *lead_slot = Some(s);
            chosen_ids.push(s);
            return true;
        }
        if let Some(pos) = idle_pool
            .iter()
            .position(|(not_lead, _, dist, _, _)| !*not_lead && *dist != u64::MAX)
        {
            let entry = idle_pool.remove(pos);
            let s = CoopPickSlot {
                is_preempt: false,
                is_wait: entry.1,
                wid: entry.3,
                w_idx: entry.4,
            };
            *lead_slot = Some(s);
            chosen_ids.push(s);
        }
        true
    }

    fn fill_coop_idle_coworkers(
        &mut self,
        slot_targets: Option<&[GridPos]>,
        distinct_spots: bool,
        idle_pool: &mut Vec<IdlePoolEntry>,
        slots: &mut [Option<CoopPickSlot>],
        chosen_ids: &mut Vec<CoopPickSlot>,
    ) {
        for (slot_idx, slot_out) in slots.iter_mut().enumerate().skip(1) {
            let slot_dest = slot_targets.and_then(|t| t.get(slot_idx).copied());
            let picked_pos = if !distinct_spots {
                (!idle_pool.is_empty()).then_some(0)
            } else {
                self.pick_best_idle_for_spot(idle_pool, slot_dest)
            };
            if let Some(pos) = picked_pos {
                let entry = idle_pool.remove(pos);
                let s = CoopPickSlot {
                    is_preempt: false,
                    is_wait: entry.1,
                    wid: entry.3,
                    w_idx: entry.4,
                };
                *slot_out = Some(s);
                chosen_ids.push(s);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_idle_coop_pool(
        &mut self,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        lead_dest: Option<GridPos>,
        allow_lead_unreachable: bool,
        now: SimTick,
    ) -> Vec<IdlePoolEntry> {
        let req_att = spec.personnel.attention_permille.min(1000);
        let mut idle_pool: Vec<IdlePoolEntry> = Vec::new();
        for w_idx in 0..self.workers.len() {
            let w = &self.workers[w_idx];
            if w.cur_job.is_some()
                || !w.is_available_for_work(now)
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
                .is_ok();
            let dist = if let Some(dest) = lead_dest {
                self.nav
                    .find_path(&mut self.path_ws.0, w.pos, dest)
                    .map_or(u64::MAX, |steps| self.nav.path_ticks(&steps))
            } else {
                0
            };
            if dist != u64::MAX || allow_lead_unreachable {
                idle_pool.push((!can_lead, wait_req.is_some(), dist, w.id, w_idx));
            }
        }
        idle_pool
            .sort_by_key(|(not_lead, in_wait, dist, wid, _)| (*not_lead, *in_wait, *dist, *wid));
        idle_pool
    }

    fn pick_best_idle_for_spot(
        &mut self,
        idle_pool: &[IdlePoolEntry],
        slot_dest: Option<GridPos>,
    ) -> Option<usize> {
        let Some(dest) = slot_dest else {
            return (!idle_pool.is_empty()).then_some(0);
        };
        let mut best: Option<((bool, bool, u64, WorkerId), usize)> = None;
        for (idx, &(not_lead, in_wait, _, wid, w_idx)) in idle_pool.iter().enumerate() {
            let Some(steps) =
                self.nav
                    .find_path(&mut self.path_ws.0, self.workers[w_idx].pos, dest)
            else {
                continue;
            };
            let key = (not_lead, in_wait, self.nav.path_ticks(&steps), wid);
            if best.is_none_or(|(b_key, _)| key < b_key) {
                best = Some((key, idx));
            }
        }
        best.map(|(_, idx)| idx)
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
                        Some(self.workers[w_idx].id),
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
        if !w.is_available_for_work(now) || !w.skills.satisfies(spec.personnel.required_skills) {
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
}
