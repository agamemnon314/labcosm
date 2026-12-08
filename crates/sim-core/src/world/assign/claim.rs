use super::super::World;
use crate::ids::{ReagentId, SampleId, SkillMask, StationId, TaskId};
use crate::material::{Inventory, ReagentLedger, SampleLocation};
use crate::scenario::GridPos;
use crate::task::precedence::{GateOutcome, eval_end_gates, eval_start_gates};
use crate::task::{
    AtomicTaskSpec, FacilityTarget, SampleFlowSpec, TaskBlockInfo, TaskBlockReason, TaskKind,
    TaskNode, TaskStatus,
};
use crate::time::SimTick;

impl World {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::world) fn check_task_preconditions(
        &self,
        worker_pos: GridPos,
        worker_skills: SkillMask,
        allow_busy_station: bool,
        task_id: TaskId,
        spec: &AtomicTaskSpec,
        legacy_kind: Option<&TaskKind>,
        now: SimTick,
    ) -> Result<(Option<StationId>, i64), TaskBlockReason> {
        if now < spec.time.release_tick {
            return Err(TaskBlockReason::BeforeReleaseTick {
                release_tick: spec.time.release_tick,
            });
        }
        let soft_penalty = match eval_start_gates(&self.tasks, task_id, now) {
            GateOutcome::Open { soft_penalty_milli } => soft_penalty_milli,
            GateOutcome::Wait(info) => {
                return Err(TaskBlockReason::WaitingPrecedence {
                    predecessor: info.predecessor,
                    kind: info.kind,
                    earliest_tick: info.earliest_tick,
                });
            }
            GateOutcome::HardExpired { predecessor, kind } => {
                return Err(TaskBlockReason::WaitingPrecedence {
                    predecessor,
                    kind,
                    earliest_tick: None,
                });
            }
        };
        if spec.personnel.worker_count > 0
            && !worker_skills.satisfies(spec.personnel.required_skills)
        {
            return Err(TaskBlockReason::NoQualifiedWorker {
                required_skills: spec.personnel.required_skills,
            });
        }

        let mut cursor = worker_pos;
        for item in &spec.material.consumes {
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
            if spec.personnel.worker_count > 0 {
                let Some(reag) = self.reagents.get(&item.reagent_id) else {
                    return Err(TaskBlockReason::Unreachable);
                };
                if !self.nav.can_reach(cursor, reag.interaction_pos) {
                    return Err(TaskBlockReason::Unreachable);
                }
                cursor = reag.interaction_pos;
            }
        }

        match &spec.facility.target {
            FacilityTarget::Unbound { work_pos } => {
                if spec.personnel.worker_count > 0
                    && let Some(pos) = work_pos
                    && !self.nav.can_reach(cursor, *pos)
                {
                    return Err(TaskBlockReason::Unreachable);
                }
                Ok((None, soft_penalty))
            }
            FacilityTarget::Station { station_id } => {
                self.check_station_claim(cursor, *station_id, allow_busy_station, spec)?;
                Ok((Some(*station_id), soft_penalty))
            }
            FacilityTarget::CandidateStations { station_ids } => {
                let mut first_err = None;
                for &sid in station_ids {
                    match self.check_station_claim(cursor, sid, allow_busy_station, spec) {
                        Ok(()) => return Ok((Some(sid), soft_penalty)),
                        Err(e) if first_err.is_none() => first_err = Some(e),
                        Err(_) => {}
                    }
                }
                Err(first_err.unwrap_or(TaskBlockReason::Unreachable))
            }
        }
    }

    fn check_station_claim(
        &self,
        cursor: GridPos,
        station_id: StationId,
        allow_busy_station: bool,
        spec: &AtomicTaskSpec,
    ) -> Result<(), TaskBlockReason> {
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

        let Some(st_idx) = self.station_idx(station_id) else {
            return Err(TaskBlockReason::Unreachable);
        };
        let st_inter = self.stations[st_idx].interaction_pos;

        if let SampleFlowSpec::Single {
            sample_id,
            source_station,
            ..
        } = &spec.material.sample_flow
        {
            let pickup_pos = self.resolve_sample_pickup(*sample_id, *source_station)?;
            if spec.personnel.worker_count > 0
                && (!self.nav.can_reach(cursor, pickup_pos)
                    || !self.nav.can_reach(pickup_pos, st_inter))
            {
                return Err(TaskBlockReason::Unreachable);
            }
        } else if spec.personnel.worker_count > 0 && !self.nav.can_reach(cursor, st_inter) {
            return Err(TaskBlockReason::Unreachable);
        }
        Ok(())
    }

    fn resolve_sample_pickup(
        &self,
        sample_id: SampleId,
        source_station: Option<StationId>,
    ) -> Result<GridPos, TaskBlockReason> {
        let Some(s_idx) = self.sample_idx(sample_id) else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };
        let smp = &self.samples[s_idx];
        if smp.owner_task.is_some() {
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
                TaskStatus::Pending => {
                    let probe = assigned_worker
                        .and_then(|wid| self.worker_idx(wid))
                        .or_else(|| {
                            self.workers
                                .iter()
                                .position(|w| w.skills.satisfies(spec.personnel.required_skills))
                        })
                        .unwrap_or(0);
                    let w = &self.workers[probe];
                    if let Err(reason) = self.check_task_preconditions(
                        w.pos,
                        w.skills,
                        false,
                        *id,
                        spec,
                        legacy_kind.as_ref(),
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
                _ => {}
            }
        }
        out
    }
}
