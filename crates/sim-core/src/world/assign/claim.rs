use super::super::World;
use crate::ids::{SampleId, StationId};
use crate::material::{ReagentLedger, SampleLocation};
use crate::scenario::GridPos;
use crate::task::{TaskBlockInfo, TaskBlockReason, TaskKind, TaskStatus};

impl World {
    pub(in crate::world) fn can_claim_sample_task(
        &self,
        worker_pos: GridPos,
        station_id: StationId,
        sample_id: SampleId,
        reagent_cost: u32,
        source_station: Option<StationId>,
    ) -> Result<(), TaskBlockReason> {
        if self.station_is_busy(station_id) {
            if source_station.is_none()
                && let Some(st_idx) = self.station_idx(station_id)
                && let Some(blocking_smp) = self.stations[st_idx].output_sample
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
        let Some(pickup_pos) = pickup_pos else {
            return Err(TaskBlockReason::SampleUnavailable { sample_id });
        };

        if reagent_cost > 0 {
            let reservable = self.reagent.as_ref().map_or(0, ReagentLedger::reservable);
            if reservable < reagent_cost {
                return Err(TaskBlockReason::MissingReagent {
                    required: reagent_cost,
                    reservable,
                });
            }
        }

        let st_inter =
            self.stations[self.station_idx(station_id).expect("valid station")].interaction_pos;
        let mut cursor = worker_pos;
        if reagent_cost > 0 {
            let Some(reag) = &self.reagent else {
                return Err(TaskBlockReason::Unreachable);
            };
            if !self.nav.can_reach(cursor, reag.interaction_pos) {
                return Err(TaskBlockReason::Unreachable);
            }
            cursor = reag.interaction_pos;
        }
        if !self.nav.can_reach(cursor, pickup_pos) || !self.nav.can_reach(pickup_pos, st_inter) {
            return Err(TaskBlockReason::Unreachable);
        }
        Ok(())
    }

    pub(in crate::world) fn compute_task_blocks(&self) -> Vec<TaskBlockInfo> {
        let mut out = Vec::new();
        let probe_pos = self.workers[0].pos;
        for t in self.tasks.iter() {
            if !matches!(t.status, TaskStatus::Pending) {
                continue;
            }
            match &t.kind {
                TaskKind::SampleProcess {
                    sample_id,
                    reagent_cost,
                    source_station,
                    ..
                } => {
                    let worker_pos = t
                        .assigned_worker
                        .and_then(|wid| self.worker_idx(wid))
                        .map_or(probe_pos, |i| self.workers[i].pos);
                    if let Err(reason) = self.can_claim_sample_task(
                        worker_pos,
                        t.station_id,
                        *sample_id,
                        *reagent_cost,
                        *source_station,
                    ) {
                        out.push(TaskBlockInfo {
                            task_id: t.id,
                            reason,
                        });
                    }
                }
                TaskKind::ManualCheck { .. } | TaskKind::AutonomousSelfCheck { .. } => {
                    if self.station_is_busy(t.station_id) {
                        if let Some(st_idx) = self.station_idx(t.station_id)
                            && let Some(blocking_smp) = self.stations[st_idx].output_sample
                        {
                            out.push(TaskBlockInfo {
                                task_id: t.id,
                                reason: TaskBlockReason::StationOutputBlocked {
                                    station_id: t.station_id,
                                    blocking_sample: blocking_smp,
                                },
                            });
                        } else {
                            out.push(TaskBlockInfo {
                                task_id: t.id,
                                reason: TaskBlockReason::StationBusy {
                                    station_id: t.station_id,
                                },
                            });
                        }
                    }
                }
            }
        }
        out
    }
}
