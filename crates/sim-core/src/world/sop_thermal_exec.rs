use super::{CommandOutcome, RejectReason, World};
use crate::catalog::StorageCondition;
use crate::ids::TaskId;
use crate::material::{Inventory, SampleLocation};
use crate::scenario::{ScenarioDef, ScenarioError};
use crate::station::StationState;
use crate::task::{
    BatchOrderDef, BatchOrderRecord, TaskGraph, TaskNodeDef, build_from_task_graph_def,
    lower_batch_order,
};
use crate::time::SimTick;

pub(in crate::world) fn assemble_initial_graph_and_orders(
    scenario: &ScenarioDef,
    stations: &[StationState],
) -> Result<(TaskGraph, u64, Vec<BatchOrderRecord>), ScenarioError> {
    let mut combined = scenario.task_graph.clone().unwrap_or_default();
    let max_existing = combined
        .nodes
        .iter()
        .map(|n| match n {
            TaskNodeDef::Composite { id, .. } | TaskNodeDef::Atomic { id, .. } => id.0,
        })
        .max()
        .unwrap_or(0);
    let mut base_tid = max_existing.saturating_add(1).max(1);

    let station_pairs: Vec<_> = stations.iter().map(|s| (s.id, s.archetype)).collect();
    let mut order_records = Vec::with_capacity(scenario.batch_orders.len());
    for order in &scenario.batch_orders {
        let sop = scenario
            .sops
            .iter()
            .find(|s| s.id == order.sop_id)
            .ok_or_else(|| ScenarioError::InvalidSopOrOrder {
                reason: format!("order {} references unknown {}", order.id, order.sop_id),
            })?;
        let (root_id, sub_graph, next_tid) =
            lower_batch_order(sop, order, &station_pairs, base_tid)
                .map_err(|reason| ScenarioError::InvalidSopOrOrder { reason })?;
        base_tid = next_tid;
        combined.nodes.extend(sub_graph.nodes);
        combined.edges.extend(sub_graph.edges);
        order_records.push(BatchOrderRecord {
            id: order.id,
            name: order.name.clone(),
            sop_id: order.sop_id,
            root_task_id: root_id,
            samples: order.samples.clone(),
            submitted_tick: SimTick(0),
            release_tick: order.release_tick,
            due_tick: order.due_tick,
        });
    }

    let (tasks, next_tid) = if combined.nodes.is_empty() {
        (TaskGraph::default(), 1)
    } else {
        build_from_task_graph_def(combined).map_err(|err| ScenarioError::InvalidTaskGraph {
            reason: err.to_string(),
        })?
    };
    let final_next = next_tid.max(base_tid);
    Ok((tasks, final_next, order_records))
}

impl World {
    pub(in crate::world) fn step_thermal_exposure_tick(&mut self, now: SimTick) {
        for idx in 0..self.samples.len() {
            let exposed = self.sample_is_thermally_exposed(idx);
            let smp_id = self.samples[idx].id;
            let smp_name = self.samples[idx].name.clone();
            if let Some((exposure, limit)) =
                Inventory::tick_sample_exposure(&mut self.samples[idx], exposed)
            {
                if let SampleLocation::CarriedBy { worker_id } = self.samples[idx].location {
                    self.physical_events.push(
                        now,
                        crate::PhysicalEventKind::SampleCompromisedInTransit {
                            worker: worker_id,
                            sample: smp_id,
                        },
                    );
                }
                self.logs.record(
                    now,
                    "thermal_breach",
                    format!(
                        "{smp_id} ({smp_name}) 常温累积暴露 {exposure}/{limit}t，温敏失活并阻断后续排程"
                    ),
                );
            }
        }
    }

    fn sample_is_thermally_exposed(&self, s_idx: usize) -> bool {
        let smp = &self.samples[s_idx];
        if smp.max_ambient_exposure_ticks.is_none() {
            return false;
        }
        let actual_cond = match smp.location {
            SampleLocation::InsideStation { station_id } => {
                let Some(st) = self.station_idx(station_id).map(|i| &self.stations[i]) else {
                    return true;
                };
                let ambient = self
                    .environment
                    .room_at(st.footprint_pos)
                    .map_or(StorageCondition::Ambient, |r| r.kind.ambient_condition());
                if st.can_run() {
                    st.equipment.chamber_condition.unwrap_or(ambient)
                } else {
                    ambient
                }
            }
            SampleLocation::StorageSlot { slot_id } => {
                let Some(slot) = self.slot_idx(slot_id).map(|i| &self.storage_slots[i]) else {
                    return true;
                };
                let room_cond = self
                    .environment
                    .room_at(slot.pos)
                    .map_or(StorageCondition::Ambient, |r| r.kind.ambient_condition());
                slot.storage_condition.stricter(room_cond)
            }
            SampleLocation::CarriedBy { worker_id } => {
                let Some(pos) = self.worker_idx(worker_id).map(|i| self.workers[i].pos) else {
                    return true;
                };
                self.environment
                    .room_at(pos)
                    .map_or(StorageCondition::Ambient, |r| r.kind.ambient_condition())
            }
            SampleLocation::StationOutput { station_id } => {
                let Some(pos) = self
                    .station_idx(station_id)
                    .map(|i| self.stations[i].footprint_pos)
                else {
                    return true;
                };
                self.environment
                    .room_at(pos)
                    .map_or(StorageCondition::Ambient, |r| r.kind.ambient_condition())
            }
        };
        !smp.storage_condition.is_satisfied_by(actual_cond)
    }

    pub(in crate::world) fn submit_batch_order(&mut self, order: BatchOrderDef) -> CommandOutcome {
        if self.batch_orders.iter().any(|o| o.id == order.id) {
            return CommandOutcome::Rejected {
                reason: RejectReason::DuplicateBatchOrder { order_id: order.id },
            };
        }
        let Some(sop) = self.sops.iter().find(|s| s.id == order.sop_id).cloned() else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownSop {
                    sop_id: order.sop_id,
                },
            };
        };
        for &sid in &order.samples {
            if self.sample_idx(sid).is_none() {
                return CommandOutcome::Rejected {
                    reason: RejectReason::UnknownSample { sample_id: sid },
                };
            }
        }
        let station_pairs: Vec<_> = self.stations.iter().map(|s| (s.id, s.archetype)).collect();
        let (_, graph_def, _) =
            match lower_batch_order(&sop, &order, &station_pairs, self.ids.next_task_id) {
                Ok(built) => built,
                Err(reason) => {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::InvalidTaskGraph { reason },
                    };
                }
            };
        let outcome = self.enqueue_task_graph(graph_def);
        if let CommandOutcome::TaskGraphEnqueued { ref task_ids, .. } = outcome {
            let root_task_id = task_ids.first().copied().unwrap_or(TaskId(0));
            self.batch_orders.push(BatchOrderRecord {
                id: order.id,
                name: order.name,
                sop_id: order.sop_id,
                root_task_id,
                samples: order.samples,
                submitted_tick: self.clock.ticks_game,
                release_tick: order.release_tick,
                due_tick: order.due_tick,
            });
        }
        outcome
    }
}
