use super::precedence::{
    GateOutcome, PrecedenceEdge, PrecedenceKind, StnError, eval_resume_gates, eval_start_gates,
    validate_graph_stn,
};
use super::{CancelStage, FacilityTarget, TaskNode, TaskStatus};
use crate::ids::{JobId, SampleId, StationId, TaskId, WorkerId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// Single authoritative writer for all task graph nodes, hierarchy rollups, and accrued costs (`R2`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskGraph {
    pub(super) nodes: Vec<TaskNode>,
    #[serde(default)]
    pub(super) edges: Vec<PrecedenceEdge>,
    #[serde(default)]
    pub(super) ready_set: BTreeSet<TaskId>,
}

impl TaskGraph {
    pub(crate) fn from_validated(nodes: Vec<TaskNode>, edges: Vec<PrecedenceEdge>) -> Self {
        Self {
            nodes,
            edges,
            ready_set: BTreeSet::new(),
        }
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

    pub(crate) fn refresh_ready_set(&mut self, now: SimTick) {
        let mut ready = BTreeSet::new();
        for node in &self.nodes {
            let TaskNode::Atomic {
                id,
                spec,
                auto_claim: true,
                status,
                work_progress_ticks,
                ..
            } = node
            else {
                continue;
            };
            match status {
                TaskStatus::Pending => {
                    if now >= spec.time.release_tick
                        && matches!(eval_start_gates(self, *id, now), GateOutcome::Open { .. })
                    {
                        ready.insert(*id);
                    }
                }
                TaskStatus::Suspended { .. } => {
                    let rem = spec
                        .time
                        .work_ticks
                        .saturating_sub(*work_progress_ticks)
                        .saturating_add(spec.time.auto_ticks)
                        .max(1);
                    if matches!(
                        eval_resume_gates(self, *id, rem, now),
                        GateOutcome::Open { .. }
                    ) {
                        ready.insert(*id);
                    }
                }
                _ => {}
            }
        }
        self.ready_set = ready;
    }

    pub(crate) fn suspend_for_preemption(
        &mut self,
        idx: usize,
        worker_id: WorkerId,
        delta_work_ticks: u64,
        now: SimTick,
    ) {
        let tid = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                id,
                spec,
                bound_station,
                status,
                estimated_end_tick,
                work_progress_ticks,
                ..
            } => {
                debug_assert!(
                    matches!(status, TaskStatus::InProgress { .. }),
                    "suspend_for_preemption requires InProgress status, got {:?}",
                    status
                );
                *work_progress_ticks = work_progress_ticks
                    .saturating_add(delta_work_ticks)
                    .min(spec.time.work_ticks);
                *bound_station = match spec.facility.target {
                    FacilityTarget::Station { station_id } => Some(station_id),
                    _ => None,
                };
                *estimated_end_tick = None;
                *status = TaskStatus::Suspended {
                    last_worker_id: worker_id,
                    suspended_tick: now,
                    work_progress_ticks: *work_progress_ticks,
                };
                *id
            }
            TaskNode::Composite { .. } => unreachable!("composite cannot be preempted"),
        };
        self.ready_set.insert(tid);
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
        let (tid, parent_id) = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                id,
                parent_id,
                spec,
                bound_station: bs,
                status,
                started_tick: st_tick,
                estimated_end_tick,
                work_progress_ticks,
                accrued_cost,
                ..
            } => {
                debug_assert!(
                    matches!(
                        status,
                        TaskStatus::Pending
                            | TaskStatus::Suspended { .. }
                            | TaskStatus::AwaitingUnload { .. }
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
                if matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. }) {
                    let remaining_min = spec
                        .time
                        .work_ticks
                        .saturating_sub(*work_progress_ticks)
                        .saturating_add(spec.time.auto_ticks)
                        .max(1);
                    *estimated_end_tick =
                        Some(SimTick(started_tick.0.saturating_add(remaining_min)));
                }
                *status = TaskStatus::InProgress {
                    worker_id,
                    job_id,
                    started_tick,
                };
                (*id, *parent_id)
            }
            TaskNode::Composite { .. } => unreachable!("composite cannot be InProgress"),
        };
        self.ready_set.remove(&tid);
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
        let (tid, parent_id) = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                id,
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
                (*id, *parent_id)
            }
            TaskNode::Composite { .. } => unreachable!("composite cannot be AutonomousRunning"),
        };
        self.ready_set.remove(&tid);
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
            id,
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
            let tid = *id;
            *cancel_requested = true;
            *status = TaskStatus::Cancelling { stage };
            self.ready_set.remove(&tid);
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
        let (tid, parent_id) = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                id,
                parent_id,
                status,
                estimated_end_tick,
                ..
            } => {
                debug_assert!(
                    matches!(
                        status,
                        TaskStatus::Pending
                            | TaskStatus::Suspended { .. }
                            | TaskStatus::InProgress { .. }
                            | TaskStatus::HoldingForEndGate { .. }
                            | TaskStatus::Cancelling { .. }
                    ),
                    "invalid transition to Cancelled from {:?}",
                    status
                );
                *estimated_end_tick = None;
                *status = TaskStatus::Cancelled { cancelled_tick };
                (*id, *parent_id)
            }
            TaskNode::Composite { .. } => unreachable!("composite uses rollup"),
        };
        self.ready_set.remove(&tid);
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
        let (tid, parent_id) = match &mut self.nodes[idx] {
            TaskNode::Atomic {
                id,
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
                (*id, *parent_id)
            }
            TaskNode::Composite { .. } => return,
        };
        self.ready_set.remove(&tid);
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
            let sum = self.sum_children_cost(&children);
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
}
