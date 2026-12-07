use super::*;

impl World {
    pub(super) fn toil_take_tool(
        &mut self,
        asg: &Assignment,
        dock_id: &StationId,
    ) -> Result<(), SimError> {
        let WorkRequestKind::CleanStation { ref tool_id, .. } = asg.kind else {
            return Err(SimError::InvariantViolation {
                message: format!("job {} is not a cleaning job", asg.id),
            });
        };
        self.tools.get_mut(tool_id).unwrap().state = SharedToolState::CheckedOut {
            worker_id: asg.worker_id.clone(),
            assignment_id: asg.id,
        };
        self.workers.get_mut(&asg.worker_id).unwrap().carried_tool = Some(tool_id.clone());
        self.push_audit(
            AuditEventKind::ToolCheckedOut,
            asg.worker_id.as_str(),
            vec![tool_id.to_string(), dock_id.to_string()],
            &asg.id.to_string(),
            format!("{} 从 {} 借出清洁工具 {}", asg.worker_id, dock_id, tool_id),
        );
        Ok(())
    }

    pub(super) fn toil_start_cleaning(
        &mut self,
        asg: &Assignment,
        now: SimTime,
    ) -> Result<(), SimError> {
        let WorkRequestKind::CleanStation {
            ref station_id,
            ref tool_id,
        } = asg.kind
        else {
            return Err(SimError::InvariantViolation {
                message: format!("job {} is not a cleaning job", asg.id),
            });
        };
        let duration = self.stations[station_id].clean_ms;
        let token = asg
            .station_token
            .ok_or_else(|| SimError::InvariantViolation {
                message: format!("cleaning job {} missing station token", asg.id),
            })?;
        let id = self.id_counters.alloc_operation();
        self.reservations
            .transfer_owner(
                token,
                &ReservationOwner::Assignment { id: asg.id },
                ReservationOwner::Operation { id },
            )
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.assignments.get_mut(&asg.id).unwrap().station_token = None;
        let station = self.stations.get_mut(station_id).unwrap();
        station.flush_metrics(&self.reservations, now);
        station.cleanliness = StationCleanliness::CleaningInProgress {
            worker_id: asg.worker_id.clone(),
            tool_id: tool_id.clone(),
            operation_id: id,
        };
        self.begin_job_operation(
            Operation {
                id,
                kind: OperationKind::Cleaning,
                station_id: Some(station_id.clone()),
                worker_id: Some(asg.worker_id.clone()),
                assignment_id: Some(asg.id),
                order_id: None,
                sample_id: None,
                stage_index: None,
                tool_id: Some(tool_id.clone()),
                station_token: Some(token),
                generation: 1,
                total_duration_ms: duration,
                remaining_ms: duration,
                segment_started_at_ms: now,
                paused_by_fault: false,
                personal_activity: None,
            },
            now,
        )?;
        self.push_audit(
            AuditEventKind::CleaningStarted,
            asg.worker_id.as_str(),
            vec![id.to_string(), station_id.to_string(), tool_id.to_string()],
            &asg.id.to_string(),
            format!(
                "{} 使用 {} 开始清洁 {}（{}ms）",
                asg.worker_id, tool_id, station_id, duration
            ),
        );
        Ok(())
    }

    pub(super) fn complete_cleaning_operation(
        &mut self,
        op: &Operation,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let station_id = op.station_id.as_ref().unwrap();
        let tool_id = op.tool_id.as_ref().unwrap();
        let worker_id = op.worker_id.as_ref().unwrap();
        let assignment_id = op.assignment_id.unwrap();
        let token = op.station_token.unwrap();
        self.reservations
            .transfer_owner(
                token,
                &ReservationOwner::Operation { id: op.id },
                ReservationOwner::Assignment { id: assignment_id },
            )
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.assignments
            .get_mut(&assignment_id)
            .unwrap()
            .station_token = Some(token);
        let station = self.stations.get_mut(station_id).unwrap();
        station.flush_metrics(&self.reservations, now);
        station.cleanliness = StationCleanliness::WaitingToolReturn {
            worker_id: worker_id.clone(),
            tool_id: tool_id.clone(),
            assignment_id,
        };
        self.push_audit(
            AuditEventKind::OperationCompleted,
            worker_id.as_str(),
            vec![
                op.id.to_string(),
                station_id.to_string(),
                tool_id.to_string(),
            ],
            source_ref,
            format!(
                "{} 完成 {} 清洁操作，返回归还工具 {}",
                worker_id, station_id, tool_id
            ),
        );
        Ok(())
    }

    pub(super) fn toil_return_tool(
        &mut self,
        asg: &Assignment,
        dock_id: &StationId,
        now: SimTime,
    ) -> Result<(), SimError> {
        let WorkRequestKind::CleanStation {
            ref station_id,
            ref tool_id,
        } = asg.kind
        else {
            return Err(SimError::InvariantViolation {
                message: format!("job {} is not a cleaning job", asg.id),
            });
        };
        // Pausing new checkout must not prevent the physical return of a tool.
        self.tools.get_mut(tool_id).unwrap().state = SharedToolState::Docked {
            dock_id: dock_id.clone(),
        };
        self.workers.get_mut(&asg.worker_id).unwrap().carried_tool = None;
        let station = self.stations.get_mut(station_id).unwrap();
        station.flush_metrics(&self.reservations, now);
        station.cleanliness = StationCleanliness::Clean;
        self.push_audit(
            AuditEventKind::ToolReturned,
            asg.worker_id.as_str(),
            vec![tool_id.to_string(), dock_id.to_string()],
            &asg.id.to_string(),
            format!("{} 归还清洁工具 {} 至 {}", asg.worker_id, tool_id, dock_id),
        );
        self.push_audit(
            AuditEventKind::StationCleaned,
            station_id.as_str(),
            vec![station_id.to_string()],
            &asg.id.to_string(),
            format!("{} 清洁收尾完成，恢复可接新单", station_id),
        );
        self.refresh_rooms_if_active();
        Ok(())
    }
}
