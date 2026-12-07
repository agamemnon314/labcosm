use super::*;

fn invariant(message: impl Into<String>) -> SimError {
    SimError::InvariantViolation {
        message: message.into(),
    }
}

impl World {
    fn require_reservation(
        &self,
        token: ReservationTokenId,
        owner: &ReservationOwner,
        target: ReservationTarget,
    ) -> Result<(), SimError> {
        let record = self
            .reservations
            .records
            .get(&token)
            .ok_or_else(|| invariant(format!("missing reservation {token}")))?;
        if &record.owner != owner || record.target != target {
            return Err(invariant(format!(
                "reservation {token} has wrong owner or target"
            )));
        }
        Ok(())
    }

    /// Validate both directions of every live ownership edge. Historical audit
    /// records are separate from this live index; dead jobs cannot retain claims.
    pub(in crate::world) fn validate_job_runtime(&self) -> Result<(), SimError> {
        let mut referenced_tokens = BTreeSet::new();
        let mut carried_materials: BTreeMap<MaterialId, u64> = BTreeMap::new();
        let mut occupants: BTreeMap<StationId, BTreeSet<WorkerId>> = BTreeMap::new();
        for (id, asg) in &self.assignments {
            if *id != asg.id
                || self
                    .workers
                    .get(&asg.worker_id)
                    .is_none_or(|w| w.assignment_id != Some(*id))
            {
                return Err(invariant(format!("job {id} and worker ownership disagree")));
            }
            if self
                .work_requests
                .get(&asg.work_request_id)
                .is_none_or(|r| r.kind != asg.kind)
            {
                return Err(invariant(format!("job {id} missing its work request")));
            }
            if asg.driver.current().is_none() || asg.driver.toils.len() > MAX_SYNC_CHAIN_STEPS {
                return Err(invariant(format!(
                    "job {id} has invalid driver cursor/program"
                )));
            }
            let owner = ReservationOwner::Assignment { id: *id };
            self.require_reservation(
                asg.worker_token,
                &owner,
                ReservationTarget::Worker {
                    worker_id: asg.worker_id.clone(),
                },
            )?;
            referenced_tokens.insert(asg.worker_token);
            if let Some(token) = asg.sample_token {
                let WorkRequestKind::AdvanceSampleStage { sample_id, .. } = asg.kind else {
                    return Err(invariant(format!("non-stage job {id} owns sample")));
                };
                self.require_reservation(
                    token,
                    &owner,
                    ReservationTarget::SamplePickup { sample_id },
                )?;
                referenced_tokens.insert(token);
            }
            if let Some(token) = asg.station_token {
                let target = match &asg.kind {
                    WorkRequestKind::AdvanceSampleStage {
                        target_station_id, ..
                    } => ReservationTarget::StationCapacity {
                        station_id: target_station_id.clone(),
                    },
                    WorkRequestKind::CleanStation { station_id, .. } => {
                        ReservationTarget::StationClean {
                            station_id: station_id.clone(),
                        }
                    }
                    _ => {
                        return Err(invariant(format!(
                            "personal job {id} owns exclusive processing station"
                        )));
                    }
                };
                self.require_reservation(token, &owner, target)?;
                referenced_tokens.insert(token);
            }
            if let Some(token) = asg.tool_token {
                let WorkRequestKind::CleanStation { ref tool_id, .. } = asg.kind else {
                    return Err(invariant(format!("non-cleaning job {id} owns a tool")));
                };
                self.require_reservation(
                    token,
                    &owner,
                    ReservationTarget::SharedTool {
                        tool_id: tool_id.clone(),
                    },
                )?;
                referenced_tokens.insert(token);
            }
            if let Some(token) = asg.facility_token {
                let WorkRequestKind::Personal {
                    target_station_id: Some(ref station_id),
                    ..
                } = asg.kind
                else {
                    return Err(invariant(format!("job {id} owns unrelated facility")));
                };
                self.require_reservation(
                    token,
                    &owner,
                    ReservationTarget::FacilitySlot {
                        station_id: station_id.clone(),
                    },
                )?;
                referenced_tokens.insert(token);
            }
            for (material_id, (token, quantity)) in &asg.material_tokens {
                self.require_reservation(
                    *token,
                    &owner,
                    ReservationTarget::MaterialShelf {
                        material_id: material_id.clone(),
                        qty: *quantity,
                    },
                )?;
                if self
                    .materials
                    .get(material_id)
                    .and_then(|m| m.reserved_on_shelf.get(token))
                    != Some(quantity)
                {
                    return Err(invariant(format!(
                        "job {id} shelf claim disagrees with ledger"
                    )));
                }
                referenced_tokens.insert(*token);
            }
            for (material_id, quantity) in &asg.carried_materials {
                let total = carried_materials.entry(material_id.clone()).or_default();
                *total = total
                    .checked_add(*quantity)
                    .ok_or_else(|| invariant("carried material count overflow"))?;
            }
            if let Some(op_id) = asg.driver.waiting_operation {
                let op = self.operations.get(&op_id).ok_or_else(|| {
                    invariant(format!("job {id} waiting on missing operation {op_id}"))
                })?;
                if op.assignment_id != Some(*id) || op.worker_id.as_ref() != Some(&asg.worker_id) {
                    return Err(invariant(format!(
                        "job {id} and operation {op_id} disagree"
                    )));
                }
                let compatible = matches!(
                    (asg.driver.current(), op.kind),
                    (Some(Toil::ManualStage), OperationKind::ManualStage)
                        | (Some(Toil::CleanStation), OperationKind::Cleaning)
                        | (Some(Toil::UseFacility { .. }), OperationKind::Personal)
                );
                if !compatible {
                    return Err(invariant(format!(
                        "job {id} waiting operation does not match its toil"
                    )));
                }
            }
            self.validate_driver_targets(asg)?;
            self.validate_job_contract(asg)?;
        }
        for (id, op) in &self.operations {
            if *id != op.id || op.generation == 0 || op.segment_started_at_ms > self.now_ms {
                return Err(invariant(format!(
                    "operation {id} has invalid identity/time"
                )));
            }
            if let Some(asg_id) = op.assignment_id {
                if self
                    .assignments
                    .get(&asg_id)
                    .is_none_or(|a| a.driver.waiting_operation != Some(*id))
                {
                    return Err(invariant(format!("operation {id} has no waiting job")));
                }
            } else if op.kind != OperationKind::AutoStage {
                return Err(invariant(format!("staffed operation {id} has no job")));
            }
            if let Some(token) = op.station_token {
                let station_id = op.station_id.clone().ok_or_else(|| {
                    invariant(format!("operation {id} station claim without station"))
                })?;
                let target = if op.kind == OperationKind::Cleaning {
                    ReservationTarget::StationClean { station_id }
                } else {
                    ReservationTarget::StationCapacity { station_id }
                };
                self.require_reservation(token, &ReservationOwner::Operation { id: *id }, target)?;
                referenced_tokens.insert(token);
            } else if op.kind != OperationKind::Personal {
                return Err(invariant(format!(
                    "operation {id} missing station ownership"
                )));
            }
            if op.kind == OperationKind::Personal {
                let worker_id = op
                    .worker_id
                    .as_ref()
                    .ok_or_else(|| invariant(format!("personal operation {id} missing worker")))?;
                if let Some(station_id) = &op.station_id {
                    let asg = &self.assignments[&op.assignment_id.unwrap()];
                    if asg.facility_token.is_none() {
                        return Err(invariant(format!(
                            "facility user {worker_id} has no capacity claim"
                        )));
                    }
                    occupants
                        .entry(station_id.clone())
                        .or_default()
                        .insert(worker_id.clone());
                }
            } else {
                let station = op
                    .station_id
                    .as_ref()
                    .and_then(|sid| self.stations.get(sid))
                    .ok_or_else(|| invariant(format!("operation {id} missing station")))?;
                if station.current_operation_id() != Some(*id)
                    || op.paused_by_fault != station.fault.is_some()
                {
                    return Err(invariant(format!("operation {id} and station disagree")));
                }
            }
        }
        for station in self.stations.values() {
            if station.facility_occupants != occupants.remove(&station.id).unwrap_or_default() {
                return Err(invariant(format!(
                    "facility {} occupants disagree with active jobs",
                    station.id
                )));
            }
            if self
                .reservations
                .facility_tokens
                .get(&station.id)
                .map_or(0, BTreeSet::len)
                > station.facility_capacity.unwrap_or(4) as usize
            {
                return Err(invariant(format!(
                    "facility {} exceeds claimed capacity",
                    station.id
                )));
            }
            if let ProcessSlot::OutputReady { sample_id, .. } = station.slot {
                let token = self
                    .reservations
                    .station_tokens
                    .get(&station.id)
                    .ok_or_else(|| {
                        invariant(format!("output at {} has no capacity owner", station.id))
                    })?;
                self.require_reservation(
                    *token,
                    &ReservationOwner::OutputSample { id: sample_id },
                    ReservationTarget::StationCapacity {
                        station_id: station.id.clone(),
                    },
                )?;
                referenced_tokens.insert(*token);
            }
        }
        if !occupants.is_empty() {
            return Err(invariant("personal operation points to missing facility"));
        }
        if referenced_tokens.len() != self.reservations.records.len() {
            return Err(invariant(
                "orphan reservation: a record is not owned by any live job, operation or output",
            ));
        }
        for (id, material) in &self.materials {
            if material.issued_unconsumed != carried_materials.remove(id).unwrap_or(0) {
                return Err(invariant(format!(
                    "material {id} issued count disagrees with carried inventory"
                )));
            }
            for (token, quantity) in &material.reserved_on_shelf {
                if self.reservations.records.get(token).is_none_or(|r| {
                    r.target
                        != (ReservationTarget::MaterialShelf {
                            material_id: id.clone(),
                            qty: *quantity,
                        })
                }) {
                    return Err(invariant(format!(
                        "material {id} ledger has orphan shelf token {token}"
                    )));
                }
            }
        }
        if !carried_materials.is_empty() {
            return Err(invariant("job carries unknown material"));
        }
        for worker in self.workers.values() {
            if let Some(id) = worker.assignment_id {
                if self
                    .assignments
                    .get(&id)
                    .is_none_or(|a| a.worker_id != worker.id)
                {
                    return Err(invariant(format!(
                        "worker {} refers to missing/mismatched job {id}",
                        worker.id
                    )));
                }
                if let Some(motion) = &worker.motion
                    && !matches!(self.assignments[&id].driver.current(), Some(Toil::Move { goal, .. }) if motion.path.last() == Some(goal))
                {
                    return Err(invariant(format!(
                        "worker {} motion disagrees with current toil",
                        worker.id
                    )));
                }
            } else if worker.motion.is_some()
                || worker.carried_sample.is_some()
                || worker.carried_tool.is_some()
            {
                return Err(invariant(format!(
                    "worker {} has physical work state without a job",
                    worker.id
                )));
            }
        }
        Ok(())
    }

    fn validate_driver_targets(&self, asg: &Assignment) -> Result<(), SimError> {
        // Check future actions only: a completed source may legitimately have been
        // demolished once its sample was picked up.
        for toil in &asg.driver.toils[asg.driver.cursor..] {
            let compatible = match (&asg.kind, toil) {
                (
                    WorkRequestKind::AdvanceSampleStage { .. },
                    Toil::IssueMaterials { .. } | Toil::PickUpSample { .. } | Toil::ManualStage,
                ) => true,
                (
                    WorkRequestKind::CleanStation { .. },
                    Toil::TakeTool { .. } | Toil::CleanStation | Toil::ReturnTool { .. },
                ) => true,
                (
                    WorkRequestKind::Personal {
                        activity,
                        target_station_id,
                    },
                    Toil::UseFacility {
                        station_id,
                        activity: other,
                    },
                ) => activity == other && target_station_id == station_id,
                (
                    WorkRequestKind::Personal {
                        activity: PersonalActivityKind::PunchOut,
                        ..
                    },
                    Toil::ExitCampus { .. },
                ) => true,
                (_, Toil::Move { .. }) => true,
                (
                    WorkRequestKind::AdvanceSampleStage {
                        target_station_id, ..
                    },
                    Toil::WaitForStation {
                        station_id,
                        work: crate::jobs::StationWork::Setup,
                    },
                ) => target_station_id == station_id,
                (
                    WorkRequestKind::CleanStation { station_id, .. },
                    Toil::WaitForStation {
                        station_id: other,
                        work: crate::jobs::StationWork::Cleaning,
                    },
                ) => station_id == other,
                _ => false,
            };
            if !compatible {
                return Err(invariant(format!("job {} has incompatible toil", asg.id)));
            }
            let station_id = match toil {
                Toil::IssueMaterials { storage_id } => Some(storage_id),
                Toil::PickUpSample { source_station_id } => Some(source_station_id),
                Toil::WaitForStation { station_id, .. } => Some(station_id),
                Toil::TakeTool { dock_id } | Toil::ReturnTool { dock_id } => Some(dock_id),
                Toil::UseFacility { station_id, .. } => station_id.as_ref(),
                Toil::ExitCampus { gate_id } => Some(gate_id),
                _ => None,
            };
            if station_id.is_some_and(|id| !self.stations.contains_key(id)) {
                return Err(invariant(format!(
                    "job {} future toil targets a missing station",
                    asg.id
                )));
            }
        }
        Ok(())
    }
    fn validate_job_contract(&self, asg: &Assignment) -> Result<(), SimError> {
        use crate::jobs::{MovePurpose, StationWork};
        let fail = || {
            invariant(format!(
                "job {} program or physical commitment is inconsistent",
                asg.id
            ))
        };
        let worker = &self.workers[&asg.worker_id];
        match &asg.kind {
            WorkRequestKind::AdvanceSampleStage {
                order_id,
                sample_id,
                stage_index,
                target_station_id,
                ..
            } => {
                let (storage, offset, remaining) = match asg.driver.toils.as_slice() {
                    [
                        Toil::Move {
                            purpose: MovePurpose::Storage { station_id },
                            ..
                        },
                        Toil::IssueMaterials { storage_id },
                        tail @ ..,
                    ] if station_id == storage_id => (Some(station_id), 2, tail),
                    all => (None, 0, all),
                };
                let [
                    Toil::Move {
                        purpose: MovePurpose::Sample { station_id: source },
                        ..
                    },
                    Toil::PickUpSample { source_station_id },
                    Toil::Move {
                        goal,
                        purpose: MovePurpose::Stage,
                    },
                    Toil::WaitForStation {
                        station_id: target,
                        work: StationWork::Setup,
                    },
                    Toil::ManualStage,
                ] = remaining
                else {
                    return Err(fail());
                };
                if source != source_station_id
                    || target != target_station_id
                    || self
                        .stations
                        .get(target)
                        .is_none_or(|s| s.entry_pos != *goal)
                    || asg.tool_token.is_some()
                    || asg.facility_token.is_some()
                {
                    return Err(fail());
                }
                let before_pickup = asg.driver.cursor <= offset + 1;
                let operating = asg.driver.waiting_operation.is_some();
                if asg.sample_token.is_some() != before_pickup
                    || asg.station_token.is_some() == operating
                {
                    return Err(fail());
                }
                if (!before_pickup && !operating && worker.carried_sample != Some(*sample_id))
                    || ((before_pickup || operating) && worker.carried_sample.is_some())
                {
                    return Err(fail());
                }
                let order = self.orders.get(order_id).ok_or_else(fail)?;
                let stage = self
                    .scenario
                    .recipes
                    .iter()
                    .find(|r| r.id == order.recipe_id)
                    .and_then(|r| r.stages.get(*stage_index))
                    .ok_or_else(fail)?;
                if storage.is_some() == stage.consumables.is_empty() {
                    return Err(fail());
                }
                let before_issue = storage.is_some() && asg.driver.cursor <= 1;
                if before_issue {
                    let reserved: BTreeMap<_, _> = asg
                        .material_tokens
                        .iter()
                        .map(|(id, (_, qty))| (id.clone(), *qty))
                        .collect();
                    if reserved != stage.consumables || !asg.carried_materials.is_empty() {
                        return Err(fail());
                    }
                } else {
                    if !asg.material_tokens.is_empty() {
                        return Err(fail());
                    }
                    let expected = if operating {
                        BTreeMap::new()
                    } else {
                        stage.consumables.clone()
                    };
                    if asg.carried_materials != expected {
                        return Err(fail());
                    }
                }
            }
            WorkRequestKind::CleanStation {
                station_id,
                tool_id,
            } => {
                let [
                    Toil::Move {
                        purpose: MovePurpose::ToolCheckout { dock_id: dock },
                        goal: pickup_goal,
                    },
                    Toil::TakeTool { dock_id: checkout },
                    Toil::Move {
                        goal: dirty_goal,
                        purpose: MovePurpose::Cleaning,
                    },
                    Toil::WaitForStation {
                        station_id: target,
                        work: StationWork::Cleaning,
                    },
                    Toil::CleanStation,
                    Toil::Move {
                        goal: return_goal,
                        purpose:
                            MovePurpose::ToolReturn {
                                dock_id: return_dock,
                            },
                    },
                    Toil::ReturnTool { dock_id: dropoff },
                ] = asg.driver.toils.as_slice()
                else {
                    return Err(fail());
                };
                let tool = self.tools.get(tool_id).ok_or_else(fail)?;
                if dock != checkout
                    || dock != return_dock
                    || dock != dropoff
                    || dock != &tool.dock_station_id
                    || target != station_id
                    || pickup_goal != return_goal
                    || self
                        .stations
                        .get(dock)
                        .is_none_or(|s| s.entry_pos != *pickup_goal)
                    || self
                        .stations
                        .get(station_id)
                        .is_none_or(|s| s.entry_pos != *dirty_goal)
                    || asg.tool_token.is_none()
                    || asg.sample_token.is_some()
                    || asg.facility_token.is_some()
                    || !asg.material_tokens.is_empty()
                    || !asg.carried_materials.is_empty()
                    || asg.station_token.is_some() == asg.driver.waiting_operation.is_some()
                {
                    return Err(fail());
                }
                if (asg.driver.cursor > 1 && worker.carried_tool.as_ref() != Some(tool_id))
                    || (asg.driver.cursor <= 1 && worker.carried_tool.is_some())
                {
                    return Err(fail());
                }
            }
            WorkRequestKind::Personal {
                activity,
                target_station_id,
            } => {
                let [
                    Toil::Move {
                        purpose: MovePurpose::Personal { station_id },
                        goal,
                    },
                    Toil::UseFacility {
                        activity: requested,
                        station_id: facility,
                    },
                    tail @ ..,
                ] = asg.driver.toils.as_slice()
                else {
                    return Err(fail());
                };
                if station_id != target_station_id
                    || facility != target_station_id
                    || requested != activity
                    || asg.station_token.is_some()
                    || asg.tool_token.is_some()
                    || asg.sample_token.is_some()
                    || !asg.material_tokens.is_empty()
                    || !asg.carried_materials.is_empty()
                {
                    return Err(fail());
                }
                if !tail.is_empty()
                    && !matches!(tail, [Toil::Move { purpose: MovePurpose::Exit { gate_id }, .. }, Toil::ExitCampus { gate_id: exit }]
                    if activity == &PersonalActivityKind::PunchOut && gate_id == exit)
                {
                    return Err(fail());
                }
                let should_have_claim = target_station_id.is_some() && asg.driver.cursor <= 1;
                if asg.facility_token.is_some() != should_have_claim {
                    return Err(fail());
                }
                if asg.driver.cursor <= 1 {
                    if let Some(station_id) = target_station_id {
                        if self.stations.get(station_id).is_none_or(|s| {
                            s.entry_pos != *goal || Some(s.kind) != activity.required_facility()
                        }) {
                            return Err(fail());
                        }
                    } else if activity.required_facility().is_some() {
                        return Err(fail());
                    }
                }
            }
        }
        Ok(())
    }
}
