use super::*;

struct PersonalDestination {
    station_id: Option<StationId>,
    goal: GridPos,
    exit: Option<(StationId, GridPos)>,
}

impl World {
    fn personal_destination(
        &self,
        worker_id: &WorkerId,
        activity: PersonalActivityKind,
        project_interruption: bool,
    ) -> Option<PersonalDestination> {
        let worker = self.workers.get(worker_id)?;
        let Some(kind) = activity.required_facility() else {
            let candidates = [
                GridPos::new(worker.pos.x.saturating_add(1), worker.pos.y),
                GridPos::new(worker.pos.x.saturating_sub(1), worker.pos.y),
                GridPos::new(worker.pos.x, worker.pos.y.saturating_add(1)),
                GridPos::new(worker.pos.x, worker.pos.y.saturating_sub(1)),
            ];
            let goal = candidates
                .into_iter()
                .find(|p| self.grid.is_walkable(*p))
                .unwrap_or(worker.pos);
            return Some(PersonalDestination {
                station_id: None,
                goal,
                exit: None,
            });
        };
        let mut candidates = Vec::new();
        for station in self.stations.values().filter(|s| {
            s.kind == kind && s.availability == StationAvailability::Active && s.fault.is_none()
        }) {
            let tokens = self.reservations.facility_tokens.get(&station.id);
            let mut claims = tokens.map_or(0, BTreeSet::len);
            // A feasibility query for switching jobs can reuse this worker's
            // place only if its current job can actually be interrupted.
            if project_interruption && self.job_is_safely_interruptible(worker_id) {
                let own_token = worker
                    .assignment_id
                    .and_then(|id| self.assignments.get(&id))
                    .and_then(|asg| asg.facility_token);
                if own_token.is_some_and(|token| tokens.is_some_and(|set| set.contains(&token))) {
                    claims = claims.saturating_sub(1);
                }
            }
            if claims >= station.facility_capacity.unwrap_or(4) as usize {
                continue;
            }
            let Some(distance) = self.grid.tile_distance(worker.pos, station.entry_pos) else {
                continue;
            };
            let mut exit = None;
            if activity == PersonalActivityKind::PunchOut {
                let gates: Vec<_> = self
                    .stations
                    .values()
                    .filter(|s| s.kind == StationKind::CampusGate)
                    .collect();
                if !gates.is_empty() {
                    let Some((_, _, gate)) = gates
                        .into_iter()
                        .filter_map(|gate| {
                            self.grid
                                .tile_distance(station.entry_pos, gate.entry_pos)
                                .map(|d| (d, gate.id.clone(), gate))
                        })
                        .min_by_key(|(d, id, _)| (*d, id.clone()))
                    else {
                        continue;
                    };
                    exit = Some((gate.id.clone(), gate.entry_pos));
                }
            }
            candidates.push((
                distance,
                station.id.clone(),
                PersonalDestination {
                    station_id: Some(station.id.clone()),
                    goal: station.entry_pos,
                    exit,
                },
            ));
        }
        candidates
            .into_iter()
            .min_by_key(|(distance, id, _)| (*distance, id.clone()))
            .map(|(_, _, destination)| destination)
    }

    /// Shared feasibility check for a ThinkTree leaf. It can be called while a
    /// safely interruptible job is active; the actual claim rechecks worker use.
    pub(in crate::world) fn can_start_personal_option(
        &self,
        worker_id: &WorkerId,
        activity: PersonalActivityKind,
    ) -> bool {
        self.personal_destination(worker_id, activity, true)
            .is_some()
    }

    pub(in crate::world) fn try_start_personal_option(
        &mut self,
        worker_id: &WorkerId,
        activity: PersonalActivityKind,
        now: SimTime,
        source_ref: &str,
    ) -> Result<bool, SimError> {
        let Some(target) = self.personal_destination(worker_id, activity, false) else {
            return Ok(false);
        };
        let mut next_ids = self.id_counters.clone();
        let id = next_ids.alloc_assignment();
        let request_id = next_ids.alloc_work_request();
        let mut resources = vec![ResourceRequest::Worker(worker_id.clone())];
        if let Some(station_id) = &target.station_id {
            resources.push(ResourceRequest::FacilitySlot(station_id.clone()));
        }
        let tokens = match try_reserve_all(
            ReservationOwner::Assignment { id },
            &resources,
            now,
            &mut next_ids,
            &mut self.reservations,
            &self.workers,
            &self.samples,
            &self.stations,
            &mut self.materials,
            &self.tools,
        ) {
            Ok(tokens) => tokens,
            Err(_) => return Ok(false),
        };
        self.flush_all_colony_needs(now);
        self.workers.get_mut(worker_id).unwrap().flush_metrics(
            &self.assignments,
            &self.operations,
            now,
        );
        self.id_counters = next_ids;
        let kind = WorkRequestKind::Personal {
            activity,
            target_station_id: target.station_id.clone(),
        };
        self.work_requests.insert(
            request_id,
            WorkRequest {
                id: request_id,
                kind: kind.clone(),
                created_at_ms: now,
            },
        );
        self.assignments.insert(
            id,
            Assignment {
                id,
                work_request_id: request_id,
                worker_id: worker_id.clone(),
                kind,
                driver: JobDriver::personal(activity, target.station_id, target.goal, target.exit),
                started_at_ms: now,
                worker_token: tokens[0],
                sample_token: None,
                material_tokens: BTreeMap::new(),
                station_token: None,
                tool_token: None,
                facility_token: tokens.get(1).copied(),
                carried_materials: BTreeMap::new(),
            },
        );
        let worker = self.workers.get_mut(worker_id).unwrap();
        worker.assignment_id = Some(id);
        if let Some(colony) = worker.colony.as_mut() {
            match activity {
                PersonalActivityKind::PunchIn => colony.attendance = AttendanceState::PunchingIn,
                PersonalActivityKind::PunchOut => colony.attendance = AttendanceState::PunchingOut,
                _ => {}
            }
        }
        self.push_audit(
            AuditEventKind::WorkerPersonalActivity,
            worker_id.as_str(),
            vec![worker_id.to_string()],
            source_ref,
            format!("{worker_id} 前往执行「{}」", activity.label_zh()),
        );
        self.advance_assignment_sync(id, now)?;
        Ok(true)
    }

    pub(super) fn toil_start_personal(
        &mut self,
        asg: &Assignment,
        station_id: Option<StationId>,
        activity: PersonalActivityKind,
        now: SimTime,
    ) -> Result<(), SimError> {
        if let Some(sid) = &station_id {
            let token = asg
                .facility_token
                .ok_or_else(|| SimError::InvariantViolation {
                    message: format!("personal job {} has no facility claim", asg.id),
                })?;
            if !self
                .reservations
                .facility_tokens
                .get(sid)
                .is_some_and(|tokens| tokens.contains(&token))
            {
                return Err(SimError::InvariantViolation {
                    message: format!("personal job {} lost its facility claim", asg.id),
                });
            }
            self.stations
                .get_mut(sid)
                .unwrap()
                .facility_occupants
                .insert(asg.worker_id.clone());
        }
        let duration = self.scenario.activity_tuning.duration(activity);
        let id = self.id_counters.alloc_operation();
        self.begin_job_operation(
            Operation {
                id,
                kind: OperationKind::Personal,
                station_id,
                worker_id: Some(asg.worker_id.clone()),
                assignment_id: Some(asg.id),
                order_id: None,
                sample_id: None,
                stage_index: None,
                tool_id: None,
                station_token: None,
                generation: 1,
                total_duration_ms: duration,
                remaining_ms: duration,
                segment_started_at_ms: now,
                paused_by_fault: false,
                personal_activity: Some(activity),
            },
            now,
        )?;
        if activity.is_slack()
            && let Some(colony) = self
                .workers
                .get_mut(&asg.worker_id)
                .and_then(|w| w.colony.as_mut())
        {
            colony.slack_count += 1;
        }
        self.push_audit(
            AuditEventKind::WorkerPersonalActivity,
            asg.worker_id.as_str(),
            vec![asg.worker_id.to_string()],
            &asg.id.to_string(),
            format!(
                "{} 开始{}（持续 {}ms）",
                asg.worker_id,
                activity.label_zh(),
                duration
            ),
        );
        Ok(())
    }

    pub(super) fn complete_personal_operation(
        &mut self,
        op: &Operation,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let worker_id = op.worker_id.as_ref().unwrap();
        let assignment_id = op.assignment_id.unwrap();
        let activity = op.personal_activity.unwrap();
        if let Some(station) = op
            .station_id
            .as_ref()
            .and_then(|id| self.stations.get_mut(id))
        {
            station.facility_occupants.remove(worker_id);
        }
        if let Some(token) = self
            .assignments
            .get_mut(&assignment_id)
            .unwrap()
            .facility_token
            .take()
        {
            self.reservations
                .release(
                    token,
                    &ReservationOwner::Assignment { id: assignment_id },
                    &mut self.materials,
                )
                .map_err(|message| SimError::InvariantViolation { message })?;
        }
        // Need recovery and personal_break_ms are integrated over elapsed time by
        // the needs subsystem. Completion must not grant a second lump-sum reward.
        let has_exit = self.assignments[&assignment_id]
            .driver
            .toils
            .iter()
            .any(|t| matches!(t, Toil::ExitCampus { .. }));
        if let Some(colony) = self
            .workers
            .get_mut(worker_id)
            .and_then(|w| w.colony.as_mut())
        {
            match activity {
                PersonalActivityKind::PunchIn => {
                    colony.attendance = AttendanceState::OnDuty;
                    colony.punch_in_count += 1;
                    self.push_audit(
                        AuditEventKind::WorkerPunchedIn,
                        worker_id.as_str(),
                        vec![worker_id.to_string()],
                        source_ref,
                        format!("{worker_id} 刷卡签到上班"),
                    );
                }
                PersonalActivityKind::PunchOut => {
                    colony.punch_out_count += 1;
                    if !has_exit {
                        colony.attendance = AttendanceState::OffSite;
                        self.push_audit(
                            AuditEventKind::WorkerPunchedOut,
                            worker_id.as_str(),
                            vec![worker_id.to_string()],
                            source_ref,
                            format!("{worker_id} 打卡签退下班"),
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn toil_exit_campus(&mut self, asg: &Assignment, gate_id: &StationId) {
        if let Some(colony) = self
            .workers
            .get_mut(&asg.worker_id)
            .and_then(|w| w.colony.as_mut())
        {
            colony.attendance = AttendanceState::OffSite;
        }
        self.push_audit(
            AuditEventKind::WorkerPunchedOut,
            asg.worker_id.as_str(),
            vec![asg.worker_id.to_string(), gate_id.to_string()],
            &asg.id.to_string(),
            format!("{} 离开园区大门，休班离场", asg.worker_id),
        );
    }
}
