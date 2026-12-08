use super::{ScenarioDef, ScenarioError};
use crate::GridPos;
use crate::ids::{ReagentId, SampleId, StationId, WorkerId};
use crate::task::{
    BatchProcessMode, FacilityTarget, SampleFlowSpec, TaskNodeDef, build_from_task_graph_def,
};
use std::collections::{HashMap, HashSet};

impl ScenarioDef {
    pub(super) fn validate_reagent_catalog(
        &self,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<HashSet<ReagentId>, ScenarioError> {
        let mut reagent_ids = HashSet::new();
        if self.reagent.is_some() {
            reagent_ids.insert(ReagentId(1));
        }
        for reag in &self.reagents {
            if !reagent_ids.insert(reag.id) {
                return Err(ScenarioError::DuplicateReagentId {
                    reagent_id: reag.id,
                });
            }
            if !self.room.contains(reag.stock_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                    room: self.room,
                });
            }
            if !self.room.contains(reag.interaction_pos) {
                return Err(ScenarioError::OutOfBounds {
                    label: "reagent interaction",
                    pos: reag.interaction_pos,
                    room: self.room,
                });
            }
            if self.obstacles.contains(&reag.stock_pos)
                || station_footprints.contains(&reag.stock_pos)
            {
                return Err(ScenarioError::EntityOnObstacle {
                    label: "reagent stock",
                    pos: reag.stock_pos,
                });
            }
        }
        Ok(reagent_ids)
    }

    pub(super) fn validate_task_graph(
        &self,
        station_ids: &HashSet<StationId>,
        station_footprints: &HashSet<GridPos>,
        worker_ids: &HashSet<WorkerId>,
        sample_ids: &HashSet<SampleId>,
        reagent_ids: &HashSet<ReagentId>,
    ) -> Result<(), ScenarioError> {
        let Some(graph) = &self.task_graph else {
            return Ok(());
        };
        let station_map: HashMap<StationId, &crate::scenario::StationDef> =
            std::iter::once(&self.station)
                .chain(self.extra_stations.iter())
                .map(|s| (s.id, s))
                .collect();
        for node in &graph.nodes {
            let TaskNodeDef::Atomic {
                id,
                spec,
                assigned_worker,
                ..
            } = node
            else {
                continue;
            };
            if let Some(wid) = assigned_worker
                && !worker_ids.contains(wid)
            {
                return Err(ScenarioError::UnknownAssignedWorker { worker_id: *wid });
            }
            self.validate_atomic_facility(&spec.facility.target, station_ids, station_footprints)?;
            self.validate_atomic_batch(*id, spec, &station_map)?;
            if spec.personnel.worker_count > 1 {
                return Err(ScenarioError::InvalidTaskGraph {
                    reason: "worker_count > 1 multi-worker cooperative tasks are deferred to S12"
                        .to_owned(),
                });
            }
            if spec.time.work_ticks == 0
                && !(spec.personnel.worker_count == 0 && spec.time.auto_ticks > 0)
            {
                return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
            }
            for r in spec
                .material
                .consumes
                .iter()
                .chain(spec.material.produces.iter())
            {
                if !reagent_ids.contains(&r.reagent_id) {
                    return Err(ScenarioError::UnknownTaskReagent {
                        reagent_id: r.reagent_id,
                    });
                }
            }
            if let SampleFlowSpec::Single {
                sample_id,
                followup,
                ..
            } = &spec.material.sample_flow
            {
                if !sample_ids.contains(sample_id) {
                    return Err(ScenarioError::UnknownTaskSample {
                        sample_id: *sample_id,
                    });
                }
                if let Some(f) = followup {
                    if !station_ids.contains(&f.station_id) {
                        return Err(ScenarioError::UnknownTaskStation {
                            station_id: f.station_id,
                        });
                    }
                    if f.load_ticks == 0 || f.auto_ticks == 0 || f.unload_ticks == 0 {
                        return Err(ScenarioError::InvalidDuration { duration_ticks: 0 });
                    }
                }
            }
        }
        build_from_task_graph_def(graph.clone()).map_err(|err| {
            ScenarioError::InvalidTaskGraph {
                reason: err.to_string(),
            }
        })?;
        Ok(())
    }

    fn validate_atomic_facility(
        &self,
        target: &FacilityTarget,
        station_ids: &HashSet<StationId>,
        station_footprints: &HashSet<GridPos>,
    ) -> Result<(), ScenarioError> {
        match target {
            FacilityTarget::Unbound {
                work_pos: Some(pos),
            } => {
                if !self.room.contains(*pos) {
                    return Err(ScenarioError::OutOfBounds {
                        label: "unbound task position",
                        pos: *pos,
                        room: self.room,
                    });
                }
                if self.obstacles.contains(pos) || station_footprints.contains(pos) {
                    return Err(ScenarioError::EntityOnObstacle {
                        label: "unbound task position",
                        pos: *pos,
                    });
                }
            }
            FacilityTarget::Unbound { work_pos: None } => {}
            FacilityTarget::Station { station_id } => {
                if !station_ids.contains(station_id) {
                    return Err(ScenarioError::UnknownTaskStation {
                        station_id: *station_id,
                    });
                }
            }
            FacilityTarget::CandidateStations { station_ids: pool } => {
                if pool.is_empty() {
                    return Err(ScenarioError::InvalidTaskGraph {
                        reason: "candidate_stations pool cannot be empty".to_owned(),
                    });
                }
                for sid in pool {
                    if !station_ids.contains(sid) {
                        return Err(ScenarioError::UnknownTaskStation { station_id: *sid });
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_atomic_batch(
        &self,
        task_id: crate::ids::TaskId,
        spec: &crate::task::AtomicTaskSpec,
        station_map: &HashMap<StationId, &crate::scenario::StationDef>,
    ) -> Result<(), ScenarioError> {
        let b = &spec.facility.batch;
        if b.units == 0 {
            return Err(ScenarioError::InvalidTaskGraph {
                reason: format!("task {task_id} batch units must be >= 1"),
            });
        }
        if b.min_batch_units < b.units {
            return Err(ScenarioError::InvalidTaskGraph {
                reason: format!(
                    "task {task_id} min_batch_units ({}) < units ({})",
                    b.min_batch_units, b.units
                ),
            });
        }
        for sid in spec.candidate_stations() {
            if let Some(st) = station_map.get(sid)
                && !matches!(st.batch_spec.mode, BatchProcessMode::Single)
                && b.min_batch_units > st.batch_spec.capacity_units
            {
                return Err(ScenarioError::InvalidTaskGraph {
                    reason: format!(
                        "task {task_id} min_batch_units ({}) exceeds station {sid} capacity ({})",
                        b.min_batch_units, st.batch_spec.capacity_units
                    ),
                });
            }
        }
        Ok(())
    }
}
