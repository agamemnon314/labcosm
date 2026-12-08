use super::{TaskGraph, TaskNode, TaskStatus};
use crate::ids::TaskId;
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Endpoint event of a task interval (`Start` or `End`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Endpoint {
    Start,
    End,
}

/// Complete 4-class Generalized Precedence Relations (GPR / RCPSP-max).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrecedenceKind {
    /// `L <= Start(B) - End(A) <= U`
    EndToStart,
    /// `L <= Start(B) - Start(A) <= U`
    StartToStart,
    /// `L <= End(B) - End(A) <= U`
    EndToEnd,
    /// `L <= End(B) - Start(A) <= U`
    StartToEnd,
}

impl PrecedenceKind {
    #[must_use]
    pub const fn endpoints(self) -> (Endpoint, Endpoint) {
        match self {
            Self::EndToStart => (Endpoint::End, Endpoint::Start),
            Self::StartToStart => (Endpoint::Start, Endpoint::Start),
            Self::EndToEnd => (Endpoint::End, Endpoint::End),
            Self::StartToEnd => (Endpoint::Start, Endpoint::End),
        }
    }

    #[must_use]
    pub const fn short_code(self) -> &'static str {
        match self {
            Self::EndToStart => "ES",
            Self::StartToStart => "SS",
            Self::EndToEnd => "EE",
            Self::StartToEnd => "SE",
        }
    }
}

/// Behavior when an upper time-window bound `max_lag` is exceeded.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum WindowPolicy {
    #[default]
    HardExpire,
    SoftPenalty {
        rate_milli_per_tick: i64,
    },
}

/// Directed Simple Temporal Network (STN) difference constraint:
/// `min_lag <= t(target_ep(to)) - t(source_ep(from)) <= max_lag`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrecedenceEdge {
    pub from: TaskId,
    pub to: TaskId,
    pub kind: PrecedenceKind,
    #[serde(default)]
    pub min_lag: i64,
    #[serde(default)]
    pub max_lag: Option<i64>,
    #[serde(default)]
    pub window_policy: WindowPolicy,
}

/// Static STN validation error caught at scenario load or graph enqueue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StnError {
    UnknownTask {
        task_id: TaskId,
    },
    SelfDependency {
        task_id: TaskId,
    },
    InvertedLagBounds {
        from: TaskId,
        to: TaskId,
        min_lag: i64,
        max_lag: i64,
    },
    InvalidHierarchy {
        reason: String,
    },
    NegativeCycle {
        cycle_tasks: Vec<TaskId>,
    },
}

impl fmt::Display for StnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTask { task_id } => write!(f, "unknown task {task_id} in TaskGraph"),
            Self::SelfDependency { task_id } => {
                write!(f, "task {task_id} cannot depend on itself")
            }
            Self::InvertedLagBounds {
                from,
                to,
                min_lag,
                max_lag,
            } => write!(
                f,
                "precedence {from}->{to} has min_lag {min_lag} > max_lag {max_lag}"
            ),
            Self::InvalidHierarchy { reason } => write!(f, "invalid task hierarchy: {reason}"),
            Self::NegativeCycle { cycle_tasks } => {
                write!(
                    f,
                    "infeasible STN negative temporal cycle across {cycle_tasks:?}"
                )
            }
        }
    }
}

impl std::error::Error for StnError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GateWaitInfo {
    pub(crate) predecessor: TaskId,
    pub(crate) kind: PrecedenceKind,
    pub(crate) earliest_tick: Option<SimTick>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GateOutcome {
    Open {
        soft_penalty_milli: i64,
    },
    Wait(GateWaitInfo),
    HardExpired {
        predecessor: TaskId,
        kind: PrecedenceKind,
    },
}

struct StnBuildOutput {
    v_count: usize,
    edges: Vec<(usize, usize, i128)>,
    vertex_owner: Vec<Option<TaskId>>,
}

pub(crate) fn validate_graph_stn(
    nodes: &[TaskNode],
    edges: &[PrecedenceEdge],
) -> Result<(), StnError> {
    let mut id_to_idx: HashMap<TaskId, usize> = HashMap::with_capacity(nodes.len());
    for (idx, n) in nodes.iter().enumerate() {
        if id_to_idx.insert(n.id(), idx).is_some() {
            return Err(StnError::InvalidHierarchy {
                reason: format!("duplicate task id {}", n.id()),
            });
        }
    }
    validate_hierarchy(nodes, &id_to_idx)?;
    let out = build_stn_edges(nodes, edges, &id_to_idx)?;
    run_bellman_ford(out.v_count, &out.edges, &out.vertex_owner)
}

fn validate_hierarchy(
    nodes: &[TaskNode],
    id_to_idx: &HashMap<TaskId, usize>,
) -> Result<(), StnError> {
    for n in nodes {
        if let Some(pid) = n.parent_id() {
            let Some(&p_idx) = id_to_idx.get(&pid) else {
                return Err(StnError::UnknownTask { task_id: pid });
            };
            if !nodes[p_idx].is_composite() {
                return Err(StnError::InvalidHierarchy {
                    reason: format!("parent {pid} of {} is not a composite task", n.id()),
                });
            }
        }
        if let TaskNode::Composite { id, children, .. } = n {
            if children.is_empty() {
                return Err(StnError::InvalidHierarchy {
                    reason: format!("composite task {id} must contain at least one child"),
                });
            }
            for &cid in children {
                if !id_to_idx.contains_key(&cid) {
                    return Err(StnError::UnknownTask { task_id: cid });
                }
            }
        }
    }
    for n in nodes {
        let mut cur = n.parent_id();
        let mut hops = 0usize;
        while let Some(pid) = cur {
            if pid == n.id() || hops > nodes.len() {
                return Err(StnError::InvalidHierarchy {
                    reason: format!("cycle detected in task hierarchy at {}", n.id()),
                });
            }
            hops += 1;
            cur = nodes[id_to_idx[&pid]].parent_id();
        }
    }
    Ok(())
}

fn build_stn_edges(
    nodes: &[TaskNode],
    edges: &[PrecedenceEdge],
    id_to_idx: &HashMap<TaskId, usize>,
) -> Result<StnBuildOutput, StnError> {
    let v_count = 1 + nodes.len() * 2;
    let mut vertex_owner = vec![None; v_count];
    let mut stn = Vec::new();
    let origin = 0usize;

    for (idx, n) in nodes.iter().enumerate() {
        let s_v = 1 + idx * 2;
        let e_v = s_v + 1;
        vertex_owner[s_v] = Some(n.id());
        vertex_owner[e_v] = Some(n.id());
        stn.push((s_v, origin, 0));
        stn.push((e_v, origin, 0));
        match n {
            TaskNode::Atomic { spec, .. } => {
                let dur = i128::from(spec.nominal_min_duration());
                let rel = i128::from(spec.time.release_tick.0);
                stn.push((e_v, s_v, -dur));
                stn.push((s_v, origin, -rel));
            }
            TaskNode::Composite { children, .. } => {
                stn.push((e_v, s_v, 0));
                for &cid in children {
                    let c_idx = id_to_idx[&cid];
                    let cs = 1 + c_idx * 2;
                    let ce = cs + 1;
                    if !nodes[c_idx].is_optional() {
                        stn.push((cs, s_v, 0));
                        stn.push((e_v, ce, 0));
                    }
                }
            }
        }
    }

    for edge in edges {
        if edge.from == edge.to {
            return Err(StnError::SelfDependency { task_id: edge.from });
        }
        let Some(&u_idx) = id_to_idx.get(&edge.from) else {
            return Err(StnError::UnknownTask { task_id: edge.from });
        };
        let Some(&v_idx) = id_to_idx.get(&edge.to) else {
            return Err(StnError::UnknownTask { task_id: edge.to });
        };
        if let Some(max_u) = edge.max_lag
            && edge.min_lag > max_u
        {
            return Err(StnError::InvertedLagBounds {
                from: edge.from,
                to: edge.to,
                min_lag: edge.min_lag,
                max_lag: max_u,
            });
        }
        let (src_ep, dst_ep) = edge.kind.endpoints();
        let src_v = endpoint_vertex(u_idx, src_ep);
        let dst_v = endpoint_vertex(v_idx, dst_ep);
        stn.push((dst_v, src_v, -i128::from(edge.min_lag)));
        if let Some(max_u) = edge.max_lag
            && matches!(edge.window_policy, WindowPolicy::HardExpire)
        {
            stn.push((src_v, dst_v, i128::from(max_u)));
        }
    }
    Ok(StnBuildOutput {
        v_count,
        edges: stn,
        vertex_owner,
    })
}

const fn endpoint_vertex(idx: usize, ep: Endpoint) -> usize {
    let base = 1 + idx * 2;
    match ep {
        Endpoint::Start => base,
        Endpoint::End => base + 1,
    }
}

fn run_bellman_ford(
    v_count: usize,
    edges: &[(usize, usize, i128)],
    owners: &[Option<TaskId>],
) -> Result<(), StnError> {
    let mut dist = vec![0i128; v_count];
    let mut parent = vec![usize::MAX; v_count];

    for _ in 0..v_count.saturating_sub(1) {
        let mut changed = false;
        for &(u, v, w) in edges {
            let cand = dist[u].saturating_add(w);
            if cand < dist[v] {
                dist[v] = cand;
                parent[v] = u;
                changed = true;
            }
        }
        if !changed {
            return Ok(());
        }
    }

    for &(u, v, w) in edges {
        if dist[u].saturating_add(w) < dist[v] {
            parent[v] = u;
            return Err(StnError::NegativeCycle {
                cycle_tasks: extract_cycle_tasks(v_count, v, &parent, owners),
            });
        }
    }
    Ok(())
}

fn extract_cycle_tasks(
    v_count: usize,
    start_v: usize,
    parent: &[usize],
    owners: &[Option<TaskId>],
) -> Vec<TaskId> {
    let mut x = start_v;
    for _ in 0..v_count {
        if parent[x] == usize::MAX {
            break;
        }
        x = parent[x];
    }
    let mut seen = HashSet::new();
    let mut tasks = Vec::new();
    let mut cur = x;
    for _ in 0..=v_count {
        if let Some(tid) = owners.get(cur).copied().flatten()
            && !tasks.contains(&tid)
        {
            tasks.push(tid);
        }
        if !seen.insert(cur) {
            break;
        }
        cur = parent.get(cur).copied().unwrap_or(usize::MAX);
        if cur == usize::MAX {
            break;
        }
    }
    tasks
}

fn resolve_source_timestamp(
    graph: &TaskGraph,
    from: TaskId,
    ep: Endpoint,
    min_lag: i64,
) -> Option<i64> {
    let node = graph.find_node(from)?;
    if matches!(node.atomic_status(), Some(TaskStatus::Skipped)) {
        return Some(0);
    }
    match ep {
        Endpoint::Start => node.started_tick().map(|t| t.0 as i64),
        Endpoint::End => {
            if let Some(end_t) = node.completed_tick() {
                Some(end_t.0 as i64)
            } else if min_lag < 0 {
                node.estimated_end_tick().map(|t| t.0 as i64)
            } else {
                None
            }
        }
    }
}

fn eval_edge_gate(
    graph: &TaskGraph,
    edge: &PrecedenceEdge,
    now: SimTick,
) -> Result<i64, GateOutcome> {
    if let Some(node) = graph.find_node(edge.from)
        && node.is_skipped()
    {
        return Ok(0);
    }
    let (src_ep, _) = edge.kind.endpoints();
    let Some(base_t) = resolve_source_timestamp(graph, edge.from, src_ep, edge.min_lag) else {
        return Err(GateOutcome::Wait(GateWaitInfo {
            predecessor: edge.from,
            kind: edge.kind,
            earliest_tick: None,
        }));
    };
    let req_i64 = base_t.saturating_add(edge.min_lag).max(0);
    let now_i64 = now.0 as i64;
    if now_i64 < req_i64 {
        return Err(GateOutcome::Wait(GateWaitInfo {
            predecessor: edge.from,
            kind: edge.kind,
            earliest_tick: Some(SimTick(req_i64 as u64)),
        }));
    }
    if let Some(max_u) = edge.max_lag {
        let latest_i64 = base_t.saturating_add(max_u);
        if now_i64 > latest_i64 {
            match edge.window_policy {
                WindowPolicy::HardExpire => {
                    return Err(GateOutcome::HardExpired {
                        predecessor: edge.from,
                        kind: edge.kind,
                    });
                }
                WindowPolicy::SoftPenalty {
                    rate_milli_per_tick,
                } => {
                    let over = now_i64.saturating_sub(latest_i64);
                    return Ok(over.saturating_mul(rate_milli_per_tick));
                }
            }
        }
    }
    Ok(0)
}

pub(crate) fn eval_start_gates(graph: &TaskGraph, task_id: TaskId, now: SimTick) -> GateOutcome {
    let mut targets = vec![task_id];
    let mut cur = graph.find_node(task_id).and_then(TaskNode::parent_id);
    while let Some(pid) = cur {
        let Some(pnode) = graph.find_node(pid) else {
            break;
        };
        if pnode.started_tick().is_none() {
            targets.push(pid);
        }
        cur = pnode.parent_id();
    }
    let mut total_penalty = 0i64;
    for (idx, target_id) in targets.into_iter().enumerate() {
        for edge in graph.incoming_edges(target_id) {
            if !matches!(
                edge.kind,
                PrecedenceKind::EndToStart | PrecedenceKind::StartToStart
            ) {
                continue;
            }
            match eval_edge_gate(graph, edge, now) {
                Ok(p) => total_penalty = total_penalty.saturating_add(p),
                Err(outcome) => return outcome,
            }
        }
        // If `target_id` is still Pending, also fail-fast on an already-impossible HardExpire SE/EE deadline.
        if idx == 0 {
            for edge in graph.incoming_edges(target_id) {
                if matches!(
                    edge.kind,
                    PrecedenceKind::EndToEnd | PrecedenceKind::StartToEnd
                ) && matches!(edge.window_policy, WindowPolicy::HardExpire)
                    && let Err(GateOutcome::HardExpired { predecessor, kind }) =
                        eval_edge_gate(graph, edge, now)
                {
                    return GateOutcome::HardExpired { predecessor, kind };
                }
            }
        }
    }
    GateOutcome::Open {
        soft_penalty_milli: total_penalty,
    }
}

fn collect_end_gate_targets(graph: &TaskGraph, task_id: TaskId) -> Vec<TaskId> {
    let mut targets = vec![task_id];
    let mut child_done_check = task_id;
    while let Some(pid) = graph
        .find_node(child_done_check)
        .and_then(TaskNode::parent_id)
    {
        if graph.is_last_unfinished_child(pid, child_done_check) {
            targets.push(pid);
            child_done_check = pid;
        } else {
            break;
        }
    }
    targets
}

pub(crate) fn eval_end_gates(graph: &TaskGraph, task_id: TaskId, now: SimTick) -> GateOutcome {
    let mut total_penalty = 0i64;
    for target_id in collect_end_gate_targets(graph, task_id) {
        for edge in graph.incoming_edges(target_id) {
            if !matches!(
                edge.kind,
                PrecedenceKind::EndToEnd | PrecedenceKind::StartToEnd
            ) {
                continue;
            }
            match eval_edge_gate(graph, edge, now) {
                Ok(p) => total_penalty = total_penalty.saturating_add(p),
                Err(outcome) => return outcome,
            }
        }
    }
    GateOutcome::Open {
        soft_penalty_milli: total_penalty,
    }
}

pub(crate) fn eval_resume_gates(
    graph: &TaskGraph,
    task_id: TaskId,
    remaining_min_ticks: u64,
    now: SimTick,
) -> GateOutcome {
    let projected_end = now.0.saturating_add(remaining_min_ticks) as i64;
    for target_id in collect_end_gate_targets(graph, task_id) {
        for edge in graph.incoming_edges(target_id) {
            if !matches!(
                edge.kind,
                PrecedenceKind::EndToEnd | PrecedenceKind::StartToEnd
            ) || !matches!(edge.window_policy, WindowPolicy::HardExpire)
            {
                continue;
            }
            if graph.find_node(edge.from).is_some_and(TaskNode::is_skipped) {
                continue;
            }
            let Some(max_u) = edge.max_lag else {
                continue;
            };
            let (src_ep, _) = edge.kind.endpoints();
            let Some(base_t) = resolve_source_timestamp(graph, edge.from, src_ep, edge.min_lag)
            else {
                continue;
            };
            if projected_end > base_t.saturating_add(max_u) {
                return GateOutcome::HardExpired {
                    predecessor: edge.from,
                    kind: edge.kind,
                };
            }
        }
    }
    GateOutcome::Open {
        soft_penalty_milli: 0,
    }
}
