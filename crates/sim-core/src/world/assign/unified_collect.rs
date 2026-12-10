use super::World;
use super::unified::{UnifiedCandidate, UnifiedCandidateKind};
use crate::GridPos;
use crate::ids::StationId;
use crate::job::UNLOAD_UTILITY;
use crate::task::{
    AtomicTaskSpec, BatchController, BatchProcessMode, FacilityRole, FacilityTarget,
    SampleFlowSpec, TaskNode, TaskStatus,
};
use crate::time::SimTick;
use crate::world::batch_exec::BatchCohortPlan;

impl World {
    pub(super) fn collect_unified_candidates(&self, now: SimTick) -> Vec<UnifiedCandidate> {
        let mut out = Vec::new();
        for (t_idx, task_id, station_id, sample_id, unload_ticks) in
            self.collect_normal_unload_candidates()
        {
            let mut meta = self.task_policy_meta(task_id, vec![task_id], now);
            meta.utility_score = UNLOAD_UTILITY.max(meta.utility_score);
            out.push(UnifiedCandidate {
                meta,
                kind: UnifiedCandidateKind::NormalUnload {
                    t_idx,
                    task_id,
                    station_id,
                    sample_id,
                    unload_ticks,
                },
            });
        }
        self.collect_batch_candidates(now, &mut out);
        self.collect_ready_task_candidates(now, &mut out);
        out
    }

    fn collect_batch_candidates(&self, now: SimTick, out: &mut Vec<UnifiedCandidate>) {
        let mut station_ids: Vec<StationId> = self
            .stations
            .iter()
            .filter(|s| !matches!(s.batch_spec.mode, BatchProcessMode::Single))
            .map(|s| s.id)
            .collect();
        station_ids.sort();

        for sid in station_ids {
            if self.station_is_busy(sid) {
                continue;
            }
            let st_idx = self.station_idx(sid).expect("valid station");
            for fam in self.pending_families_for_station(sid) {
                if BatchController::check_machine_compatibility(
                    sid,
                    &self.stations[st_idx].machine_state,
                    FacilityRole::Process,
                    fam,
                )
                .is_err()
                {
                    continue;
                }
                let plan = self.evaluate_batch_cohort(sid, fam, now);
                if !plan.is_ready_to_launch || plan.member_tasks.is_empty() {
                    continue;
                }
                let meta =
                    self.task_policy_meta(plan.member_tasks[0], plan.member_tasks.clone(), now);
                out.push(UnifiedCandidate {
                    meta,
                    kind: UnifiedCandidateKind::BatchCohort {
                        station_id: sid,
                        family_id: fam,
                    },
                });
            }
        }
    }

    fn collect_ready_task_candidates(&self, now: SimTick, out: &mut Vec<UnifiedCandidate>) {
        for &id in self.expect_wf().tasks.ready_set() {
            let Some(t_idx) = self.expect_wf().tasks.index_of(id) else {
                continue;
            };
            let TaskNode::Atomic {
                spec,
                auto_claim: true,
                status,
                ..
            } = self.expect_wf().tasks.get(t_idx)
            else {
                continue;
            };
            if spec.personnel.worker_count == 0
                || !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. })
            {
                continue;
            }
            if matches!(spec.facility.target, FacilityTarget::Unbound { .. }) {
                out.push(UnifiedCandidate {
                    meta: self.task_policy_meta(id, vec![id], now),
                    kind: UnifiedCandidateKind::UnboundTask { t_idx, task_id: id },
                });
                continue;
            }
            let is_batch_process = spec.facility.role == FacilityRole::Process
                && spec
                    .primary_station_hint()
                    .is_some_and(|sid| self.is_batch_station(sid));
            if is_batch_process || self.expect_wf().wait_queue.iter().any(|r| r.task_id == id) {
                continue;
            }
            out.push(UnifiedCandidate {
                meta: self.task_policy_meta(id, vec![id], now),
                kind: UnifiedCandidateKind::StationTask { t_idx, task_id: id },
            });
        }
    }

    pub(super) fn first_physical_target_for_spec(
        &self,
        spec: &AtomicTaskSpec,
        station_opt: Option<StationId>,
    ) -> Option<GridPos> {
        if let Some(reag) = spec.material.consumes.iter().find(|r| r.amount > 0)
            && let Some(led) = self.reagents.get(&reag.reagent_id)
        {
            return Some(led.interaction_pos);
        }
        if let SampleFlowSpec::Single {
            sample_id,
            source_station,
            ..
        } = spec.material.sample_flow
            && let Ok(pos) = self.resolve_sample_pickup(sample_id, source_station)
        {
            return Some(pos);
        }
        if let Some(sid) = station_opt {
            return self
                .station_idx(sid)
                .map(|i| self.stations[i].interaction_pos);
        }
        match spec.facility.target {
            FacilityTarget::Unbound { work_pos } => work_pos,
            _ => None,
        }
    }

    pub(super) fn first_physical_target_for_batch(
        &self,
        plan: &BatchCohortPlan,
        st_inter: GridPos,
    ) -> GridPos {
        if let Some(reag) = plan.consumes.iter().find(|r| r.amount > 0)
            && let Some(led) = self.reagents.get(&reag.reagent_id)
        {
            return led.interaction_pos;
        }
        for &tid in &plan.member_tasks {
            if let Some(TaskNode::Atomic { spec, .. }) = self.expect_wf().tasks.find_node(tid)
                && let SampleFlowSpec::Single {
                    sample_id,
                    source_station,
                    ..
                } = spec.material.sample_flow
                && let Ok(pos) = self.resolve_sample_pickup(sample_id, source_station)
            {
                return pos;
            }
        }
        st_inter
    }
}
