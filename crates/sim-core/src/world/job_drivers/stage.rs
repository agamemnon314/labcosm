use super::*;

/// Room multipliers are explicit model parameters. Integer ceiling preserves
/// short stages and never rounds a positive duration down to zero.
pub(super) fn scaled_manual_ms(base_ms: u64, speed_permille: u32) -> Result<u64, SimError> {
    if base_ms == 0 || speed_permille == 0 {
        return Err(SimError::InvariantViolation {
            message: "manual duration and room speed must be positive".into(),
        });
    }
    let value = (u128::from(base_ms) * 1000).div_ceil(u128::from(speed_permille));
    let duration = u64::try_from(value).map_err(|_| SimError::InvariantViolation {
        message: "scaled manual duration overflow".into(),
    })?;
    SimTime::ZERO
        .checked_add_ms(duration)
        .map_err(|message| SimError::InvariantViolation { message })?;
    Ok(duration)
}

impl World {
    pub(super) fn toil_issue_materials(
        &mut self,
        asg: &Assignment,
        storage_id: &StationId,
    ) -> Result<(), SimError> {
        let owner = ReservationOwner::Assignment { id: asg.id };
        for (material_id, (token, quantity)) in &asg.material_tokens {
            self.materials
                .get_mut(material_id)
                .unwrap()
                .issue_reserved(*token, *quantity)
                .map_err(|message| SimError::InvariantViolation { message })?;
            // Issuance consumes the claim as well as the shelf allocation. Keeping
            // a record owned by an eventual dead job would violate ownership.
            self.reservations
                .release(*token, &owner, &mut self.materials)
                .map_err(|message| SimError::InvariantViolation { message })?;
            *self
                .assignments
                .get_mut(&asg.id)
                .unwrap()
                .carried_materials
                .entry(material_id.clone())
                .or_default() += quantity;
            self.push_audit(
                AuditEventKind::MaterialIssued,
                asg.worker_id.as_str(),
                vec![material_id.to_string(), storage_id.to_string()],
                &asg.id.to_string(),
                format!("{} 从库房领出 {} x{}", asg.worker_id, material_id, quantity),
            );
        }
        self.assignments
            .get_mut(&asg.id)
            .unwrap()
            .material_tokens
            .clear();
        Ok(())
    }

    pub(super) fn toil_pick_up_sample(
        &mut self,
        asg: &Assignment,
        source_station_id: &StationId,
        now: SimTime,
    ) -> Result<(), SimError> {
        let WorkRequestKind::AdvanceSampleStage { sample_id, .. } = asg.kind else {
            return Err(SimError::InvariantViolation {
                message: format!("non-stage job {} tried to pick up a sample", asg.id),
            });
        };
        let was_processing = self.stations[source_station_id].kind.is_processing();
        self.move_sample(
            sample_id,
            SampleLocation::Carried {
                worker_id: asg.worker_id.clone(),
            },
        )?;
        if let Some(token) = asg.sample_token {
            self.reservations
                .release(
                    token,
                    &ReservationOwner::Assignment { id: asg.id },
                    &mut self.materials,
                )
                .map_err(|message| SimError::InvariantViolation { message })?;
            self.assignments.get_mut(&asg.id).unwrap().sample_token = None;
        }
        self.push_audit(
            AuditEventKind::SamplePickedUp,
            asg.worker_id.as_str(),
            vec![sample_id.to_string(), source_station_id.to_string()],
            &asg.id.to_string(),
            format!(
                "{} 从 {} 取走样品 {}",
                asg.worker_id, source_station_id, sample_id
            ),
        );
        if was_processing {
            let station = self.stations.get_mut(source_station_id).unwrap();
            station.flush_metrics(&self.reservations, now);
            if let Some(token) = self
                .reservations
                .station_tokens
                .get(source_station_id)
                .copied()
            {
                self.reservations
                    .release(
                        token,
                        &ReservationOwner::OutputSample { id: sample_id },
                        &mut self.materials,
                    )
                    .map_err(|message| SimError::InvariantViolation { message })?;
            }
            let station = self.stations.get_mut(source_station_id).unwrap();
            station.slot = ProcessSlot::Empty;
            station.cleanliness = StationCleanliness::Dirty { since_ms: now };
            station.cleaning_cycle = station.cleaning_cycle.checked_add(1).ok_or_else(|| {
                SimError::InvariantViolation {
                    message: "cleaning generation overflow".into(),
                }
            })?;
            self.push_audit(
                AuditEventKind::StationDirty,
                source_station_id.as_str(),
                vec![source_station_id.to_string(), sample_id.to_string()],
                &asg.id.to_string(),
                format!(
                    "样品 {} 已取走，{} 进入待清洁状态",
                    sample_id, source_station_id
                ),
            );
            self.refresh_rooms_if_active();
            self.schedule_dispatch(now);
        }
        Ok(())
    }

    pub(super) fn toil_start_manual(
        &mut self,
        asg: &Assignment,
        now: SimTime,
    ) -> Result<(), SimError> {
        let WorkRequestKind::AdvanceSampleStage {
            order_id,
            sample_id,
            stage_index,
            ref target_station_id,
            ..
        } = asg.kind
        else {
            return Err(SimError::InvariantViolation {
                message: format!("non-stage job {} tried to start manual work", asg.id),
            });
        };
        let stage_def = self
            .scenario
            .recipes
            .iter()
            .find(|r| r.id == self.orders[&order_id].recipe_id)
            .unwrap()
            .stages[stage_index]
            .clone();
        let manual_ms = if self
            .scenario
            .day_cycle
            .as_ref()
            .is_some_and(|dc| dc.apply_room_speed_effects)
        {
            let speed =
                rooms::room_for_station(self.active_map(), &self.stations[target_station_id])
                    .and_then(|r| r.work_speed_permille)
                    .unwrap_or(1000);
            scaled_manual_ms(stage_def.manual_ms, speed)?
        } else {
            stage_def.manual_ms
        };
        // Check the deadline before consuming inventory or transferring claims.
        now.checked_add_ms(manual_ms)
            .map_err(|message| SimError::InvariantViolation { message })?;
        let station_token = asg
            .station_token
            .ok_or_else(|| SimError::InvariantViolation {
                message: format!("job {} missing station token", asg.id),
            })?;
        let operation_id = self.id_counters.alloc_operation();
        self.reservations
            .transfer_owner(
                station_token,
                &ReservationOwner::Assignment { id: asg.id },
                ReservationOwner::Operation { id: operation_id },
            )
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.assignments.get_mut(&asg.id).unwrap().station_token = None;
        for (material_id, quantity) in
            std::mem::take(&mut self.assignments.get_mut(&asg.id).unwrap().carried_materials)
        {
            self.materials
                .get_mut(&material_id)
                .unwrap()
                .consume_issued(quantity)
                .map_err(|message| SimError::InvariantViolation { message })?;
            self.push_audit(
                AuditEventKind::MaterialConsumed,
                asg.worker_id.as_str(),
                vec![material_id.to_string(), target_station_id.to_string()],
                &asg.id.to_string(),
                format!(
                    "{} 在 {} 消耗 {} x{}",
                    asg.worker_id, target_station_id, material_id, quantity
                ),
            );
        }
        self.move_sample(
            sample_id,
            SampleLocation::OnStation {
                station_id: target_station_id.clone(),
            },
        )?;
        self.push_audit(
            AuditEventKind::SamplePlaced,
            asg.worker_id.as_str(),
            vec![sample_id.to_string(), target_station_id.to_string()],
            &asg.id.to_string(),
            format!(
                "{} 将样品 {} 放到 {}",
                asg.worker_id, sample_id, target_station_id
            ),
        );
        let station = self.stations.get_mut(target_station_id).unwrap();
        station.flush_metrics(&self.reservations, now);
        station.slot = ProcessSlot::ManualLoading {
            sample_id,
            worker_id: asg.worker_id.clone(),
            operation_id,
        };
        self.begin_job_operation(
            Operation {
                id: operation_id,
                kind: OperationKind::ManualStage,
                station_id: Some(target_station_id.clone()),
                worker_id: Some(asg.worker_id.clone()),
                assignment_id: Some(asg.id),
                order_id: Some(order_id),
                sample_id: Some(sample_id),
                stage_index: Some(stage_index),
                tool_id: None,
                station_token: Some(station_token),
                generation: 1,
                total_duration_ms: manual_ms,
                remaining_ms: manual_ms,
                segment_started_at_ms: now,
                paused_by_fault: false,
                personal_activity: None,
            },
            now,
        )?;
        self.push_audit(
            AuditEventKind::OperationStarted,
            asg.worker_id.as_str(),
            vec![
                operation_id.to_string(),
                target_station_id.to_string(),
                sample_id.to_string(),
            ],
            &asg.id.to_string(),
            format!(
                "{} 在 {} 开始人工上机（{}ms）",
                asg.worker_id, target_station_id, manual_ms
            ),
        );
        Ok(())
    }

    pub(super) fn complete_manual_operation(
        &mut self,
        op: &Operation,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let order_id = op.order_id.unwrap();
        let sample_id = op.sample_id.unwrap();
        let station_id = op.station_id.as_ref().unwrap();
        let station_token = op.station_token.unwrap();
        let worker_id = op.worker_id.as_ref().unwrap();
        let stage = self
            .scenario
            .recipes
            .iter()
            .find(|r| r.id == self.orders[&order_id].recipe_id)
            .unwrap()
            .stages[op.stage_index.unwrap()]
        .clone();
        self.push_audit(
            AuditEventKind::OperationCompleted,
            worker_id.as_str(),
            vec![
                op.id.to_string(),
                station_id.to_string(),
                sample_id.to_string(),
            ],
            source_ref,
            format!(
                "{} 在 {} 完成工序「{}」人工操作",
                worker_id, station_id, stage.name_zh
            ),
        );
        if stage.station_kind == StationKind::Archive {
            self.move_sample(
                sample_id,
                SampleLocation::Archived {
                    station_id: station_id.clone(),
                },
            )?;
            self.stations.get_mut(station_id).unwrap().slot = ProcessSlot::Empty;
            self.reservations
                .release(
                    station_token,
                    &ReservationOwner::Operation { id: op.id },
                    &mut self.materials,
                )
                .map_err(|message| SimError::InvariantViolation { message })?;
            let order = self.orders.get_mut(&order_id).unwrap();
            order.status = OrderStatus::Completed {
                completed_at_ms: now,
            };
            let code = order.order_code.clone();
            self.push_audit(
                AuditEventKind::OrderCompleted,
                "order",
                vec![order_id.to_string(), sample_id.to_string()],
                source_ref,
                format!("实验订单 {code} ({order_id}) 已归档完成"),
            );
        } else if let Some(duration) = stage.auto_ms {
            let id = self.id_counters.alloc_operation();
            self.reservations
                .transfer_owner(
                    station_token,
                    &ReservationOwner::Operation { id: op.id },
                    ReservationOwner::Operation { id },
                )
                .map_err(|message| SimError::InvariantViolation { message })?;
            self.stations.get_mut(station_id).unwrap().slot = ProcessSlot::AutoRunning {
                sample_id,
                operation_id: id,
            };
            self.begin_job_operation(
                Operation {
                    id,
                    kind: OperationKind::AutoStage,
                    station_id: Some(station_id.clone()),
                    worker_id: None,
                    assignment_id: None,
                    order_id: Some(order_id),
                    sample_id: Some(sample_id),
                    stage_index: op.stage_index,
                    tool_id: None,
                    station_token: Some(station_token),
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
                AuditEventKind::OperationStarted,
                station_id.as_str(),
                vec![id.to_string(), sample_id.to_string()],
                source_ref,
                format!(
                    "{} 开始无人值守运行「{}」（{}ms，人员已释放）",
                    station_id, stage.name_zh, duration
                ),
            );
        } else {
            self.finish_stage_to_output(
                op.id,
                station_token,
                station_id,
                order_id,
                sample_id,
                now,
            )?;
        }
        Ok(())
    }

    pub(super) fn complete_auto_operation(
        &mut self,
        op: &Operation,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let station_id = op.station_id.as_ref().unwrap();
        let sample_id = op.sample_id.unwrap();
        self.push_audit(
            AuditEventKind::OperationCompleted,
            station_id.as_str(),
            vec![
                op.id.to_string(),
                station_id.to_string(),
                sample_id.to_string(),
            ],
            source_ref,
            format!("{} 完成无人值守自动运行", station_id),
        );
        self.finish_stage_to_output(
            op.id,
            op.station_token.unwrap(),
            station_id,
            op.order_id.unwrap(),
            sample_id,
            now,
        )
    }

    fn finish_stage_to_output(
        &mut self,
        operation_id: OperationId,
        token: ReservationTokenId,
        station_id: &StationId,
        order_id: OrderId,
        sample_id: SampleId,
        now: SimTime,
    ) -> Result<(), SimError> {
        self.reservations
            .transfer_owner(
                token,
                &ReservationOwner::Operation { id: operation_id },
                ReservationOwner::OutputSample { id: sample_id },
            )
            .map_err(|message| SimError::InvariantViolation { message })?;
        self.stations.get_mut(station_id).unwrap().slot = ProcessSlot::OutputReady {
            sample_id,
            ready_since_ms: now,
        };
        self.orders.get_mut(&order_id).unwrap().current_stage_index += 1;
        self.samples
            .get_mut(&sample_id)
            .unwrap()
            .current_stage_index += 1;
        Ok(())
    }
}
