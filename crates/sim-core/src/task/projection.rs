use super::precedence::PrecedenceKind;
use super::{CompositeStatus, TaskCostBreakdown, TaskGraph, TaskNode, TaskRecord};
use crate::ids::{StationId, TaskId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};

/// Read-only hierarchical composite node projection in [`TaskGraphView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositeTaskView {
    pub id: TaskId,
    pub name: String,
    pub parent_id: Option<TaskId>,
    pub children: Vec<TaskId>,
    pub optional: bool,
    pub status: CompositeStatus,
    pub accrued_cost: TaskCostBreakdown,
}

/// Read-only node projection in [`TaskGraphView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "node_kind", rename_all = "snake_case")]
pub enum TaskNodeView {
    Composite {
        id: TaskId,
        name: String,
        parent_id: Option<TaskId>,
        children: Vec<TaskId>,
        status: CompositeStatus,
        started_tick: Option<SimTick>,
        completed_tick: Option<SimTick>,
        accrued_cost: TaskCostBreakdown,
    },
    Atomic {
        id: TaskId,
        name: String,
        parent_id: Option<TaskId>,
        bound_station: Option<StationId>,
        status: super::TaskStatus,
        started_tick: Option<SimTick>,
        completed_tick: Option<SimTick>,
        #[serde(default)]
        work_progress_ticks: u64,
        release_tick: SimTick,
        due_tick: Option<SimTick>,
        accrued_cost: TaskCostBreakdown,
    },
}

/// Read-only edge projection in [`TaskGraphView`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrecedenceEdgeView {
    pub from: TaskId,
    pub to: TaskId,
    pub kind: PrecedenceKind,
    pub min_lag: i64,
    pub max_lag: Option<i64>,
}

/// Read-only hierarchical graph projection in [`crate::WorldView`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskGraphView {
    pub nodes: Vec<TaskNodeView>,
    pub edges: Vec<PrecedenceEdgeView>,
    pub total_cost_milli: i64,
    pub cost_breakdown: TaskCostBreakdown,
}

impl TaskGraph {
    #[must_use]
    pub(crate) fn project_legacy_records(&self) -> Vec<TaskRecord> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, _)| self.to_record(idx))
            .collect()
    }

    #[must_use]
    pub(crate) fn project_graph_view(&self) -> TaskGraphView {
        let nodes = self
            .iter_nodes()
            .map(|n| match n {
                TaskNode::Composite {
                    id,
                    name,
                    parent_id,
                    children,
                    status,
                    accrued_cost,
                    ..
                } => TaskNodeView::Composite {
                    id: *id,
                    name: name.clone(),
                    parent_id: *parent_id,
                    children: children.clone(),
                    status: status.clone(),
                    started_tick: n.started_tick(),
                    completed_tick: n.completed_tick(),
                    accrued_cost: accrued_cost.clone(),
                },
                TaskNode::Atomic {
                    id,
                    name,
                    parent_id,
                    spec,
                    status,
                    started_tick,
                    completed_tick,
                    work_progress_ticks,
                    accrued_cost,
                    ..
                } => TaskNodeView::Atomic {
                    id: *id,
                    name: name.clone(),
                    parent_id: *parent_id,
                    bound_station: n.effective_station(),
                    status: status.clone(),
                    started_tick: *started_tick,
                    completed_tick: *completed_tick,
                    work_progress_ticks: *work_progress_ticks,
                    release_tick: spec.time.release_tick,
                    due_tick: spec.time.due_tick,
                    accrued_cost: accrued_cost.clone(),
                },
            })
            .collect();
        let edges = self
            .iter_edges()
            .map(|e| PrecedenceEdgeView {
                from: e.from,
                to: e.to,
                kind: e.kind,
                min_lag: e.min_lag,
                max_lag: e.max_lag,
            })
            .collect();
        let cost_breakdown = self.total_cost();
        let total_cost_milli = cost_breakdown.total_milli();
        TaskGraphView {
            nodes,
            edges,
            total_cost_milli,
            cost_breakdown,
        }
    }
}
