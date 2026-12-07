use super::*;
use crate::jobs::{InterruptOutcome, JobCondition, JobDriver, Toil};

#[path = "job_drivers/cleaning.rs"]
mod cleaning;
#[path = "job_drivers/personal.rs"]
mod personal;
#[path = "job_drivers/stage.rs"]
mod stage;
#[path = "job_drivers/validation.rs"]
mod validation;

impl World {
    /// Run instantaneous actions until a movement, external condition or operation
    /// yields. A single persisted cursor drives all job types and resume paths.
    pub(super) fn advance_assignment_sync(
        &mut self,
        assignment_id: AssignmentId,
        now: SimTime,
    ) -> Result<(), SimError> {
        for _ in 0..MAX_SYNC_CHAIN_STEPS {
            let Some(asg) = self.assignments.get(&assignment_id).cloned() else {
                return Ok(());
            };
            if self.workers[&asg.worker_id].motion.is_some()
                || asg.driver.waiting_operation.is_some()
            {
                return Ok(());
            }
            let Some(toil) = asg.driver.current().cloned() else {
                return self.finish_job(assignment_id, JobCondition::Succeeded, now);
            };
            if let Some(reason) = self.toil_failure_reason(&asg, &toil) {
                let worker = &self.workers[&asg.worker_id];
                if worker.carried_sample.is_some()
                    || worker.carried_tool.is_some()
                    || !asg.carried_materials.is_empty()
                {
                    return Err(SimError::InvariantViolation {
                        message: format!("committed job {assignment_id} became stranded: {reason}"),
                    });
                }
                return self.finish_job(assignment_id, JobCondition::Incompletable, now);
            }
            self.flush_all_colony_needs(now);
            self.workers.get_mut(&asg.worker_id).unwrap().flush_metrics(
                &self.assignments,
                &self.operations,
                now,
            );
            match toil {
                Toil::Move { goal, .. } => {
                    if self.workers[&asg.worker_id].pos != goal {
                        self.start_worker_walk(&asg.worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                }
                Toil::WaitForStation { station_id, .. } => {
                    let station = self.stations.get(&station_id).ok_or_else(|| {
                        SimError::InvariantViolation {
                            message: format!(
                                "job {assignment_id} lost reserved station {station_id}"
                            ),
                        }
                    })?;
                    if station.fault.is_some() {
                        return Ok(());
                    }
                }
                Toil::IssueMaterials { storage_id } => {
                    self.toil_issue_materials(&asg, &storage_id)?
                }
                Toil::PickUpSample { source_station_id } => {
                    self.toil_pick_up_sample(&asg, &source_station_id, now)?
                }
                Toil::TakeTool { dock_id } => self.toil_take_tool(&asg, &dock_id)?,
                Toil::ReturnTool { dock_id } => self.toil_return_tool(&asg, &dock_id, now)?,
                Toil::ExitCampus { gate_id } => self.toil_exit_campus(&asg, &gate_id),
                Toil::ManualStage => {
                    self.toil_start_manual(&asg, now)?;
                    return Ok(());
                }
                Toil::CleanStation => {
                    self.toil_start_cleaning(&asg, now)?;
                    return Ok(());
                }
                Toil::UseFacility {
                    station_id,
                    activity,
                } => {
                    self.toil_start_personal(&asg, station_id, activity, now)?;
                    return Ok(());
                }
            }
            self.assignments
                .get_mut(&assignment_id)
                .unwrap()
                .driver
                .cursor += 1;
        }
        Err(SimError::SyncActionChainLimitExceeded {
            detail: format!("job {assignment_id} exceeded {MAX_SYNC_CHAIN_STEPS} instant actions"),
        })
    }

    fn toil_failure_reason(&self, asg: &Assignment, toil: &Toil) -> Option<&'static str> {
        match toil {
            Toil::Move { goal, .. }
                if self
                    .grid
                    .find_path(self.workers[&asg.worker_id].pos, *goal)
                    .is_none() =>
            {
                Some("destination unreachable")
            }
            Toil::UseFacility {
                station_id: Some(station_id),
                activity,
            } => {
                let Some(station) = self.stations.get(station_id) else {
                    return Some("facility removed");
                };
                if station.fault.is_some()
                    || station.availability != StationAvailability::Active
                    || activity.required_facility() != Some(station.kind)
                {
                    return Some("facility unavailable");
                }
                let valid_claim = asg.facility_token.is_some_and(|token| {
                    self.reservations.records.get(&token).is_some_and(|record| {
                        record.owner == ReservationOwner::Assignment { id: asg.id }
                            && record.target
                                == ReservationTarget::FacilitySlot {
                                    station_id: station_id.clone(),
                                }
                    })
                });
                if valid_claim {
                    None
                } else {
                    Some("facility claim lost")
                }
            }
            _ => None,
        }
    }

    fn begin_job_operation(&mut self, operation: Operation, now: SimTime) -> Result<(), SimError> {
        let finish_at = now
            .checked_add_ms(operation.remaining_ms)
            .map_err(|message| SimError::InvariantViolation { message })?;
        let id = operation.id;
        let generation = operation.generation;
        if let Some(assignment_id) = operation.assignment_id {
            self.assignments
                .get_mut(&assignment_id)
                .unwrap()
                .driver
                .waiting_operation = Some(id);
        }
        self.operations.insert(id, operation);
        self.push_event(
            finish_at,
            EventPhase::WorldChange,
            EventPayload::OperationCompleted {
                operation_id: id,
                generation,
            },
        );
        Ok(())
    }

    /// Completion resumes the current action; it never independently rewrites a
    /// second AssignmentStep state machine.
    pub(super) fn handle_operation_completed(
        &mut self,
        operation_id: OperationId,
        generation: u64,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        if !self.operation_event_is_current(operation_id, generation, now) {
            return Ok(());
        }
        let Some(op) = self.operations.get(&operation_id).cloned() else {
            return Ok(());
        };
        if let Some(id) = op.assignment_id
            && self
                .assignments
                .get(&id)
                .is_none_or(|a| a.driver.waiting_operation != Some(operation_id))
        {
            return Err(SimError::InvariantViolation {
                message: format!("operation {operation_id} is not awaited by its job {id}"),
            });
        }
        self.flush_all_colony_needs(now);
        if let Some(station) = op
            .station_id
            .as_ref()
            .and_then(|id| self.stations.get_mut(id))
        {
            station.flush_metrics(&self.reservations, now);
        }
        if let Some(worker) = op
            .worker_id
            .as_ref()
            .and_then(|id| self.workers.get_mut(id))
        {
            worker.flush_metrics(&self.assignments, &self.operations, now);
        }
        self.operations.remove(&operation_id);
        match op.kind {
            OperationKind::ManualStage => self.complete_manual_operation(&op, now, source_ref)?,
            OperationKind::AutoStage => self.complete_auto_operation(&op, now, source_ref)?,
            OperationKind::Cleaning => self.complete_cleaning_operation(&op, now, source_ref)?,
            OperationKind::Personal => self.complete_personal_operation(&op, source_ref)?,
        }
        if let Some(id) = op.assignment_id {
            let driver = &mut self.assignments.get_mut(&id).unwrap().driver;
            driver.waiting_operation = None;
            driver.cursor += 1;
            self.advance_assignment_sync(id, now)?;
        }
        self.schedule_dispatch(now);
        Ok(())
    }

    pub(super) fn job_is_safely_interruptible(&self, worker_id: &WorkerId) -> bool {
        let Some(worker) = self.workers.get(worker_id) else {
            return false;
        };
        let Some(asg) = worker
            .assignment_id
            .and_then(|id| self.assignments.get(&id))
        else {
            return true;
        };
        worker.carried_sample.is_none()
            && worker.carried_tool.is_none()
            && asg.carried_materials.is_empty()
            && asg.driver.waiting_operation.is_none_or(|id| {
                self.operations
                    .get(&id)
                    .is_some_and(|op| op.kind == OperationKind::Personal)
            })
            && !matches!(
                asg.kind,
                WorkRequestKind::Personal {
                    activity: PersonalActivityKind::PunchIn | PersonalActivityKind::PunchOut,
                    ..
                }
            )
    }

    pub(super) fn try_interrupt_job(
        &mut self,
        worker_id: &WorkerId,
        condition: JobCondition,
        now: SimTime,
    ) -> Result<InterruptOutcome, SimError> {
        let Some(id) = self.workers.get(worker_id).and_then(|w| w.assignment_id) else {
            return Ok(InterruptOutcome::NoJob);
        };
        if !self.job_is_safely_interruptible(worker_id) {
            return Ok(InterruptOutcome::Deferred);
        }
        // Routine reconsideration must not oscillate between partially satisfied
        // necessary activities. Explicit user interruption is a separate policy.
        if condition == JobCondition::InterruptOptional
            && matches!(&self.assignments[&id].kind,
                WorkRequestKind::Personal { activity, .. }
                    if !activity.is_slack() && *activity != PersonalActivityKind::IdleWander)
        {
            return Ok(InterruptOutcome::Deferred);
        }
        self.finish_job(id, condition, now)?;
        Ok(InterruptOutcome::Interrupted)
    }

    /// Every job end goes through one finalizer. Physical cargo may never vanish;
    /// unsafe interruption is deferred by try_interrupt_job until a safe boundary.
    fn finish_job(
        &mut self,
        id: AssignmentId,
        condition: JobCondition,
        now: SimTime,
    ) -> Result<(), SimError> {
        let Some(asg) = self.assignments.get(&id).cloned() else {
            return Ok(());
        };
        let worker = &self.workers[&asg.worker_id];
        if worker.carried_sample.is_some()
            || worker.carried_tool.is_some()
            || !asg.carried_materials.is_empty()
        {
            return Err(SimError::InvariantViolation {
                message: format!("cannot end job {id} while carrying physical resources"),
            });
        }
        if asg.driver.waiting_operation.is_some_and(|op_id| {
            self.operations
                .get(&op_id)
                .is_some_and(|op| op.kind != OperationKind::Personal)
        }) {
            return Err(SimError::InvariantViolation {
                message: format!("cannot end job {id} during committed work"),
            });
        }
        self.flush_all_colony_needs(now);
        self.workers.get_mut(&asg.worker_id).unwrap().flush_metrics(
            &self.assignments,
            &self.operations,
            now,
        );
        if let Some(op_id) = asg.driver.waiting_operation
            && let Some(op) = self.operations.remove(&op_id)
            && let Some(station) = op.station_id.and_then(|sid| self.stations.get_mut(&sid))
        {
            station.facility_occupants.remove(&asg.worker_id);
        }
        self.reservations
            .release_owner(&ReservationOwner::Assignment { id }, &mut self.materials)
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.assignments.remove(&id);
        let worker = self.workers.get_mut(&asg.worker_id).unwrap();
        worker.assignment_id = None;
        worker.motion = None;
        if condition != JobCondition::Succeeded
            && let Some(colony) = worker.colony.as_mut()
        {
            match asg.kind {
                WorkRequestKind::Personal {
                    activity: PersonalActivityKind::PunchIn,
                    ..
                } => colony.attendance = AttendanceState::OffSite,
                WorkRequestKind::Personal {
                    activity: PersonalActivityKind::PunchOut,
                    ..
                } => colony.attendance = AttendanceState::OnDuty,
                _ => {}
            }
        }
        self.push_audit(
            AuditEventKind::JobEnded,
            asg.worker_id.as_str(),
            vec![id.to_string()],
            &id.to_string(),
            format!("任务 {id} 结束：{condition:?}"),
        );
        self.schedule_dispatch(now);
        Ok(())
    }
}

#[cfg(test)]
#[path = "job_drivers/tests.rs"]
mod tests;
