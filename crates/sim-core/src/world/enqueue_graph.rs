use super::{CommandOutcome, RejectReason, World};
use crate::ids::{ReagentId, TaskId, WorkerId};
use crate::task::{
    FacilityTarget, SampleFlowSpec, TaskGraphDef, TaskNodeDef, nodes_from_graph_def,
};
use std::collections::BTreeMap;

impl World {
    pub(in crate::world) fn enqueue_task_graph(&mut self, graph: TaskGraphDef) -> CommandOutcome {
        if graph.nodes.is_empty() {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidTaskGraph {
                    reason: "task graph cannot be empty".to_owned(),
                },
            };
        }
        if let Err(reason) = self.validate_runtime_graph_refs(&graph) {
            return CommandOutcome::Rejected { reason };
        }

        let mut id_remap = BTreeMap::new();
        let mut allocated = Vec::with_capacity(graph.nodes.len());
        for node in &graph.nodes {
            let raw_id = match node {
                TaskNodeDef::Composite { id, .. } | TaskNodeDef::Atomic { id, .. } => *id,
            };
            if id_remap.contains_key(&raw_id) {
                return CommandOutcome::Rejected {
                    reason: RejectReason::InvalidTaskGraph {
                        reason: format!("duplicate node id {raw_id} in submitted TaskGraph"),
                    },
                };
            }
            let fresh = TaskId(self.ids.next_task_id.saturating_add(allocated.len() as u64));
            id_remap.insert(raw_id, fresh);
            allocated.push(fresh);
        }

        let now = self.clock.ticks_game;
        let (new_nodes, new_edges) = nodes_from_graph_def(graph, now, Some(&id_remap));
        let mut cloned_tasks = self.expect_wf().tasks.clone();
        if let Err(err) = cloned_tasks.try_merge_subgraph(new_nodes, new_edges) {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidTaskGraph {
                    reason: err.to_string(),
                },
            };
        }

        for _ in 0..allocated.len() {
            let _ = self.ids.alloc_task_id();
        }
        self.expect_wf_mut().tasks = cloned_tasks;
        self.logs.record(
            now,
            "task_graph_enqueued",
            format!("新增任务图（{} 个节点）", allocated.len()),
        );
        let started_jobs = self.arbitrate_work(now);
        CommandOutcome::TaskGraphEnqueued {
            task_ids: allocated,
            started_jobs,
        }
    }

    fn validate_runtime_graph_refs(&self, graph: &TaskGraphDef) -> Result<(), RejectReason> {
        for node in &graph.nodes {
            let TaskNodeDef::Atomic {
                spec,
                assigned_worker,
                ..
            } = node
            else {
                continue;
            };
            self.validate_runtime_atomic_node(spec, *assigned_worker)?;
        }
        Ok(())
    }

    fn validate_runtime_atomic_node(
        &self,
        spec: &crate::task::AtomicTaskSpec,
        assigned_worker: Option<WorkerId>,
    ) -> Result<(), RejectReason> {
        if let Some(wid) = assigned_worker
            && self.worker_idx(wid).is_none()
        {
            return Err(RejectReason::UnknownWorker { worker_id: wid });
        }
        match &spec.facility.target {
            FacilityTarget::Unbound { work_pos: Some(p) } => {
                if !self.room.contains(*p)
                    || self.obstacles.contains(p)
                    || self.stations.iter().any(|s| s.footprint_pos == *p)
                {
                    return Err(RejectReason::InvalidTaskGraph {
                        reason: format!(
                            "unbound work_pos ({},{}) is blocked or out of bounds",
                            p.x, p.y
                        ),
                    });
                }
            }
            FacilityTarget::Unbound { work_pos: None } => {}
            FacilityTarget::Station { station_id } => {
                if self.station_idx(*station_id).is_none() {
                    return Err(RejectReason::UnknownStation {
                        station_id: *station_id,
                    });
                }
            }
            FacilityTarget::CandidateStations { station_ids } => {
                if station_ids.is_empty() {
                    return Err(RejectReason::InvalidTaskGraph {
                        reason: "candidate_stations pool cannot be empty".to_owned(),
                    });
                }
                for &sid in station_ids {
                    if self.station_idx(sid).is_none() {
                        return Err(RejectReason::UnknownStation { station_id: sid });
                    }
                }
            }
        }
        self.validate_runtime_coop_and_material(spec)
    }

    fn validate_runtime_coop_and_material(
        &self,
        spec: &crate::task::AtomicTaskSpec,
    ) -> Result<(), RejectReason> {
        if spec.personnel.worker_count > 1 {
            if usize::from(spec.personnel.worker_count) > self.workers.len() {
                return Err(RejectReason::InvalidTaskGraph {
                    reason: format!(
                        "cooperative task requires worker_count={} > workers {}",
                        spec.personnel.worker_count,
                        self.workers.len()
                    ),
                });
            }
            if !matches!(spec.material.sample_flow, SampleFlowSpec::None) {
                return Err(RejectReason::InvalidTaskGraph {
                    reason: "cooperative task (worker_count > 1) cannot carry Single sample flow"
                        .to_owned(),
                });
            }
            if spec.facility.role == crate::task::FacilityRole::Process
                && spec
                    .candidate_stations()
                    .iter()
                    .any(|&sid| self.is_batch_station(sid))
            {
                return Err(RejectReason::InvalidTaskGraph {
                    reason:
                        "cooperative task (worker_count > 1) cannot target batch Process station"
                            .to_owned(),
                });
            }
        }
        if spec.time.work_ticks == 0
            && !(spec.personnel.worker_count == 0 && spec.time.auto_ticks > 0)
        {
            return Err(RejectReason::InvalidDuration { duration_ticks: 0 });
        }
        for item in spec
            .material
            .consumes
            .iter()
            .chain(spec.material.produces.iter())
        {
            if !self.reagents.contains_key(&item.reagent_id) {
                return Err(RejectReason::UnknownReagent {
                    reagent_id: item.reagent_id,
                });
            }
        }
        if let SampleFlowSpec::Single {
            sample_id,
            followup,
            ..
        } = &spec.material.sample_flow
        {
            if self.sample_idx(*sample_id).is_none() {
                return Err(RejectReason::UnknownSample {
                    sample_id: *sample_id,
                });
            }
            if let Some(f) = followup {
                if self.station_idx(f.station_id).is_none() {
                    return Err(RejectReason::UnknownStation {
                        station_id: f.station_id,
                    });
                }
                if f.load_ticks == 0 || f.auto_ticks == 0 || f.unload_ticks == 0 {
                    return Err(RejectReason::InvalidDuration { duration_ticks: 0 });
                }
            }
        }
        Ok(())
    }

    pub(in crate::world) fn restock_typed_reagent(
        &mut self,
        reagent_id: ReagentId,
        amount: u32,
    ) -> CommandOutcome {
        if amount == 0 {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let Some(reag) = self.reagents.get_mut(&reagent_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownReagent { reagent_id },
            };
        };
        if reag.try_restock(amount).is_err() {
            return CommandOutcome::Rejected {
                reason: RejectReason::InvalidAmount { amount },
            };
        }
        let in_stock = reag.in_stock;
        let reservable = reag.reservable();
        let name = reag.name.clone();
        let now = self.clock.ticks_game;
        self.logs.record(
            now,
            "reagent_restock",
            format!(
                "试剂补货 +{amount} 份 {name}（{reagent_id}，在库 {in_stock}，可预约 {reservable}）"
            ),
        );
        if self.has_workflow() {
            self.arbitrate_work(now);
        }
        CommandOutcome::ReagentRestocked {
            amount,
            in_stock,
            reservable,
        }
    }
}
