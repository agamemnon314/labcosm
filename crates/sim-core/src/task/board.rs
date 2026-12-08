use super::{TaskRecord, TaskStatus};
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Canonical cancellation stage labels for [`TaskStatus::Cancelling`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum CancelStage {
    WaitingAutoFinishForRecovery,
    AwaitingUnloadForCancel,
    SafeUnloadAndReturn,
    SafeUnloadStrandedUpstream,
    UnloadingAndReturning,
    ReturningCarriedMaterials,
}

impl CancelStage {
    #[must_use]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::WaitingAutoFinishForRecovery => "等待设备完成并安全回收样品",
            Self::AwaitingUnloadForCancel => "等待卸载并归位样品",
            Self::SafeUnloadAndReturn => "安全卸载并归位样品",
            Self::SafeUnloadStrandedUpstream => "安全卸载上游滞留样品并归位",
            Self::UnloadingAndReturning => "正在卸载/送回样品归位",
            Self::ReturningCarriedMaterials => "安全退回手中样品/试剂",
        }
    }
}

/// Single authoritative writer for [`TaskRecord`] status transitions (`R2`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct TaskBoard {
    tasks: Vec<TaskRecord>,
}

impl TaskBoard {
    pub(crate) fn push(&mut self, record: TaskRecord) {
        self.tasks.push(record);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &TaskRecord> {
        self.tasks.iter()
    }

    #[must_use]
    pub(crate) fn get(&self, idx: usize) -> &TaskRecord {
        &self.tasks[idx]
    }

    #[must_use]
    pub(crate) fn index_of(&self, task_id: TaskId) -> Option<usize> {
        self.tasks.iter().position(|t| t.id == task_id)
    }

    #[must_use]
    pub(crate) fn find(&self, task_id: TaskId) -> Option<&TaskRecord> {
        self.tasks.iter().find(|t| t.id == task_id)
    }

    #[must_use]
    pub(crate) fn to_vec(&self) -> Vec<TaskRecord> {
        self.tasks.clone()
    }

    pub(crate) fn mark_in_progress(
        &mut self,
        idx: usize,
        worker_id: WorkerId,
        job_id: JobId,
        started_tick: SimTick,
    ) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            matches!(
                task.status,
                TaskStatus::Pending | TaskStatus::AwaitingUnload { .. }
            ),
            "invalid transition to InProgress from {:?}",
            task.status
        );
        task.status = TaskStatus::InProgress {
            worker_id,
            job_id,
            started_tick,
        };
    }

    pub(crate) fn mark_autonomous(
        &mut self,
        idx: usize,
        started_by: WorkerId,
        setup_job_id: JobId,
        auto_started_tick: SimTick,
    ) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            matches!(task.status, TaskStatus::InProgress { .. }),
            "invalid transition to AutonomousRunning from {:?}",
            task.status
        );
        task.status = TaskStatus::AutonomousRunning {
            started_by,
            setup_job_id,
            auto_started_tick,
        };
    }

    pub(crate) fn mark_awaiting_unload(
        &mut self,
        idx: usize,
        station_id: StationId,
        sample_id: SampleId,
        ready_tick: SimTick,
    ) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            matches!(task.status, TaskStatus::AutonomousRunning { .. }),
            "invalid transition to AwaitingUnload from {:?}",
            task.status
        );
        task.status = TaskStatus::AwaitingUnload {
            station_id,
            sample_id,
            ready_tick,
        };
    }

    pub(crate) fn request_cancel(&mut self, idx: usize, stage: CancelStage) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            !matches!(
                task.status,
                TaskStatus::Completed { .. } | TaskStatus::Cancelled { .. }
            ),
            "cannot transition terminal status {:?} to Cancelling",
            task.status
        );
        task.cancel_requested = true;
        task.status = TaskStatus::Cancelling {
            stage: stage.label().to_owned(),
        };
    }

    pub(crate) fn mark_completed(
        &mut self,
        idx: usize,
        worker_id: WorkerId,
        job_id: JobId,
        completed_tick: SimTick,
    ) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            matches!(
                task.status,
                TaskStatus::InProgress { .. } | TaskStatus::AutonomousRunning { .. }
            ),
            "invalid transition to Completed from {:?}",
            task.status
        );
        task.status = TaskStatus::Completed {
            worker_id,
            job_id,
            completed_tick,
        };
    }

    pub(crate) fn mark_cancelled(&mut self, idx: usize, cancelled_tick: SimTick) {
        let task = &mut self.tasks[idx];
        debug_assert!(
            matches!(
                task.status,
                TaskStatus::Pending | TaskStatus::InProgress { .. } | TaskStatus::Cancelling { .. }
            ),
            "invalid transition to Cancelled from {:?}",
            task.status
        );
        task.status = TaskStatus::Cancelled { cancelled_tick };
    }
}
