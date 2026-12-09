use crate::World;
use crate::ids::{SampleId, StationId};
use crate::material::Inventory;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{ActiveBatchRun, BatchMemberRun, CancelStage, SampleFlowSpec, TaskNode};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn observe_batch_member(
        &mut self,
        station_id: StationId,
        batch: &ActiveBatchRun,
        member: BatchMemberRun,
        now: SimTick,
    ) {
        let Some(task) = member.task_ref else {
            return;
        };
        if let Some(smp_id) = member.sample_id {
            let t_idx = self.tasks.index_of(task);
            let (followup_opt, cancel_req) = self.member_followup_and_cancel(t_idx);
            let has_downstream = followup_opt.is_some()
                || self.has_pending_downstream_sample_consumer(station_id, smp_id);
            if !cancel_req && has_downstream {
                self.commit_task_produces(Some(task), now);
                if let Some(ti) = t_idx {
                    self.tasks
                        .mark_completed(ti, batch.started_by, batch.setup_job_id, 0, now);
                }
                Inventory::clear_owner(&mut self.samples, smp_id, Some(station_id));
                self.completions.push(crate::record::CompletionRecord {
                    job_id: batch.setup_job_id,
                    task_id: Some(task),
                    worker_id: batch.started_by,
                    station_id: Some(station_id),
                    start_tick: batch.batch_start_tick,
                    completed_tick: now,
                    walk_ticks: batch.walk_ticks,
                    duration_ticks: batch.setup_ticks,
                    auto_ticks: member.total_auto_ticks,
                });
            } else if let Some(ti) = t_idx {
                if cancel_req {
                    self.tasks
                        .request_cancel(ti, CancelStage::AwaitingUnloadForCancel);
                } else {
                    self.tasks.mark_awaiting_unload(ti, station_id, smp_id, now);
                }
            }
            return;
        }
        let soft = match eval_end_gates(&self.tasks, task, now) {
            GateOutcome::Open { soft_penalty_milli } => soft_penalty_milli,
            _ => 0,
        };
        self.commit_task_produces(Some(task), now);
        if let Some(ti) = self.tasks.index_of(task) {
            self.tasks
                .mark_completed(ti, batch.started_by, batch.setup_job_id, soft, now);
        }
        self.completions.push(crate::record::CompletionRecord {
            job_id: batch.setup_job_id,
            task_id: Some(task),
            worker_id: batch.started_by,
            station_id: Some(station_id),
            start_tick: batch.batch_start_tick,
            completed_tick: now,
            walk_ticks: batch.walk_ticks,
            duration_ticks: batch.setup_ticks,
            auto_ticks: member.total_auto_ticks,
        });
    }

    pub(in crate::world) fn has_pending_downstream_sample_consumer(
        &self,
        source_st: StationId,
        smp_id: SampleId,
    ) -> bool {
        self.tasks.iter_nodes().any(|n| match n {
            TaskNode::Atomic { spec, .. } if !n.is_terminal() => matches!(
                spec.material.sample_flow,
                SampleFlowSpec::Single {
                    sample_id,
                    source_station: Some(src),
                    ..
                } if sample_id == smp_id && src == source_st
            ),
            _ => false,
        })
    }

    fn member_followup_and_cancel(
        &self,
        t_idx: Option<usize>,
    ) -> (Option<crate::material::FollowupStep>, bool) {
        t_idx.map_or((None, false), |ti| match self.tasks.get(ti) {
            TaskNode::Atomic {
                spec,
                cancel_requested,
                ..
            } => (
                match &spec.material.sample_flow {
                    SampleFlowSpec::Single { followup, .. } => followup.clone(),
                    SampleFlowSpec::None => None,
                },
                *cancel_requested,
            ),
            TaskNode::Composite { .. } => (None, false),
        })
    }
}
