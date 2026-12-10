use super::{
    World, autonomous_setup, batch_cancel, manual_check, safe_return, sample_load, sample_unload,
    unbound_work,
};
use crate::ids::{JobId, TaskId, WorkerId};
use crate::job::{Job, JobCondition, JobKind};
use crate::record::CancellationRecord;
use crate::time::SimTick;
use crate::world::CommandOutcome;

impl World {
    pub(super) fn abort_job_before_pickup(
        &mut self,
        worker_id: WorkerId,
        worker_name: &str,
        job: &mut Job,
        condition: JobCondition,
        was_moving: bool,
        now: SimTick,
    ) {
        self.release_job_reagent_reservations(job);
        let job_task = self.wf_job_task(job.id);
        let leased_tasks = self.wf_job_leased_tasks(job.id).to_vec();
        for &smp_id in &job.lease.samples {
            if let Some(si) = self.sample_idx(smp_id)
                && self.samples[si].claim == Some(crate::MaterialClaim::Job(job.id))
            {
                crate::material::Inventory::release_claim(&mut self.samples[si]);
            }
            for &tid in &leased_tasks {
                self.wf_clear_sample_task_matching(smp_id, Some(tid));
            }
            if let Some(tid) = job_task {
                self.wf_clear_sample_task_matching(smp_id, Some(tid));
            }
        }
        if condition == JobCondition::Preempted {
            for &tid in &leased_tasks {
                self.wf_clear_samples_for_task(tid);
            }
            return;
        }
        if let Some(task_id) = job_task
            && let Some(t_idx) = self.expect_wf().tasks.index_of(task_id)
        {
            self.expect_wf_mut().tasks.mark_cancelled(t_idx, now);
        }
        self.cancellations.push(CancellationRecord {
            task_id: job_task,
            job_id: Some(job.id),
            worker_id: Some(worker_id),
            station_id: job.target_station,
            cancelled_tick: now,
            was_moving,
        });
        self.logs.record(
            now,
            "job_cancelled",
            format!(
                "{worker_name}({worker_id}) 取消任务 {}（原因 {:?}），已释放人员与设备",
                job.id, condition
            ),
        );
    }

    pub(in crate::world) fn cancel_in_progress_job(
        &mut self,
        t_idx: usize,
        w_idx: usize,
        worker_id: WorkerId,
        task_id: TaskId,
        job_id: JobId,
        now: SimTick,
    ) -> CommandOutcome {
        let Some(kind) = self.workers[w_idx].cur_job.as_ref().map(|j| j.kind) else {
            return CommandOutcome::Rejected {
                reason: super::super::RejectReason::JobNotActive { job_id },
            };
        };
        match kind {
            JobKind::ManualCheck => {
                manual_check::cancel_in_progress(self, t_idx, w_idx, task_id, job_id, now)
            }
            JobKind::UnboundWork => {
                unbound_work::cancel_in_progress(self, t_idx, w_idx, task_id, job_id, now)
            }
            JobKind::AutonomousSetup => {
                autonomous_setup::cancel_in_progress(self, t_idx, w_idx, task_id, job_id, now)
            }
            JobKind::SampleLoad => {
                sample_load::cancel_in_progress(self, t_idx, w_idx, worker_id, task_id, job_id, now)
            }
            JobKind::BatchSetupLoad => {
                batch_cancel::cancel_in_progress(self, t_idx, w_idx, task_id, job_id, now)
            }
            JobKind::SampleUnloadReturn => {
                sample_unload::cancel_in_progress(self, t_idx, task_id, now)
            }
            JobKind::SafeReturn => safe_return::cancel_in_progress(task_id),
            JobKind::Handling | JobKind::ChamberTransfer => {
                self.cancel_sample_route(t_idx, w_idx, task_id, job_id, now)
            }
        }
    }
}
