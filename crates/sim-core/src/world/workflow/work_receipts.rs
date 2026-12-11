use super::super::World;
use crate::job::FinishEffect;
use crate::{
    CompletionRecord, EnvironmentImpact, FacilityRole, SimTick, StationId, TaskId, TaskNode,
};

impl World {
    pub(in crate::world) fn admitted_finish(
        &self,
        task: Option<TaskId>,
        station: Option<StationId>,
    ) -> FinishEffect {
        let Some(TaskNode::Atomic { spec, .. }) = task.and_then(|t| self.wf()?.tasks.find_node(t))
        else {
            return FinishEffect::default();
        };
        let room = match self.admitted_impact(task, station) {
            EnvironmentImpact::SanitizesRoom(room) => Some(room),
            _ => None,
        };
        let cycle = station
            .filter(|_| spec.facility.role != FacilityRole::RoomSanitize)
            .map(|_| (spec.facility.role, spec.facility.family_id));
        let products = crate::material::DeclaredYield {
            amounts: spec.material.produces.clone(),
            receipt: if room.is_some() || !spec.material.produces.is_empty() {
                format!("[{}] ", task.expect("admission"))
            } else {
                String::new()
            },
        };
        FinishEffect {
            products,
            room,
            cycle,
        }
    }

    pub(in crate::world) fn needs_end_watch(&self, task: TaskId) -> bool {
        matches!(self.expect_wf().tasks.find_node(task),Some(TaskNode::Atomic{spec,..}) if spec.time.watch_until_confirmation)
    }

    pub(in crate::world) fn release_to_confirmation(
        &mut self,
        t: usize,
        task: TaskId,
        w: usize,
        now: SimTick,
    ) {
        let worker_id = self.workers[w].id;
        let job = self
            .release_worker_job_without_task_mutation(w)
            .expect("completed execution");
        let receipt = CompletionRecord {
            job_id: job.id,
            task_id: Some(task),
            worker_id,
            station_id: job.target_station,
            start_tick: job.start_tick,
            completed_tick: now,
            walk_ticks: job.walk_ticks,
            duration_ticks: job.duration_ticks,
            auto_ticks: 0,
        };
        let wf = self.expect_wf_mut();
        wf.work_receipts.insert(task, receipt);
        wf.tasks
            .mark_holding_end_gate(t, job.target_station, None, None, now);
    }

    pub(in crate::world) fn discard_work_receipt(&mut self, task: TaskId) {
        self.expect_wf_mut().work_receipts.remove(&task);
    }

    pub(in crate::world) fn confirm_finished_work(
        &mut self,
        t: usize,
        task: TaskId,
        penalty: i64,
        now: SimTick,
    ) -> bool {
        let Some(receipt) = self.expect_wf_mut().work_receipts.remove(&task) else {
            return false;
        };
        self.expect_wf_mut().tasks.mark_completed(
            t,
            receipt.worker_id,
            receipt.job_id,
            penalty,
            now,
        );
        self.completions.push(receipt);
        true
    }
}
