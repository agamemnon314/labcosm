use super::World;
use crate::ids::{SampleId, StationId};
use crate::material::Inventory;
use crate::task::precedence::{GateOutcome, eval_end_gates};
use crate::task::{
    ActiveBatchRun, AvailabilityMode, BatchController, BatchMemberRun, BatchProcessMode,
    CancelStage, SampleFlowSpec, TaskNode,
};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn tick_batch_stations(&mut self, now: SimTick) -> bool {
        let mut freed = false;
        let mut order: Vec<(StationId, usize)> = self
            .stations
            .iter()
            .enumerate()
            .filter(|(_, s)| s.active_batch.is_some())
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(sid, _)| *sid);

        for (station_id, st_idx) in order {
            let mode = match self.stations[st_idx].active_batch.as_ref() {
                Some(b) => b.mode,
                None => continue,
            };
            match mode {
                BatchProcessMode::Single | BatchProcessMode::ParallelBatch => {
                    freed |= self.step_parallel_batch(station_id, st_idx, now);
                }
                BatchProcessMode::SerialBatch { availability } => {
                    freed |= self.step_serial_batch(station_id, st_idx, availability, now);
                }
            }
        }
        freed
    }

    fn step_parallel_batch(&mut self, station_id: StationId, st_idx: usize, now: SimTick) -> bool {
        let mut ready_to_release = false;
        if let Some(batch) = self.stations[st_idx].active_batch.as_mut()
            && now > batch.auto_start_tick
        {
            batch.ticks_remaining = batch.ticks_remaining.saturating_sub(1);
            for m in &mut batch.members {
                m.ticks_remaining = m.ticks_remaining.saturating_sub(1);
            }
            if batch.ticks_remaining == 0 {
                ready_to_release = true;
            }
        }
        if !ready_to_release {
            return false;
        }
        let batch = self.stations[st_idx]
            .active_batch
            .take()
            .expect("checked active_batch");
        let st_name = self.stations[st_idx].name.clone();
        let max_c = self.stations[st_idx].batch_spec.max_cycles_before_cip;
        BatchController::record_cycles_completed(
            max_c,
            &mut self.stations[st_idx].machine_state,
            batch.family_id,
            1,
        );
        let member_count = batch.members.len();
        for m in batch.members.clone() {
            self.release_batch_member(station_id, &st_name, &batch, m, now);
        }
        self.logs.record(
            now,
            "pbatch_complete",
            format!(
                "{st_name}({station_id}) p-batch 并行批完工并释放（{member_count} 项，t={now}）"
            ),
        );
        true
    }

    fn step_serial_batch(
        &mut self,
        station_id: StationId,
        st_idx: usize,
        availability: AvailabilityMode,
        now: SimTick,
    ) -> bool {
        let mut cycle_finished_idx: Option<usize> = None;
        let mut batch_done = false;
        if let Some(batch) = self.stations[st_idx].active_batch.as_mut()
            && now > batch.auto_start_tick
            && let Some(m) = batch.members.get_mut(batch.cur_member_idx)
        {
            batch.ticks_remaining = batch.ticks_remaining.saturating_sub(1);
            m.ticks_remaining = m.ticks_remaining.saturating_sub(1);
            if m.ticks_remaining == 0 {
                cycle_finished_idx = Some(batch.cur_member_idx);
                if batch.cur_member_idx + 1 < batch.members.len() {
                    batch.cur_member_idx += 1;
                } else {
                    batch_done = true;
                }
            }
        }
        if cycle_finished_idx.is_none() {
            return false;
        }
        let family_id = self.stations[st_idx]
            .active_batch
            .as_ref()
            .and_then(|b| b.family_id);
        let max_c = self.stations[st_idx].batch_spec.max_cycles_before_cip;
        BatchController::record_cycles_completed(
            max_c,
            &mut self.stations[st_idx].machine_state,
            family_id,
            1,
        );
        let st_name = self.stations[st_idx].name.clone();
        if availability == AvailabilityMode::ItemAvailability && !batch_done {
            let idx = cycle_finished_idx.expect("some");
            let (meta_clone, member) = {
                let b = self.stations[st_idx].active_batch.as_mut().expect("active");
                let mut m = b.members[idx].clone();
                m.released = true;
                b.members[idx].released = true;
                (b.clone(), m)
            };
            self.release_batch_member(station_id, &st_name, &meta_clone, member, now);
            return true;
        }
        if !batch_done {
            return false;
        }
        let batch = self.stations[st_idx]
            .active_batch
            .take()
            .expect("checked active_batch");
        for m in batch.members.iter().cloned() {
            if !m.released {
                self.release_batch_member(station_id, &st_name, &batch, m, now);
            }
        }
        self.logs.record(
            now,
            "sbatch_complete",
            format!("{st_name}({station_id}) s-batch 串行批序列全部完工（t={now}）"),
        );
        true
    }

    fn release_batch_member(
        &mut self,
        station_id: StationId,
        st_name: &str,
        batch: &ActiveBatchRun,
        member: BatchMemberRun,
        now: SimTick,
    ) {
        if let Some(smp_id) = member.sample_id {
            Inventory::move_to_station_output(&mut self.samples, smp_id, station_id);
            let t_idx = self.tasks.index_of(member.task_id);
            let (followup_opt, cancel_req) = self.member_followup_and_cancel(t_idx);
            let has_downstream = followup_opt.is_some()
                || self.has_pending_downstream_sample_consumer(station_id, smp_id);
            if !cancel_req && has_downstream {
                self.commit_task_produces(Some(member.task_id), now);
                self.release_task_supervision(member.task_id);
                if let Some(ti) = t_idx {
                    self.tasks
                        .mark_completed(ti, batch.started_by, batch.setup_job_id, 0, now);
                }
                Inventory::clear_owner(&mut self.samples, smp_id, Some(station_id));
                self.completions.push(crate::record::CompletionRecord {
                    job_id: batch.setup_job_id,
                    task_id: Some(member.task_id),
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
        let soft = match eval_end_gates(&self.tasks, member.task_id, now) {
            GateOutcome::Open { soft_penalty_milli } => soft_penalty_milli,
            _ => 0,
        };
        self.commit_task_produces(Some(member.task_id), now);
        self.release_task_supervision(member.task_id);
        if let Some(ti) = self.tasks.index_of(member.task_id) {
            self.tasks
                .mark_completed(ti, batch.started_by, batch.setup_job_id, soft, now);
        }
        self.completions.push(crate::record::CompletionRecord {
            job_id: batch.setup_job_id,
            task_id: Some(member.task_id),
            worker_id: batch.started_by,
            station_id: Some(station_id),
            start_tick: batch.batch_start_tick,
            completed_tick: now,
            walk_ticks: batch.walk_ticks,
            duration_ticks: batch.setup_ticks,
            auto_ticks: member.total_auto_ticks,
        });
        let _ = st_name;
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
