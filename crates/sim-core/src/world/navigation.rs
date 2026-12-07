use super::*;

type GridEditResult = Result<(GridMap, Vec<(WorkerId, Vec<GridPos>)>), (String, String)>;

impl World {
    /// Match an arrival to its exact route revision and owning movement action.
    /// Both the queue filter and handler use this predicate, so stale or duplicate
    /// arrivals cannot advance a newer route that happens to reuse a path index.
    pub(super) fn worker_step_event_is_current(
        &self,
        worker_id: &WorkerId,
        assignment_id: AssignmentId,
        motion_generation: u64,
        toil_index: usize,
        path_index: usize,
        at: SimTime,
    ) -> bool {
        let Some(worker) = self.workers.get(worker_id) else {
            return false;
        };
        if worker.assignment_id != Some(assignment_id) {
            return false;
        }
        let Some(assignment) = self.assignments.get(&assignment_id) else {
            return false;
        };
        let Some(motion) = &worker.motion else {
            return false;
        };
        assignment.worker_id == *worker_id
            && assignment.driver.cursor == toil_index
            && assignment.driver.waiting_operation.is_none()
            && motion.generation == motion_generation
            && motion.toil_index == toil_index
            && motion.path_index == path_index
            && motion.arrives_at_ms == at
            && matches!(assignment.driver.current(), Some(crate::jobs::Toil::Move { goal, .. })
                if motion.path.last() == Some(goal))
    }

    pub(super) fn handle_worker_step_arrived(
        &mut self,
        worker_id: &WorkerId,
        assignment_id: AssignmentId,
        motion_generation: u64,
        toil_index: usize,
        path_index: usize,
        now: SimTime,
    ) -> Result<(), SimError> {
        if !self.worker_step_event_is_current(
            worker_id,
            assignment_id,
            motion_generation,
            toil_index,
            path_index,
            now,
        ) {
            return Ok(());
        }
        let mut arrived_dest = false;
        {
            let Some(worker) = self.workers.get_mut(worker_id) else {
                return Ok(());
            };
            if worker.assignment_id != Some(assignment_id) {
                return Ok(());
            }
            let Some(motion) = worker.motion.as_mut() else {
                return Ok(());
            };
            if motion.path_index != path_index {
                return Ok(());
            }
            worker.pos = motion.to;
            if motion.path_index + 1 < motion.path.len() {
                let next_idx = motion.path_index + 1;
                let from = worker.pos;
                let to = motion.path[next_idx];
                let arrives = now
                    .checked_add_ms(worker.walk_ms_per_tile)
                    .map_err(|m| SimError::InvariantViolation { message: m })?;
                motion.path_index = next_idx;
                motion.from = from;
                motion.to = to;
                motion.starts_at_ms = now;
                motion.arrives_at_ms = arrives;
                let wid = worker_id.clone();
                self.push_event(
                    arrives,
                    EventPhase::WorldChange,
                    EventPayload::WorkerStepArrived {
                        worker_id: wid,
                        assignment_id,
                        motion_generation,
                        toil_index,
                        path_index: next_idx,
                    },
                );
            } else {
                worker.flush_metrics(&self.assignments, &self.operations, now);
                worker.motion = None;
                arrived_dest = true;
            }
        }
        if arrived_dest {
            self.advance_assignment_sync(assignment_id, now)?;
        }
        Ok(())
    }

    pub(super) fn start_worker_walk(
        &mut self,
        worker_id: &WorkerId,
        assignment_id: AssignmentId,
        goal: GridPos,
        now: SimTime,
    ) -> Result<bool, SimError> {
        let worker = self
            .workers
            .get(worker_id)
            .ok_or_else(|| SimError::InvariantViolation {
                message: format!("cannot move missing worker {worker_id}"),
            })?;
        let assignment =
            self.assignments
                .get(&assignment_id)
                .ok_or_else(|| SimError::InvariantViolation {
                    message: format!(
                        "worker {worker_id} cannot start a walk without job {assignment_id}"
                    ),
                })?;
        if worker.assignment_id != Some(assignment_id)
            || assignment.worker_id != *worker_id
            || worker.motion.is_some()
            || assignment.driver.waiting_operation.is_some()
            || !matches!(assignment.driver.current(), Some(crate::jobs::Toil::Move { goal: target, .. }) if *target == goal)
        {
            return Err(SimError::InvariantViolation {
                message: format!(
                    "worker {worker_id} movement does not match job {assignment_id}'s current action"
                ),
            });
        }
        let (pos, walk_ms, toil_index) = (
            worker.pos,
            worker.walk_ms_per_tile,
            assignment.driver.cursor,
        );
        if pos == goal {
            return Ok(false);
        }
        let path = self
            .grid
            .find_path(pos, goal)
            .ok_or_else(|| SimError::InvariantViolation {
                message: format!(
                    "worker {worker_id} cannot find path from ({},{}) to ({},{})",
                    pos.x, pos.y, goal.x, goal.y
                ),
            })?;
        if path.len() < 2 {
            return Ok(false);
        }
        let arrives = now
            .checked_add_ms(walk_ms)
            .map_err(|m| SimError::InvariantViolation { message: m })?;
        let generation = self.next_event_sequence;
        let motion = WorkerMotion {
            generation,
            toil_index,
            from: path[0],
            to: path[1],
            path,
            path_index: 1,
            starts_at_ms: now,
            arrives_at_ms: arrives,
        };
        {
            let w = self.workers.get_mut(worker_id).expect("worker exists");
            w.flush_metrics(&self.assignments, &self.operations, now);
            w.motion = Some(motion);
        }
        self.push_event(
            arrives,
            EventPhase::WorldChange,
            EventPayload::WorkerStepArrived {
                worker_id: worker_id.clone(),
                assignment_id,
                motion_generation: generation,
                toil_index,
                path_index: 1,
            },
        );
        Ok(true)
    }

    /// Movement is restorable only when its physical segment, driver action and
    /// queued arrival agree. Older route events may remain in the queue.
    pub(super) fn validate_navigation(&self) -> Result<(), SimError> {
        let events = self.event_queue.to_sorted_vec();
        for worker in self.workers.values() {
            let Some(motion) = &worker.motion else {
                continue;
            };
            let invalid = || SimError::InvariantViolation {
                message: format!("worker {} has inconsistent movement state", worker.id),
            };
            let assignment_id = worker.assignment_id.ok_or_else(invalid)?;
            if motion.path_index == 0
                || motion.path.get(motion.path_index) != Some(&motion.to)
                || motion.path.get(motion.path_index - 1) != Some(&motion.from)
                || worker.pos != motion.from
                || motion.starts_at_ms > self.now_ms
                || motion.arrives_at_ms <= self.now_ms
                || motion.arrives_at_ms.saturating_sub(motion.starts_at_ms)
                    != worker.walk_ms_per_tile
                || motion.generation >= self.next_event_sequence
                || !self.worker_step_event_is_current(
                    &worker.id,
                    assignment_id,
                    motion.generation,
                    motion.toil_index,
                    motion.path_index,
                    motion.arrives_at_ms,
                )
                || motion.path.iter().any(|pos| !self.grid.is_walkable(*pos))
                || motion.path.windows(2).any(|pair| {
                    u32::from(pair[0].x.abs_diff(pair[1].x))
                        + u32::from(pair[0].y.abs_diff(pair[1].y))
                        != 1
                })
            {
                return Err(invalid());
            }
            let has_arrival = events.iter().any(|event| {
                event.time_ms == motion.arrives_at_ms
                    && event.phase == EventPhase::WorldChange
                    && matches!(&event.payload, EventPayload::WorkerStepArrived {
                        worker_id, assignment_id: event_assignment, motion_generation,
                        toil_index, path_index,
                    } if *worker_id == worker.id && *event_assignment == assignment_id
                        && *motion_generation == motion.generation
                        && *toil_index == motion.toil_index && *path_index == motion.path_index)
            });
            if !has_arrival {
                return Err(SimError::InvariantViolation {
                    message: format!(
                        "worker {} is moving without its current arrival event",
                        worker.id
                    ),
                });
            }
        }
        Ok(())
    }

    pub(super) fn verify_and_reroute_grid(
        &self,
        candidate_map: &MapDef,
        stations_map: &BTreeMap<StationId, StationState>,
    ) -> GridEditResult {
        let footprints: Vec<GridPos> = stations_map
            .values()
            .flat_map(|s| s.footprint.iter().copied())
            .collect();
        let grid = GridMap::build(candidate_map, &footprints)
            .map_err(|e| ("INVALID_MAP_EDIT".to_string(), e))?;

        let Some(storage) = stations_map
            .values()
            .find(|s| s.kind == StationKind::Storage)
        else {
            return Err((
                "MISSING_STORAGE".to_string(),
                "必须保留至少一处库房".to_string(),
            ));
        };
        let anchor = storage.entry_pos;
        if !grid.is_walkable(anchor) {
            return Err((
                "PATH_BLOCKED".to_string(),
                "库房入口格被墙体或设施阻挡".to_string(),
            ));
        }

        for st in stations_map.values() {
            if !grid.is_walkable(st.entry_pos) {
                return Err((
                    "PATH_BLOCKED".to_string(),
                    format!(
                        "{} 的入口格 ({}, {}) 不可通行",
                        st.name_zh, st.entry_pos.x, st.entry_pos.y
                    ),
                ));
            }
            if grid.find_path(anchor, st.entry_pos).is_none() {
                return Err((
                    "PATH_BLOCKED".to_string(),
                    format!("建造/调整会彻底阻断库房到 {} 的可达通道", st.name_zh),
                ));
            }
        }

        let mut reroutes = Vec::new();
        for w in self.workers.values() {
            if !grid.is_walkable(w.pos) || grid.find_path(w.pos, anchor).is_none() {
                return Err((
                    "PATH_BLOCKED".to_string(),
                    format!(
                        "{} 当前位置 ({}, {}) 将被封锁无法通行",
                        w.name_zh, w.pos.x, w.pos.y
                    ),
                ));
            }
            if let Some(m) = &w.motion {
                if !grid.is_walkable(m.to) {
                    return Err((
                        "PATH_BLOCKED".to_string(),
                        format!(
                            "{} 正在步入的网格 ({}, {}) 被阻挡",
                            w.name_zh, m.to.x, m.to.y
                        ),
                    ));
                }
                let goal = *m.path.last().unwrap_or(&m.to);
                let Some(mut rest) = grid.find_path(m.to, goal) else {
                    return Err((
                        "PATH_BLOCKED".to_string(),
                        format!("施工会切断 {} 前往目标点的路线", w.name_zh),
                    ));
                };
                let mut rebuilt = Vec::with_capacity(1 + rest.len());
                rebuilt.push(m.from);
                rebuilt.append(&mut rest);
                reroutes.push((w.id.clone(), rebuilt));
            }
        }

        Ok((grid, reroutes))
    }

    pub(super) fn apply_rerouted_motions(&mut self, reroutes: Vec<(WorkerId, Vec<GridPos>)>) {
        for (wid, new_path) in reroutes {
            let generation = self.next_event_sequence;
            let mut reschedule = None;
            if let Some(w) = self.workers.get_mut(&wid)
                && let Some(ref mut m) = w.motion
            {
                // The worker is already physically traversing from -> to. Keep
                // that segment and its original deadline; only replace its tail.
                // A fresh event invalidates the pre-construction route's event.
                m.path = new_path;
                m.path_index = 1;
                m.generation = generation;
                if let Some(assignment_id) = w.assignment_id {
                    reschedule = Some((m.arrives_at_ms, assignment_id, m.toil_index));
                }
            }
            if let Some((arrives_at_ms, assignment_id, toil_index)) = reschedule {
                self.push_event(
                    arrives_at_ms,
                    EventPhase::WorldChange,
                    EventPayload::WorkerStepArrived {
                        worker_id: wid,
                        assignment_id,
                        motion_generation: generation,
                        toil_index,
                        path_index: 1,
                    },
                );
            }
        }
    }
}
