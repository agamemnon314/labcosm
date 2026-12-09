use super::{ScenarioDef, ScenarioError};
use crate::GridPos;
use crate::catalog::StorageCondition;
use crate::ids::{BatchOrderId, ReagentId, SampleId, StationId, WorkerId};
use crate::task::{
    TaskNodeDef, build_from_task_graph_def, lower_batch_order, validate_sop_catalog,
};
use std::collections::{HashMap, HashSet};

impl super::PhysicalScenarioDef {
    pub(super) fn validate_thermal_samples(&self) -> Result<(), ScenarioError> {
        for smp in &self.samples {
            if let Some(limit) = smp.max_ambient_exposure_ticks {
                if limit == 0 {
                    return Err(ScenarioError::InvalidAmbientExposure {
                        sample_id: smp.id,
                        reason: "max_ambient_exposure_ticks must be >= 1".to_owned(),
                    });
                }
                if smp.storage_condition == StorageCondition::Ambient {
                    return Err(ScenarioError::InvalidAmbientExposure {
                        sample_id: smp.id,
                        reason: "Ambient samples cannot set max_ambient_exposure_ticks".to_owned(),
                    });
                }
            }
        }
        Ok(())
    }
}
impl ScenarioDef {
    pub(super) fn validate_sops_and_orders(
        &self,
        station_ids: &HashSet<StationId>,
        station_footprints: &HashSet<GridPos>,
        worker_ids: &HashSet<WorkerId>,
        sample_ids: &HashSet<SampleId>,
        reagent_ids: &HashSet<ReagentId>,
    ) -> Result<(), ScenarioError> {
        if self.sops.is_empty() && self.batch_orders.is_empty() {
            return Ok(());
        }
        validate_sop_catalog(&self.sops)
            .map_err(|reason| ScenarioError::InvalidSopOrOrder { reason })?;

        let station_pairs: Vec<_> = std::iter::once(&self.station)
            .chain(self.extra_stations.iter())
            .map(|s| (s.id, s.archetype))
            .collect();
        let station_map: HashMap<StationId, &crate::scenario::StationDef> =
            std::iter::once(&self.station)
                .chain(self.extra_stations.iter())
                .map(|s| (s.id, s))
                .collect();

        let mut seen_orders: HashSet<BatchOrderId> = HashSet::new();
        let mut combined = self.task_graph.clone().unwrap_or_default();
        let mut next_tid = combined
            .nodes
            .iter()
            .map(|n| match n {
                TaskNodeDef::Composite { id, .. } | TaskNodeDef::Atomic { id, .. } => id.0,
            })
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);

        for order in &self.batch_orders {
            if !seen_orders.insert(order.id) {
                return Err(ScenarioError::InvalidSopOrOrder {
                    reason: format!("duplicate batch order id {}", order.id),
                });
            }
            let sop = self
                .sops
                .iter()
                .find(|s| s.id == order.sop_id)
                .ok_or_else(|| ScenarioError::InvalidSopOrOrder {
                    reason: format!("order {} references unknown {}", order.id, order.sop_id),
                })?;
            let (_, sub, next_after) = lower_batch_order(sop, order, &station_pairs, next_tid)
                .map_err(|reason| ScenarioError::InvalidSopOrOrder { reason })?;
            next_tid = next_after;
            for node in &sub.nodes {
                if let TaskNodeDef::Atomic {
                    id,
                    spec,
                    assigned_worker,
                    ..
                } = node
                {
                    self.validate_atomic_node(
                        *id,
                        spec,
                        *assigned_worker,
                        station_ids,
                        station_footprints,
                        &station_map,
                        worker_ids,
                        sample_ids,
                        reagent_ids,
                    )?;
                }
            }
            combined.nodes.extend(sub.nodes);
            combined.edges.extend(sub.edges);
        }

        if !combined.nodes.is_empty() {
            build_from_task_graph_def(combined).map_err(|err| {
                ScenarioError::InvalidSopOrOrder {
                    reason: err.to_string(),
                }
            })?;
        }
        Ok(())
    }
}
