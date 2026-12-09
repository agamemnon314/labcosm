use super::super::World;
use crate::ids::{ReagentId, SampleId, SkillMask, StationId, TaskId};
use crate::job::UNLOAD_ATTENTION_PERMILLE;
use crate::material::{Inventory, ReagentLedger, SampleLocation};
use crate::scenario::GridPos;
use crate::task::precedence::{GateOutcome, eval_end_gates, eval_resume_gates, eval_start_gates};
use crate::task::{
    AtomicTaskSpec, FacilityRole, FacilityTarget, SampleFlowSpec, TaskBlockInfo, TaskBlockReason,
    TaskKind, TaskNode, TaskStatus,
};
use crate::time::SimTick;

impl World {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn check_task_preconditions(
        &self,
        worker_id: Option<crate::WorkerId>,
        worker_pos: GridPos,
        worker_skills: SkillMask,
        worker_avail_attention: u16,
        allow_busy_station: bool,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        now: SimTick,
    ) -> Result<(Option<StationId>, i64), TaskBlockReason> {
        // 1. TemporalGate
        let soft_penalty = self.eval_claim_time_gate(task_id, spec, now)?;
        // 2–4 (non-spatial). FacilityStateGate, BatchFormationGate, and MaterialReservoirGate
        let feasible_stations = self.collect_feasible_stations(allow_busy_station, spec, now)?;
        self.check_reagent_availability(&spec.material.consumes, legacy_kind)?;
        // 5. WorkerQualificationGate (skills & semi-attended attention budget)
        if spec.personnel.worker_count > 0 {
            Self::check_personnel_gate(
                worker_skills,
                worker_avail_attention,
                spec.personnel.required_skills,
                spec.personnel.attention_permille.min(1000),
            )?;
        }
        if let SampleFlowSpec::Single { sample_id, .. } = spec.material.sample_flow
            && let Some(w) = worker_id.and_then(|id| self.worker_idx(id))
            && self.workers[w].cur_job.is_none()
            && self.tray_space(w) == 0
        {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        }
        // 6. RegionReachabilityGate (O(1) connectivity)
        let needs_worker = spec.personnel.worker_count > 0;
        let cursor =
            self.advance_reagent_cursor(worker_pos, needs_worker, &spec.material.consumes)?;
        match &spec.facility.target {
            FacilityTarget::Unbound { work_pos } => {
                if let Some(pos) = work_pos {
                    self.check_room_cleanliness_gate(*pos, spec.facility.role)?;
                    if needs_worker && (self.in_airlock(*pos) || !self.nav.can_reach(cursor, *pos))
                    {
                        return Err(TaskBlockReason::Unreachable);
                    }
                }
                Ok((None, soft_penalty))
            }
            FacilityTarget::Station { .. } | FacilityTarget::CandidateStations { .. } => {
                let mut missing = None;
                let mut unauthorized = None;
                for sid in feasible_stations {
                    if needs_worker
                        && let Some(i) = self.station_idx(sid)
                        && !worker_skills.satisfies(self.stations[i].required_skills)
                    {
                        missing = Some(self.stations[i].required_skills);
                        continue;
                    }
                    if needs_worker
                        && worker_id.is_some_and(|id| {
                            self.credential_gate(id, sid, crate::ActionPhase::Start)
                                .is_err()
                        })
                    {
                        unauthorized = Some(sid);
                        continue;
                    }
                    if self.station_path_reachable(cursor, sid, spec) {
                        return Ok((Some(sid), soft_penalty));
                    }
                }
                if let Some(station_id) = unauthorized {
                    return Err(TaskBlockReason::CredentialRequired { station_id });
                }
                Err(
                    missing.map_or(TaskBlockReason::Unreachable, |required_skills| {
                        TaskBlockReason::NoQualifiedWorker { required_skills }
                    }),
                )
            }
        }
    }

    fn collect_feasible_stations(
        &self,
        allow_busy_station: bool,
        spec: &AtomicTaskSpec,
        now: SimTick,
    ) -> Result<Vec<StationId>, TaskBlockReason> {
        let candidates = spec.candidate_stations();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let mut ok = Vec::new();
        let mut first_err = None;
        for &sid in candidates {
            match self.check_station_non_reach_gates(sid, allow_busy_station, spec, now) {
                Ok(()) => ok.push(sid),
                Err(e) if first_err.is_none() => first_err = Some(e),
                Err(_) => {}
            }
        }
        if ok.is_empty() {
            Err(first_err.unwrap_or(TaskBlockReason::Unreachable))
        } else {
            Ok(ok)
        }
    }

    pub(super) fn check_reagent_availability(
        &self,
        consumes: &[crate::task::ReagentAmount],
        legacy_kind: Option<&TaskKind>,
    ) -> Result<(), TaskBlockReason> {
        for item in consumes {
            if item.amount == 0 {
                continue;
            }
            let reservable = self
                .reagents
                .get(&item.reagent_id)
                .map_or(0, ReagentLedger::reservable);
            if reservable < item.amount {
                if item.reagent_id == ReagentId(1)
                    && matches!(legacy_kind, Some(TaskKind::SampleProcess { .. }))
                {
                    return Err(TaskBlockReason::MissingReagent {
                        required: item.amount,
                        reservable,
                    });
                }
                return Err(TaskBlockReason::MissingTypedReagent {
                    reagent_id: item.reagent_id,
                    required: item.amount,
                    reservable,
                });
            }
        }
        Ok(())
    }

    fn advance_reagent_cursor(
        &self,
        worker_pos: GridPos,
        needs_worker: bool,
        consumes: &[crate::task::ReagentAmount],
    ) -> Result<GridPos, TaskBlockReason> {
        let mut cursor = worker_pos;
        if !needs_worker {
            return Ok(cursor);
        }
        for item in consumes {
            if item.amount == 0 {
                continue;
            }
            let Some(reag) = self.reagents.get(&item.reagent_id) else {
                return Err(TaskBlockReason::Unreachable);
            };
            if !self.nav.can_reach(cursor, reag.interaction_pos) {
                return Err(TaskBlockReason::Unreachable);
            }
            cursor = reag.interaction_pos;
        }
        Ok(cursor)
    }

    fn check_station_non_reach_gates(
        &self,
        station_id: StationId,
        allow_busy_station: bool,
        spec: &AtomicTaskSpec,
        now: SimTick,
    ) -> Result<(), TaskBlockReason> {
        self.check_facility_environment_gate(
            station_id,
            spec.facility.role,
            spec.facility.family_id,
        )?;
        let source_station = match &spec.material.sample_flow {
            SampleFlowSpec::Single { source_station, .. } => *source_station,
            SampleFlowSpec::None => None,
        };
        if !allow_busy_station && self.station_is_busy(station_id) {
            if source_station.is_none()
                && let Some(blocking_smp) = Inventory::output_sample_of(&self.samples, station_id)
            {
                return Err(TaskBlockReason::StationOutputBlocked {
                    station_id,
                    blocking_sample: blocking_smp,
                });
            }
            if source_station.is_some() {
                return Err(TaskBlockReason::DownstreamStationBusy { station_id });
            }
            return Err(TaskBlockReason::StationBusy { station_id });
        }
        if let SampleFlowSpec::Single {
            sample_id,
            source_station,
            ..
        } = &spec.material.sample_flow
        {
            let _ = self.resolve_sample_pickup(*sample_id, *source_station)?;
        }
        if !allow_busy_station
            && self.is_batch_station(station_id)
            && spec.facility.role == FacilityRole::Process
        {
            let cohort = self.evaluate_batch_cohort(station_id, spec.facility.family_id, now);
            if !cohort.is_ready_to_launch {
                return Err(TaskBlockReason::WaitingBatchFormation {
                    station_id,
                    family_id: spec.facility.family_id,
                    ready_units: cohort.total_units,
                    min_units: cohort.min_units.max(spec.facility.batch.min_batch_units),
                    earliest_dispatch_tick: cohort.earliest_dispatch_tick,
                });
            }
        }
        Ok(())
    }

    fn station_path_reachable(
        &self,
        cursor: GridPos,
        station_id: StationId,
        spec: &AtomicTaskSpec,
    ) -> bool {
        if spec.personnel.worker_count == 0 {
            return true;
        }
        let Some(st_idx) = self.station_idx(station_id) else {
            return false;
        };
        let st_inter = self.stations[st_idx].interaction_pos;
        if let SampleFlowSpec::Single {
            sample_id,
            source_station,
            ..
        } = &spec.material.sample_flow
        {
            let Ok(pickup_pos) = self.resolve_sample_pickup(*sample_id, *source_station) else {
                return false;
            };
            self.nav.can_reach(cursor, pickup_pos) && self.nav.can_reach(pickup_pos, st_inter)
        } else {
            self.nav.can_reach(cursor, st_inter)
        }
    }

    pub(in crate::world) fn resolve_sample_pickup(
        &self,
        sample_id: SampleId,
        source_station: Option<StationId>,
    ) -> Result<GridPos, TaskBlockReason> {
        let Some(s_idx) = self.sample_idx(sample_id) else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };
        let smp = &self.samples[s_idx];
        if smp.thermally_compromised {
            return Err(TaskBlockReason::SampleThermallyCompromised {
                sample_id,
                exposure_ticks: smp.ambient_exposure_ticks,
                max_exposure_ticks: smp.max_ambient_exposure_ticks.unwrap_or(0),
            });
        }
        if matches!(
            smp.claim,
            Some(
                crate::MaterialClaim::Job(_)
                    | crate::MaterialClaim::Process(_)
                    | crate::MaterialClaim::Batch(_)
            )
        ) {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        }
        let pickup_pos = match (source_station, smp.location) {
            (Some(src), SampleLocation::StationOutput { station_id: loc_st }) if src == loc_st => {
                self.station_idx(src)
                    .map(|i| self.stations[i].interaction_pos)
            }
            (None, SampleLocation::StorageSlot { slot_id }) => self
                .slot_idx(slot_id)
                .map(|i| self.storage_slots[i].interaction_pos),
            _ => None,
        };
        pickup_pos.ok_or(TaskBlockReason::SampleUnavailable { sample_id })
    }

    pub(in crate::world) fn compute_task_blocks(&self) -> Vec<TaskBlockInfo> {
        let now = self.clock.ticks_game;
        let mut out = Vec::new();
        for node in self.tasks.iter_nodes() {
            let TaskNode::Atomic {
                id,
                spec,
                legacy_kind,
                assigned_worker,
                status,
                ..
            } = node
            else {
                continue;
            };
            match status {
                TaskStatus::Pending | TaskStatus::Suspended { .. } => {
                    if let Some(reason) = self.pending_or_suspended_block_reason(
                        *id,
                        spec,
                        legacy_kind.as_ref(),
                        *assigned_worker,
                        now,
                    ) {
                        out.push(TaskBlockInfo {
                            task_id: *id,
                            reason,
                        });
                    }
                }
                TaskStatus::HoldingForEndGate { .. } => {
                    if let GateOutcome::Wait(info) = eval_end_gates(&self.tasks, *id, now) {
                        out.push(TaskBlockInfo {
                            task_id: *id,
                            reason: TaskBlockReason::HoldingEndGate {
                                predecessor: info.predecessor,
                                kind: info.kind,
                                earliest_tick: info.earliest_tick,
                            },
                        });
                    }
                }
                TaskStatus::AwaitingUnload {
                    station_id,
                    sample_id,
                    ..
                } => {
                    if let Some(reason) =
                        self.awaiting_unload_block_reason(*id, *station_id, *sample_id, now)
                    {
                        out.push(TaskBlockInfo {
                            task_id: *id,
                            reason,
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn pending_or_suspended_block_reason(
        &self,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        assigned_worker: Option<crate::ids::WorkerId>,
        now: SimTick,
    ) -> Option<TaskBlockReason> {
        let req_count = usize::from(spec.personnel.worker_count);
        if let Some(wid) = assigned_worker
            && let Some(wi) = self.worker_idx(wid)
        {
            let w = &self.workers[wi];
            if let Err(reason) = self.check_task_preconditions(
                Some(w.id),
                w.pos,
                w.skills,
                w.available_attention_permille(),
                false,
                task_id,
                spec,
                legacy_kind,
                now,
            ) {
                return Some(reason);
            }
            if !w.is_on_duty(now) {
                return Some(TaskBlockReason::WorkerOffShift {
                    next_on_duty_tick: w.next_on_duty_tick(now),
                });
            }
            if w.recovering_fatigue {
                return Some(TaskBlockReason::WorkerFatigued {
                    worker_id: w.id,
                    fatigue_permille: w.fatigue_permille,
                    resume_threshold_permille: w.resume_threshold_permille(),
                });
            }
            return None;
        }
        let probe = self
            .workers
            .iter()
            .enumerate()
            .filter(|(_, w)| w.skills.satisfies(spec.personnel.required_skills))
            .max_by_key(|(idx, w)| {
                (
                    w.is_available_for_work(now),
                    w.is_on_duty(now),
                    w.available_attention_permille(),
                    std::cmp::Reverse(*idx),
                )
            })
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        let w = &self.workers[probe];
        if let Err(reason) = self.check_task_preconditions(
            Some(w.id),
            w.pos,
            w.skills,
            w.available_attention_permille(),
            false,
            task_id,
            spec,
            legacy_kind,
            now,
        ) {
            return Some(reason);
        }
        if req_count > 0 {
            let on_duty_qual = self
                .workers
                .iter()
                .filter(|w| w.skills.satisfies(spec.personnel.required_skills) && w.is_on_duty(now))
                .count();
            if on_duty_qual < req_count {
                let needed_more = req_count - on_duty_qual;
                let mut wake_ticks: Vec<SimTick> = self
                    .workers
                    .iter()
                    .filter(|w| {
                        w.skills.satisfies(spec.personnel.required_skills) && !w.is_on_duty(now)
                    })
                    .filter_map(|w| w.next_on_duty_tick(now))
                    .collect();
                wake_ticks.sort();
                let next_on_duty_tick = wake_ticks.get(needed_more - 1).copied();
                return Some(TaskBlockReason::WorkerOffShift { next_on_duty_tick });
            }
        }
        if let Some(reason) = self.check_worker_fatigue_block(spec, now) {
            return Some(reason);
        }
        if req_count > 1 && !self.coop_station_spots_reachable(spec, req_count) {
            return Some(TaskBlockReason::Unreachable);
        }
        None
    }

    fn coop_station_spots_reachable(&self, spec: &AtomicTaskSpec, req_count: usize) -> bool {
        let cands = spec.candidate_stations();
        if cands.is_empty() {
            return true;
        }
        cands.iter().any(|&sid| {
            let Some(st_idx) = self.station_idx(sid) else {
                return false;
            };
            let st = &self.stations[st_idx];
            if st.extra_interaction_pos.is_empty() {
                return true;
            }
            (0..req_count).all(|slot_idx| {
                let spot = st.interaction_spot_for_slot(slot_idx);
                self.workers.iter().any(|w| {
                    w.skills.satisfies(spec.personnel.required_skills)
                        && self.nav.can_reach(w.pos, spot)
                })
            })
        })
    }

    pub(super) fn eval_claim_time_gate(
        &self,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        now: SimTick,
    ) -> Result<i64, TaskBlockReason> {
        let started_and_prog = self.tasks.find_node(task_id).and_then(|n| match n {
            TaskNode::Atomic {
                started_tick: Some(_),
                work_progress_ticks,
                ..
            } => Some(*work_progress_ticks),
            _ => None,
        });
        let outcome = if let Some(progress) = started_and_prog {
            let rem = spec
                .time
                .work_ticks
                .saturating_sub(progress)
                .saturating_add(spec.time.auto_ticks)
                .max(1);
            eval_resume_gates(&self.tasks, task_id, rem, now)
        } else {
            if now < spec.time.release_tick {
                return Err(TaskBlockReason::BeforeReleaseTick {
                    release_tick: spec.time.release_tick,
                });
            }
            eval_start_gates(&self.tasks, task_id, now)
        };
        match outcome {
            GateOutcome::Open { soft_penalty_milli } => Ok(soft_penalty_milli),
            GateOutcome::Wait(info) => Err(TaskBlockReason::WaitingPrecedence {
                predecessor: info.predecessor,
                kind: info.kind,
                earliest_tick: info.earliest_tick,
            }),
            GateOutcome::HardExpired { predecessor, kind } => {
                Err(TaskBlockReason::WaitingPrecedence {
                    predecessor,
                    kind,
                    earliest_tick: None,
                })
            }
        }
    }

    fn awaiting_unload_block_reason(
        &self,
        task_id: TaskId,
        station_id: StationId,
        sample_id: SampleId,
        now: SimTick,
    ) -> Option<TaskBlockReason> {
        if self.reservations.is_reserved(station_id)
            || !self.sample_available_to_unload(station_id, sample_id)
            || self
                .workers
                .iter()
                .any(|w| w.cur_job.as_ref().and_then(|j| j.task_id) == Some(task_id))
        {
            return None;
        }
        let st_inter = self
            .station_idx(station_id)
            .map(|i| self.stations[i].interaction_pos)?;
        let home_pos = self
            .sample_idx(sample_id)
            .and_then(|s| self.slot_idx(self.samples[s].home_slot))
            .map(|sl| self.storage_slots[sl].interaction_pos)?;
        if !self.nav.can_reach(st_inter, home_pos) {
            return Some(TaskBlockReason::Unreachable);
        }
        let reachable: Vec<&crate::WorkerState> = self
            .workers
            .iter()
            .filter(|w| self.nav.can_reach(w.pos, st_inter))
            .collect();
        if reachable.is_empty() {
            return Some(TaskBlockReason::Unreachable);
        }
        if !reachable.iter().any(|w| w.is_on_duty(now)) {
            let next_on_duty_tick = reachable
                .iter()
                .filter_map(|w| w.next_on_duty_tick(now))
                .min();
            return Some(TaskBlockReason::WorkerOffShift { next_on_duty_tick });
        }
        if let Some(reason) = self.awaiting_unload_fatigue_block(&reachable, now) {
            return Some(reason);
        }
        let max_idle_avail = reachable
            .iter()
            .filter(|w| w.cur_job.is_none() && w.is_available_for_work(now))
            .map(|w| w.available_attention_permille())
            .max()?;
        if max_idle_avail < UNLOAD_ATTENTION_PERMILLE {
            Some(TaskBlockReason::WorkerAttentionExceeded {
                required_permille: UNLOAD_ATTENTION_PERMILLE,
                available_permille: max_idle_avail,
            })
        } else {
            None
        }
    }
}
