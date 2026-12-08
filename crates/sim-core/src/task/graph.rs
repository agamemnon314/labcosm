use super::precedence::{PrecedenceEdge, PrecedenceKind, StnError, validate_graph_stn};
use super::{CancelStage, CompositeStatus, TaskCostBreakdown, TaskNode, TaskStatus};
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Single authoritative writer for all task graph nodes, hierarchy rollups, and accrued costs (`R2`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskGraph {
    pub(super) nodes: Vec<TaskNode>,
    #[serde(default)]
    pub(super) edges: Vec<PrecedenceEdge>,
}

impl TaskGraph {
    pub(crate) fn from_validated(nodes: Vec<TaskNode>, edges: Vec<PrecedenceEdge>) -> Self {
        Self { nodes, edges }
    }

    pub(crate) fn push_node(&mut self, node: TaskNode) {
        self.nodes.push(node);
    }

    pub(crate) fn push_edge(&mut self, edge: PrecedenceEdge) {
        self.edges.push(edge);
    }

    pub(crate) fn try_merge_subgraph(
        &mut self,
        new_nodes: Vec<TaskNode>,
        new_edges: Vec<PrecedenceEdge>,
    ) -> Result<(), StnError> {
        let mut combined_nodes = self.nodes.clone();
        combined_nodes.extend(new_nodes);
        let mut combined_edges = self.edges.clone();
        combined_edges.extend(new_edges);
        validate_graph_stn(&combined_nodes, &combined_edges)?;
        self.nodes = combined_nodes;
        self.edges = combined_edges;
        Ok(())
    }

    pub(crate) fn validate_stn(&self) -> Result<(), StnError> {
        validate_graph_stn(&self.nodes, &self.edges)
    }

    pub(crate) fn mark_in_progress(
        &mut self,
        idx: usize,
        worker_id: WorkerId,
        job_id: JobId,
        bound_station: Option<StationId>,
        start_penalty_milli: i64,
        started_tick: SimTick,
    ) {
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                spec,
                bound_station: bs,
                status,
                started_tick: st_tick,
                estimated_end_tick,
                accrued_cost,
                ..
            } => {
                debug_assert!(
                    matches!(
                        status,
                        TaskStatus::Pending | TaskStatus::AwaitingUnload { .. }
                    ),
                    "invalid transition to InProgress from {:?}",
                    status
                );
                if st_tick.is_none() {
                    *st_tick = Some(started_tick);
                    accrued_cost.fixed_cost_milli = accrued_cost
                        .fixed_cost_milli
                        .saturating_add(spec.cost.fixed_cost_milli);
                    accrued_cost.window_penalty_milli = accrued_cost
                        .window_penalty_milli
                        .saturating_add(start_penalty_milli);
                }
                if bound_station.is_some() {
                    *bs = bound_station;
                }
                if matches!(status, TaskStatus::Pending) {
                    *estimated_end_tick = Some(SimTick(
                        started_tick.0.saturating_add(spec.nominal_min_duration()),
                    ));
                }
                *status = TaskStatus::InProgress {
                    worker_id,
                    job_id,
                    started_tick,
                };
                *parent_id
            }
            TaskNode::Composite { .. } => unreachable!("composite cannot be InProgress"),
        };
        if let Some(pid) = parent_id {
            self.rollup_ancestors(pid, started_tick);
        }
    }

    pub(crate) fn mark_autonomous(
        &mut self,
        idx: usize,
        started_by: WorkerId,
        setup_job_id: JobId,
        bound_station: Option<StationId>,
        auto_started_tick: SimTick,
        expected_end_tick: SimTick,
    ) {
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                spec,
                bound_station: bs,
                status,
                started_tick: st_tick,
                estimated_end_tick,
                accrued_cost,
                ..
            } => {
                debug_assert!(
                    matches!(status, TaskStatus::InProgress { .. } | TaskStatus::Pending),
                    "invalid transition to AutonomousRunning from {:?}",
                    status
                );
                if st_tick.is_none() {
                    *st_tick = Some(auto_started_tick);
                    accrued_cost.fixed_cost_milli = accrued_cost
                        .fixed_cost_milli
                        .saturating_add(spec.cost.fixed_cost_milli);
                }
                if bound_station.is_some() {
                    *bs = bound_station;
                }
                *estimated_end_tick = Some(expected_end_tick);
                *status = TaskStatus::AutonomousRunning {
                    started_by,
                    setup_job_id,
                    auto_started_tick,
                };
                *parent_id
            }
            TaskNode::Composite { .. } => unreachable!("composite cannot be AutonomousRunning"),
        };
        if let Some(pid) = parent_id {
            self.rollup_ancestors(pid, auto_started_tick);
        }
    }

    pub(crate) fn mark_holding_end_gate(
        &mut self,
        idx: usize,
        station_id: Option<StationId>,
        worker_id: Option<WorkerId>,
        job_id: Option<JobId>,
        since_tick: SimTick,
    ) {
        if let TaskNode::Atomic {
            status,
            estimated_end_tick,
            ..
        } = &mut self.nodes[idx]
        {
            debug_assert!(
                matches!(
                    status,
                    TaskStatus::InProgress { .. } | TaskStatus::AutonomousRunning { .. }
                ),
                "invalid transition to HoldingForEndGate from {:?}",
                status
            );
            *estimated_end_tick = None;
            *status = TaskStatus::HoldingForEndGate {
                station_id,
                worker_id,
                job_id,
                since_tick,
            };
        }
    }

    pub(crate) fn mark_awaiting_unload(
        &mut self,
        idx: usize,
        station_id: StationId,
        sample_id: SampleId,
        ready_tick: SimTick,
    ) {
        if let TaskNode::Atomic {
            status,
            estimated_end_tick,
            ..
        } = &mut self.nodes[idx]
        {
            debug_assert!(
                matches!(
                    status,
                    TaskStatus::AutonomousRunning { .. } | TaskStatus::HoldingForEndGate { .. }
                ),
                "invalid transition to AwaitingUnload from {:?}",
                status
            );
            *estimated_end_tick = None;
            *status = TaskStatus::AwaitingUnload {
                station_id,
                sample_id,
                ready_tick,
            };
        }
    }

    pub(crate) fn request_cancel(&mut self, idx: usize, stage: CancelStage) {
        if let TaskNode::Atomic {
            status,
            cancel_requested,
            ..
        } = &mut self.nodes[idx]
        {
            debug_assert!(
                !matches!(
                    status,
                    TaskStatus::Completed { .. }
                        | TaskStatus::Cancelled { .. }
                        | TaskStatus::Expired { .. }
                ),
                "cannot transition terminal status {:?} to Cancelling",
                status
            );
            *cancel_requested = true;
            *status = TaskStatus::Cancelling { stage };
        }
    }

    pub(crate) fn mark_completed(
        &mut self,
        idx: usize,
        worker_id: WorkerId,
        job_id: JobId,
        end_penalty_milli: i64,
        completed_tick: SimTick,
    ) {
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                spec,
                status,
                completed_tick: ct,
                estimated_end_tick,
                accrued_cost,
                ..
            } => {
                debug_assert!(
                    matches!(
                        status,
                        TaskStatus::InProgress { .. }
                            | TaskStatus::AutonomousRunning { .. }
                            | TaskStatus::HoldingForEndGate { .. }
                    ),
                    "invalid transition to Completed from {:?}",
                    status
                );
                if let Some(due) = spec.time.due_tick
                    && completed_tick > due
                {
                    let late = (completed_tick.0 - due.0) as i64;
                    accrued_cost.tardiness_cost_milli =
                        accrued_cost.tardiness_cost_milli.saturating_add(
                            late.saturating_mul(spec.cost.tardiness_penalty_milli_per_tick),
                        );
                }
                accrued_cost.window_penalty_milli = accrued_cost
                    .window_penalty_milli
                    .saturating_add(end_penalty_milli);
                *ct = Some(completed_tick);
                *estimated_end_tick = None;
                *status = TaskStatus::Completed {
                    worker_id,
                    job_id,
                    completed_tick,
                };
                *parent_id
            }
            TaskNode::Composite { .. } => unreachable!("composite uses rollup"),
        };
        if let Some(pid) = parent_id {
            self.rollup_ancestors(pid, completed_tick);
        }
    }

    pub(crate) fn mark_cancelled(&mut self, idx: usize, cancelled_tick: SimTick) {
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                status,
                estimated_end_tick,
                ..
            } => {
                debug_assert!(
                    matches!(
                        status,
                        TaskStatus::Pending
                            | TaskStatus::InProgress { .. }
                            | TaskStatus::HoldingForEndGate { .. }
                            | TaskStatus::Cancelling { .. }
                    ),
                    "invalid transition to Cancelled from {:?}",
                    status
                );
                *estimated_end_tick = None;
                *status = TaskStatus::Cancelled { cancelled_tick };
                *parent_id
            }
            TaskNode::Composite { .. } => unreachable!("composite uses rollup"),
        };
        if let Some(pid) = parent_id {
            self.rollup_ancestors(pid, cancelled_tick);
        }
    }

    pub(crate) fn mark_expired(
        &mut self,
        idx: usize,
        predecessor: TaskId,
        kind: PrecedenceKind,
        expired_tick: SimTick,
    ) {
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                status,
                estimated_end_tick,
                ..
            } => {
                *estimated_end_tick = None;
                *status = TaskStatus::Expired {
                    expired_tick,
                    predecessor,
                    kind,
                };
                *parent_id
            }
            TaskNode::Composite { .. } => return,
        };
        if let Some(pid) = parent_id {
            self.rollup_ancestors(pid, expired_tick);
        }
    }

    pub(crate) fn accrue_tick_costs(
        &mut self,
        task_id: TaskId,
        facility_busy: bool,
        labor_busy: bool,
    ) {
        let Some(idx) = self.index_of(task_id) else {
            return;
        };
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                spec,
                accrued_cost,
                ..
            } => {
                if facility_busy {
                    accrued_cost.facility_cost_milli = accrued_cost
                        .facility_cost_milli
                        .saturating_add(spec.cost.facility_rate_milli_per_tick);
                }
                if labor_busy {
                    accrued_cost.labor_cost_milli = accrued_cost
                        .labor_cost_milli
                        .saturating_add(spec.cost.labor_rate_milli_per_tick);
                }
                *parent_id
            }
            TaskNode::Composite { .. } => return,
        };
        if let Some(pid) = parent_id {
            self.refresh_ancestor_costs(pid);
        }
    }

    pub(crate) fn record_material_cost(&mut self, task_id: TaskId, amount_milli: i64) {
        if amount_milli == 0 {
            return;
        }
        let Some(idx) = self.index_of(task_id) else {
            return;
        };
        let parent_id = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                parent_id,
                accrued_cost,
                ..
            } => {
                accrued_cost.material_cost_milli = accrued_cost
                    .material_cost_milli
                    .saturating_add(amount_milli);
                *parent_id
            }
            TaskNode::Composite { .. } => return,
        };
        if let Some(pid) = parent_id {
            self.refresh_ancestor_costs(pid);
        }
    }

    fn refresh_ancestor_costs(&mut self, start_parent: TaskId) {
        let mut cur = Some(start_parent);
        while let Some(pid) = cur {
            let Some(p_idx) = self.index_of(pid) else {
                break;
            };
            let (children, next_parent) = match &self.nodes[p_idx] {
                TaskNode::Composite {
                    children,
                    parent_id,
                    ..
                } => (children.clone(), *parent_id),
                TaskNode::Atomic { .. } => break,
            };
            let mut sum = TaskCostBreakdown::default();
            for cid in children {
                if let Some(child) = self.find_node(cid) {
                    let c = match child {
                        TaskNode::Composite { accrued_cost, .. }
                        | TaskNode::Atomic { accrued_cost, .. } => accrued_cost,
                    };
                    sum.add_assign(c);
                }
            }
            if let TaskNode::Composite { accrued_cost, .. } = &mut self.nodes[p_idx] {
                *accrued_cost = sum;
            }
            cur = next_parent;
        }
    }

    fn rollup_ancestors(&mut self, start_parent: TaskId, now: SimTick) {
        self.refresh_ancestor_costs(start_parent);
        let id_to_idx: HashMap<TaskId, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id(), i))
            .collect();
        let mut cur = Some(start_parent);
        while let Some(pid) = cur {
            let Some(&p_idx) = id_to_idx.get(&pid) else {
                break;
            };
            let (children, next_parent, prev_status) = match &self.nodes[p_idx] {
                TaskNode::Composite {
                    children,
                    parent_id,
                    status,
                    ..
                } => (children.clone(), *parent_id, status.clone()),
                TaskNode::Atomic { .. } => break,
            };
            let next_status =
                self.compute_composite_status(&children, &id_to_idx, prev_status, now);
            if let TaskNode::Composite { status, .. } = &mut self.nodes[p_idx] {
                *status = next_status;
            }
            cur = next_parent;
        }
    }

    fn compute_composite_status(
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
