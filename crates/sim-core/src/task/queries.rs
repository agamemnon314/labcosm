use super::precedence::{PrecedenceEdge, PrecedenceKind};
use super::{
    AtomicTaskSpec, CompositeStatus, SampleFlowSpec, TaskCostBreakdown, TaskGraph, TaskKind,
    TaskNode, TaskRecord, TaskStatus,
};
use crate::ids::{StationId, TaskId};
use crate::time::SimTick;
use std::collections::HashMap;

impl TaskNode {
    #[must_use]
    pub const fn id(&self) -> TaskId {
        match self {
            Self::Composite { id, .. } | Self::Atomic { id, .. } => *id,
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Composite { name, .. } | Self::Atomic { name, .. } => name,
        }
    }

    #[must_use]
    pub const fn parent_id(&self) -> Option<TaskId> {
        match self {
            Self::Composite { parent_id, .. } | Self::Atomic { parent_id, .. } => *parent_id,
        }
    }

    #[must_use]
    pub const fn is_composite(&self) -> bool {
        matches!(self, Self::Composite { .. })
    }

    #[must_use]
    pub const fn is_optional(&self) -> bool {
        match self {
            Self::Composite { optional, .. } | Self::Atomic { optional, .. } => *optional,
        }
    }

    #[must_use]
    pub fn is_skipped(&self) -> bool {
        match self {
            Self::Composite { status, .. } => matches!(status, CompositeStatus::Skipped),
            Self::Atomic { status, .. } => matches!(status, TaskStatus::Skipped),
        }
    }

    #[must_use]
    pub const fn atomic_status(&self) -> Option<&TaskStatus> {
        match self {
            Self::Atomic { status, .. } => Some(status),
            Self::Composite { .. } => None,
        }
    }

    #[must_use]
    pub const fn started_tick(&self) -> Option<SimTick> {
        match self {
            Self::Atomic { started_tick, .. } => *started_tick,
            Self::Composite { status, .. } => match status {
                CompositeStatus::Active { started_tick }
                | CompositeStatus::HoldingForEndGate { started_tick, .. }
                | CompositeStatus::Completed { started_tick, .. } => Some(*started_tick),
                _ => None,
            },
        }
    }

    #[must_use]
    pub const fn completed_tick(&self) -> Option<SimTick> {
        match self {
            Self::Atomic { completed_tick, .. } => *completed_tick,
            Self::Composite { status, .. } => match status {
                CompositeStatus::Completed { completed_tick, .. } => Some(*completed_tick),
                _ => None,
            },
        }
    }

    #[must_use]
    pub const fn estimated_end_tick(&self) -> Option<SimTick> {
        match self {
            Self::Atomic {
                estimated_end_tick, ..
            } => *estimated_end_tick,
            Self::Composite { .. } => None,
        }
    }

    #[must_use]
    pub fn effective_station(&self) -> Option<StationId> {
        match self {
            Self::Atomic {
                bound_station,
                spec,
                ..
            } => (*bound_station).or_else(|| spec.primary_station_hint()),
            Self::Composite { .. } => None,
        }
    }

    #[must_use]
    pub fn is_terminal(&self) -> bool {
        match self {
            Self::Atomic { status, .. } => matches!(
                status,
                TaskStatus::Completed { .. }
                    | TaskStatus::Cancelled { .. }
                    | TaskStatus::Expired { .. }
                    | TaskStatus::Skipped
            ),
            Self::Composite { status, .. } => matches!(
                status,
                CompositeStatus::Completed { .. }
                    | CompositeStatus::Cancelled { .. }
                    | CompositeStatus::Expired { .. }
                    | CompositeStatus::Skipped
            ),
        }
    }
}

impl TaskGraph {
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub(crate) fn index_of(&self, task_id: TaskId) -> Option<usize> {
        if self.index.is_synced(self.nodes.len(), self.edges.len()) {
            self.index.idx_of(task_id)
        } else {
            self.nodes.iter().position(|n| n.id() == task_id)
        }
    }

    #[must_use]
    pub(crate) fn get(&self, idx: usize) -> &TaskNode {
        &self.nodes[idx]
    }

    #[must_use]
    pub(crate) fn find_node(&self, task_id: TaskId) -> Option<&TaskNode> {
        self.index_of(task_id).map(|i| &self.nodes[i])
    }

    pub(crate) fn iter_nodes(&self) -> impl Iterator<Item = &TaskNode> {
        self.nodes.iter()
    }

    pub(crate) fn iter_edges(&self) -> impl Iterator<Item = &PrecedenceEdge> {
        self.edges.iter()
    }

    pub(crate) fn incoming_edges(
        &self,
        target_id: TaskId,
    ) -> impl Iterator<Item = &PrecedenceEdge> {
        let indexed = if self.index.is_synced(self.nodes.len(), self.edges.len()) {
            Some(self.index.incoming_indices(target_id))
        } else {
            None
        };
        IncomingEdgesIter {
            edges: &self.edges,
            indexed,
            target_id,
            pos: 0,
        }
    }

    #[must_use]
    pub(crate) fn ready_set(&self) -> &std::collections::BTreeSet<TaskId> {
        &self.ready_set
    }

    #[must_use]
    pub(crate) fn is_last_unfinished_child(&self, parent_id: TaskId, child_id: TaskId) -> bool {
        let Some(TaskNode::Composite { children, .. }) = self.find_node(parent_id) else {
            return false;
        };
        children.iter().all(|&cid| {
            cid == child_id
                || self
                    .find_node(cid)
                    .is_some_and(|n| n.completed_tick().is_some() || n.is_skipped())
        })
    }

    #[must_use]
    pub(crate) fn find_record(&self, task_id: TaskId) -> Option<TaskRecord> {
        let idx = self.index_of(task_id)?;
        self.to_record(idx)
    }

    #[must_use]
    pub(crate) fn to_record(&self, idx: usize) -> Option<TaskRecord> {
        let TaskNode::Atomic {
            id,
            parent_id,
            legacy_kind,
            spec,
            bound_station,
            assigned_worker,
            auto_claim,
            status,
            created_tick,
            cancel_requested,
            legacy_parent_task_id,
            ..
        } = &self.nodes[idx]
        else {
            return None;
        };
        let station_id = (*bound_station)
            .or_else(|| spec.primary_station_hint())
            .unwrap_or(StationId(0));
        let kind = legacy_kind.clone().unwrap_or_else(|| fallback_kind(spec));
        Some(TaskRecord {
            id: *id,
            station_id,
            kind,
            assigned_worker: *assigned_worker,
            auto_claim: *auto_claim,
            status: status.clone(),
            created_tick: *created_tick,
            cancel_requested: *cancel_requested,
            parent_task_id: legacy_parent_task_id.or(*parent_id),
        })
    }

    #[must_use]
    pub(crate) fn total_cost(&self) -> TaskCostBreakdown {
        let mut total = TaskCostBreakdown::default();
        for node in &self.nodes {
            if node.parent_id().is_none() {
                let c = match node {
                    TaskNode::Composite { accrued_cost, .. }
                    | TaskNode::Atomic { accrued_cost, .. } => accrued_cost,
                };
                total.add_assign(c);
            }
        }
        total
    }

    pub(super) fn sum_children_cost(&self, children: &[TaskId]) -> TaskCostBreakdown {
        let mut sum = TaskCostBreakdown::default();
        for cid in children {
            if let Some(child) = self.find_node(*cid) {
                let c = match child {
                    TaskNode::Composite { accrued_cost, .. }
                    | TaskNode::Atomic { accrued_cost, .. } => accrued_cost,
                };
                sum.add_assign(c);
            }
        }
        sum
    }

    pub(super) fn compute_composite_status(
        &self,
        children: &[TaskId],
        id_to_idx: &HashMap<TaskId, usize>,
        prev_status: CompositeStatus,
        now: SimTick,
    ) -> CompositeStatus {
        let mut min_start: Option<SimTick> = None;
        let mut max_end: Option<SimTick> = None;
        let mut any_started = false;
        let mut all_completed_or_skipped = true;
        let mut any_cancelled = false;
        let mut expired_info: Option<(SimTick, TaskId, PrecedenceKind)> = None;

        for cid in children {
            let cnode = &self.nodes[id_to_idx[cid]];
            if cnode.is_skipped() {
                continue;
            }
            if let Some(s) = cnode.started_tick() {
                any_started = true;
                min_start = Some(min_start.map_or(s, |cur_min| cur_min.min(s)));
            }
            if let Some(e) = cnode.completed_tick() {
                max_end = Some(max_end.map_or(e, |cur_max| cur_max.max(e)));
            } else {
                all_completed_or_skipped = false;
            }
            match cnode {
                TaskNode::Atomic {
                    status: TaskStatus::Cancelled { .. },
                    ..
                }
                | TaskNode::Composite {
                    status: CompositeStatus::Cancelled { .. },
                    ..
                } => any_cancelled = true,
                TaskNode::Atomic {
                    status:
                        TaskStatus::Expired {
                            expired_tick,
                            predecessor,
                            kind,
                        },
                    ..
                }
                | TaskNode::Composite {
                    status:
                        CompositeStatus::Expired {
                            expired_tick,
                            predecessor,
                            kind,
                        },
                    ..
                } if expired_info.is_none() => {
                    expired_info = Some((*expired_tick, *predecessor, *kind));
                }
                _ => {}
            }
        }

        if all_completed_or_skipped {
            CompositeStatus::Completed {
                started_tick: min_start.unwrap_or(now),
                completed_tick: max_end.unwrap_or(now),
            }
        } else if let Some((expired_tick, predecessor, kind)) = expired_info {
            CompositeStatus::Expired {
                expired_tick,
                predecessor,
                kind,
            }
        } else if any_cancelled
            && children
                .iter()
                .all(|cid| self.nodes[id_to_idx[cid]].is_terminal())
        {
            CompositeStatus::Cancelled {
                cancelled_tick: now,
            }
        } else if any_started {
            CompositeStatus::Active {
                started_tick: min_start.unwrap_or(now),
            }
        } else {
            prev_status
        }
    }
}

struct IncomingEdgesIter<'a> {
    edges: &'a [PrecedenceEdge],
    indexed: Option<&'a [usize]>,
    target_id: TaskId,
    pos: usize,
}

impl<'a> Iterator for IncomingEdgesIter<'a> {
    type Item = &'a PrecedenceEdge;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(indices) = self.indexed {
            let idx = *indices.get(self.pos)?;
            self.pos += 1;
            self.edges.get(idx)
        } else {
            while let Some(e) = self.edges.get(self.pos) {
                self.pos += 1;
                if e.to == self.target_id {
                    return Some(e);
                }
            }
            None
        }
    }
}

fn fallback_kind(spec: &AtomicTaskSpec) -> TaskKind {
    match &spec.material.sample_flow {
        SampleFlowSpec::Single {
            sample_id,
            source_station,
            followup,
        } => TaskKind::SampleProcess {
            sample_id: *sample_id,
            load_ticks: spec.time.work_ticks,
            auto_ticks: spec.time.auto_ticks,
            unload_ticks: spec.time.unload_ticks,
            reagent_cost: spec.material.consumes.iter().map(|r| r.amount).sum(),
            source_station: *source_station,
            followup: followup.clone(),
        },
        SampleFlowSpec::None if spec.time.auto_ticks > 0 => TaskKind::AutonomousSelfCheck {
            setup_ticks: spec.time.work_ticks,
            auto_ticks: spec.time.auto_ticks,
        },
        SampleFlowSpec::None => TaskKind::ManualCheck {
            duration_ticks: spec.time.work_ticks.max(1),
        },
    }
}
