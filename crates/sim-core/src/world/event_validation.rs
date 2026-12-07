//! Continuations must agree with the authoritative operation clock. Old events
//! remain harmless in the queue after faults, interruptions and completions.
use super::*;

impl World {
    /// One predicate for the queue's effective-event view and the completion
    /// handler. A matching generation alone does not establish that execution
    /// has reached the operation's current deadline.
    pub(super) fn operation_event_is_current(
        &self,
        operation_id: OperationId,
        generation: u64,
        at: SimTime,
    ) -> bool {
        self.operations.get(&operation_id).is_some_and(|operation| {
            operation.id == operation_id
                && !operation.paused_by_fault
                && operation.generation == generation
                && operation
                    .segment_started_at_ms
                    .checked_add_ms(operation.remaining_ms)
                    .is_ok_and(|deadline| deadline == at)
        })
    }

    /// Public world states and snapshots are observed after settling the current
    /// timestamp. Every unpaused operation therefore has a future continuation;
    /// paused operations retain their remaining work without a completion event.
    /// Stale historical events are allowed and do not count as continuations.
    pub(super) fn validate_operation_events(&self) -> Result<(), SimError> {
        let events = self.event_queue.to_sorted_vec();
        for (id, operation) in &self.operations {
            if *id != operation.id
                || id.0 == 0
                || operation.generation == 0
                || operation.total_duration_ms == 0
                || operation.total_duration_ms > crate::time::MAX_SAFE_SIM_TIME_MS
                || operation.remaining_ms > operation.total_duration_ms
                || operation.segment_started_at_ms > self.now_ms
            {
                return Err(SimError::InvariantViolation {
                    message: format!("operation {id} has invalid identity or execution clock"),
                });
            }
            if operation.paused_by_fault {
                continue;
            }
            let deadline = operation
                .segment_started_at_ms
                .checked_add_ms(operation.remaining_ms)
                .map_err(|message| SimError::InvariantViolation {
                    message: format!("operation {id} has invalid completion deadline: {message}"),
                })?;
            if deadline <= self.now_ms {
                return Err(SimError::InvariantViolation {
                    message: format!(
                        "operation {id} has an unsettled or expired completion deadline"
                    ),
                });
            }
            if !events.iter().any(|event| {
                event.phase == EventPhase::WorldChange
                    && matches!(event.payload, EventPayload::OperationCompleted {
                        operation_id, generation,
                    } if operation_id == *id
                        && self.operation_event_is_current(operation_id, generation, event.time_ms))
            }) {
                return Err(SimError::InvariantViolation {
                    message: format!(
                        "operation {id} is executing without its current completion event"
                    ),
                });
            }
        }
        Ok(())
    }
}
