use super::*;
use crate::needs::{ActivityProgress, NeedsContext};

impl World {
    /// Classify the interval before a state transition. Waiting at a station or
    /// walking to it is not manual work, and a fault-paused operation is idle.
    pub(super) fn worker_needs_context(&self, worker_id: &WorkerId) -> NeedsContext {
        let Some(worker) = self.workers.get(worker_id) else {
            return NeedsContext::default();
        };
        let operation = worker
            .assignment_id
            .and_then(|id| self.assignments.get(&id))
            .and_then(|assignment| assignment.driver.waiting_operation)
            .and_then(|id| self.operations.get(&id))
            .filter(|operation| {
                operation.worker_id.as_ref() == Some(worker_id) && !operation.paused_by_fault
            });
        NeedsContext {
            offsite: worker
                .colony
                .as_ref()
                .is_some_and(|colony| colony.attendance == AttendanceState::OffSite),
            heavy_work: operation.is_some_and(|operation| {
                matches!(
                    operation.kind,
                    OperationKind::ManualStage | OperationKind::Cleaning
                )
            }),
            activity: operation
                .filter(|operation| operation.kind == OperationKind::Personal)
                .and_then(|operation| {
                    operation.personal_activity.map(|kind| {
                        // A virtual origin retains the fractional recovery phase
                        // if an operation is ever paused and later resumed. Time
                        // spent paused was settled under a context with no activity.
                        let executed_before_segment = operation
                            .total_duration_ms
                            .saturating_sub(operation.remaining_ms);
                        ActivityProgress {
                            kind,
                            started_at_ms: SimTime(
                                operation
                                    .segment_started_at_ms
                                    .0
                                    .saturating_sub(executed_before_segment),
                            ),
                            duration_ms: operation.total_duration_ms,
                        }
                    })
                }),
        }
    }

    /// Current displayed needs are a projection, never an observation side effect.
    pub(super) fn project_worker_needs(
        &self,
        worker_id: &WorkerId,
        now: SimTime,
    ) -> Option<WorkerColonyState> {
        let colony = self.workers.get(worker_id)?.colony.as_ref()?;
        let day_cycle = self.scenario.day_cycle.as_ref()?;
        Some(colony.projected(
            now,
            day_cycle,
            self.worker_needs_context(worker_id),
            &self.scenario.needs_tuning,
            &self.scenario.activity_tuning,
        ))
    }

    /// The event/command driver calls this before mutation; subsequent calls at
    /// the same timestamp are no-ops, including nested completion/cleanup paths.
    pub(super) fn flush_all_colony_needs(&mut self, now: SimTime) {
        let Some(day_cycle) = self.scenario.day_cycle.as_ref() else {
            return;
        };
        let contexts: Vec<_> = self
            .workers
            .keys()
            .map(|id| (id.clone(), self.worker_needs_context(id)))
            .collect();
        for (id, context) in contexts {
            if let Some(colony) = self
                .workers
                .get_mut(&id)
                .and_then(|worker| worker.colony.as_mut())
            {
                colony.advance_needs(
                    now,
                    day_cycle,
                    context,
                    &self.scenario.needs_tuning,
                    &self.scenario.activity_tuning,
                );
            }
        }
    }

    pub(super) fn validate_worker_needs(&self) -> Result<(), SimError> {
        let Some(day_cycle) = self.scenario.day_cycle.as_ref() else {
            return Ok(());
        };
        for worker in self.workers.values() {
            let colony = worker
                .colony
                .as_ref()
                .ok_or_else(|| SimError::InvariantViolation {
                    message: format!(
                        "worker {} has no colony state in a world with a day cycle",
                        worker.id
                    ),
                })?;
            colony
                .validate_state(self.now_ms, day_cycle.ms_per_game_hour)
                .map_err(|message| SimError::InvariantViolation {
                    message: format!("worker {}: {message}", worker.id),
                })?;
        }
        Ok(())
    }
}
