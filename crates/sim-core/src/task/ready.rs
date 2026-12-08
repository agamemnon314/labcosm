use super::precedence::{
    GateOutcome, PrecedenceEdge, StnError, WindowPolicy, eval_resume_gates, eval_start_gates,
    validate_graph_stn,
};
use super::{FacilityTarget, TaskGraph, TaskNode, TaskStatus};
use crate::ids::TaskId;
use crate::time::SimTick;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Derived O(1) adjacency and incremental dirty-set index for [`TaskGraph`] (`R7`).
/// Marked `#[serde(skip)]` on `TaskGraph` and lazily rebuilt whenever graph size changes
/// (e.g., snapshot restore or subgraph merge).
#[derive(Clone, Debug)]
pub(crate) struct ReadyIndex {
    built_nodes_len: usize,
    built_edges_len: usize,
    id_to_idx: HashMap<TaskId, usize>,
    incoming_by_to: HashMap<TaskId, Vec<usize>>,
    outgoing_by_from: HashMap<TaskId, Vec<TaskId>>,
    dirty_all: bool,
    dirty_tasks: BTreeSet<TaskId>,
    time_wake_tasks: BTreeMap<TaskId, SimTick>,
    suspended_tasks: BTreeSet<TaskId>,
    expirable_tasks: BTreeSet<TaskId>,
    batch_wait_tasks: BTreeSet<TaskId>,
    ready_with_start_edge: BTreeSet<TaskId>,
    last_refresh_tick: Option<SimTick>,
}

impl Default for ReadyIndex {
    fn default() -> Self {
        Self {
            built_nodes_len: 0,
            built_edges_len: 0,
            id_to_idx: HashMap::new(),
            incoming_by_to: HashMap::new(),
            outgoing_by_from: HashMap::new(),
            dirty_all: true,
            dirty_tasks: BTreeSet::new(),
            time_wake_tasks: BTreeMap::new(),
            suspended_tasks: BTreeSet::new(),
            expirable_tasks: BTreeSet::new(),
            batch_wait_tasks: BTreeSet::new(),
            ready_with_start_edge: BTreeSet::new(),
            last_refresh_tick: None,
        }
    }
}

impl PartialEq for ReadyIndex {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ReadyIndex {}

impl ReadyIndex {
    #[inline]
    pub(super) fn is_synced(&self, nodes_len: usize, edges_len: usize) -> bool {
        !self.dirty_all && self.built_nodes_len == nodes_len && self.built_edges_len == edges_len
    }

    #[inline]
    pub(super) fn idx_of(&self, id: TaskId) -> Option<usize> {
        self.id_to_idx.get(&id).copied()
    }

    #[inline]
    pub(super) fn incoming_indices(&self, target_id: TaskId) -> &[usize] {
        self.incoming_by_to
            .get(&target_id)
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn invalidate_all(&mut self) {
        self.dirty_all = true;
        self.dirty_tasks.clear();
        self.last_refresh_tick = None;
    }
}

impl TaskGraph {
    pub(crate) fn ensure_index(&mut self) {
        if !self.index.is_synced(self.nodes.len(), self.edges.len()) {
            self.rebuild_adjacency();
        }
    }

    fn rebuild_adjacency(&mut self) {
        let mut id_to_idx = HashMap::with_capacity(self.nodes.len());
        for (i, n) in self.nodes.iter().enumerate() {
            id_to_idx.insert(n.id(), i);
        }

        let mut incoming_by_to: HashMap<TaskId, Vec<usize>> = HashMap::new();
        let mut outgoing_by_from: HashMap<TaskId, Vec<TaskId>> = HashMap::new();
        for (edge_idx, e) in self.edges.iter().enumerate() {
            incoming_by_to.entry(e.to).or_default().push(edge_idx);
            outgoing_by_from.entry(e.from).or_default().push(e.to);
        }

        let mut expirable_tasks = BTreeSet::new();
        let mut batch_wait_tasks = BTreeSet::new();
        let mut suspended_tasks = BTreeSet::new();
        let ready_with_start_edge = BTreeSet::new();
        for n in &self.nodes {
            let TaskNode::Atomic {
                id,
                spec,
                auto_claim,
                status,
                ..
            } = n
            else {
                continue;
            };
            if matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. }) {
                if node_has_hard_expire(&self.nodes, &id_to_idx, &incoming_by_to, &self.edges, *id)
                {
                    expirable_tasks.insert(*id);
                }
                if *auto_claim && matches!(status, TaskStatus::Suspended { .. }) {
                    suspended_tasks.insert(*id);
                }
                if *auto_claim
                    && matches!(status, TaskStatus::Pending)
                    && spec.facility.batch.max_wait_ticks.is_some()
                    && matches!(
                        spec.facility.target,
                        FacilityTarget::Station { .. } | FacilityTarget::CandidateStations { .. }
                    )
                {
                    batch_wait_tasks.insert(*id);
                }
            }
        }

        self.index = ReadyIndex {
            built_nodes_len: self.nodes.len(),
            built_edges_len: self.edges.len(),
            id_to_idx,
            incoming_by_to,
            outgoing_by_from,
            dirty_all: true,
            dirty_tasks: BTreeSet::new(),
            time_wake_tasks: BTreeMap::new(),
            suspended_tasks,
            expirable_tasks,
            batch_wait_tasks,
            ready_with_start_edge,
            last_refresh_tick: None,
        };
    }

    pub(super) fn notify_task_changed(&mut self, task_id: TaskId) {
        if self.index.dirty_all || !self.index.is_synced(self.nodes.len(), self.edges.len()) {
            self.index.invalidate_all();
            return;
        }
        let mut stack = vec![task_id];
        let mut cur = self.find_node(task_id).and_then(TaskNode::parent_id);
        while let Some(pid) = cur {
            stack.push(pid);
            cur = self.find_node(pid).and_then(TaskNode::parent_id);
        }

        let mut enqueue_seeds = BTreeSet::new();
        enqueue_seeds.insert(task_id);
        for src in stack {
            if let Some(outs) = self.index.outgoing_by_from.get(&src) {
                for &dst in outs {
                    enqueue_seeds.insert(dst);
                }
            }
        }

        let mut worklist: Vec<TaskId> = enqueue_seeds.into_iter().collect();
        let mut visited = HashSet::new();
        while let Some(tid) = worklist.pop() {
            if !visited.insert(tid) {
                continue;
            }
            match self.find_node(tid) {
                Some(TaskNode::Atomic { .. }) => {
                    self.index.dirty_tasks.insert(tid);
                }
                Some(TaskNode::Composite { children, .. }) => {
                    for &cid in children {
                        worklist.push(cid);
                    }
                }
                None => {}
            }
        }
    }

    pub(crate) fn refresh_ready_set(&mut self, now: SimTick) {
        self.ensure_index();
        if self.index.dirty_all {
            self.refresh_all_ready(now);
        } else {
            self.refresh_dirty_ready(now);
        }

        #[cfg(debug_assertions)]
        debug_assert_eq!(
            self.ready_set,
            self.compute_full_scan_ready_set(now),
            "incremental ready_set diverged from full scan at tick {now}"
        );
    }

    fn refresh_all_ready(&mut self, now: SimTick) {
        let mut ready = BTreeSet::new();
        let mut time_wake = BTreeMap::new();
        let mut suspended = BTreeSet::new();
        let mut expirable = BTreeSet::new();
        let mut batch_wait = BTreeSet::new();
        let mut ready_start_edge = BTreeSet::new();
        let ids: Vec<TaskId> = self.nodes.iter().map(TaskNode::id).collect();
        for id in ids {
            let eval = self.eval_node_readiness(id, now);
            if eval.is_ready {
                ready.insert(id);
            }
            if let Some(wt) = eval.wake_tick {
                time_wake.insert(id, wt);
            }
            if eval.is_suspended {
                suspended.insert(id);
            }
            if eval.is_expirable {
                expirable.insert(id);
            }
            if eval.is_batch_wait {
                batch_wait.insert(id);
            }
            if eval.is_ready_pending_with_start_edge {
                ready_start_edge.insert(id);
            }
        }
        self.ready_set = ready;
        self.index.dirty_all = false;
        self.index.dirty_tasks.clear();
        self.index.time_wake_tasks = time_wake;
        self.index.suspended_tasks = suspended;
        self.index.expirable_tasks = expirable;
        self.index.batch_wait_tasks = batch_wait;
        self.index.ready_with_start_edge = ready_start_edge;
        self.index.last_refresh_tick = Some(now);
    }

    fn refresh_dirty_ready(&mut self, now: SimTick) {
        let mut to_eval: BTreeSet<TaskId> = std::mem::take(&mut self.index.dirty_tasks);
        if self.index.last_refresh_tick != Some(now) {
            for (&tid, &wt) in &self.index.time_wake_tasks {
                if wt <= now {
                    to_eval.insert(tid);
                }
            }
            for &tid in &self.index.suspended_tasks {
                to_eval.insert(tid);
            }
        }
        for tid in to_eval {
            let eval = self.eval_node_readiness(tid, now);
            if eval.is_ready {
                self.ready_set.insert(tid);
            } else {
                self.ready_set.remove(&tid);
            }
            if let Some(wt) = eval.wake_tick {
                self.index.time_wake_tasks.insert(tid, wt);
            } else {
                self.index.time_wake_tasks.remove(&tid);
            }
            if eval.is_suspended {
                self.index.suspended_tasks.insert(tid);
            } else {
                self.index.suspended_tasks.remove(&tid);
            }
            if eval.is_expirable {
                self.index.expirable_tasks.insert(tid);
            } else {
                self.index.expirable_tasks.remove(&tid);
            }
            if eval.is_batch_wait {
                self.index.batch_wait_tasks.insert(tid);
            } else {
                self.index.batch_wait_tasks.remove(&tid);
            }
            if eval.is_ready_pending_with_start_edge {
                self.index.ready_with_start_edge.insert(tid);
            } else {
                self.index.ready_with_start_edge.remove(&tid);
            }
        }
        self.index.last_refresh_tick = Some(now);
    }

    pub(crate) fn has_newly_ready_time_gated_task(&self, now: SimTick) -> bool {
        if !self.index.is_synced(self.nodes.len(), self.edges.len()) {
            return self.nodes.iter().any(|node| match node {
                TaskNode::Atomic {
                    id,
                    spec,
                    auto_claim: true,
                    status: TaskStatus::Pending,
                    ..
                } => {
                    (spec.time.release_tick == now
                        || (spec.facility.batch.max_wait_ticks.is_some()
                            && matches!(
                                spec.facility.target,
                                FacilityTarget::Station { .. }
                                    | FacilityTarget::CandidateStations { .. }
                            ))
                        || self.edges.iter().any(|e| {
                            e.to == *id
                                && matches!(
                                    e.kind,
                                    super::PrecedenceKind::EndToStart
                                        | super::PrecedenceKind::StartToStart
                                )
                        }))
                        && now >= spec.time.release_tick
                        && matches!(eval_start_gates(self, *id, now), GateOutcome::Open { .. })
                }
                _ => false,
            });
        }

        for &tid in &self.index.ready_with_start_edge {
            if let Some(TaskNode::Atomic {
                spec,
                status: TaskStatus::Pending,
                ..
            }) = self.find_node(tid)
                && now >= spec.time.release_tick
                && matches!(eval_start_gates(self, tid, now), GateOutcome::Open { .. })
            {
                return true;
            }
        }
        for (&tid, &wt) in &self.index.time_wake_tasks {
            if wt <= now
                && let Some(TaskNode::Atomic {
                    spec,
                    status: TaskStatus::Pending,
                    ..
                }) = self.find_node(tid)
                && now >= spec.time.release_tick
                && matches!(eval_start_gates(self, tid, now), GateOutcome::Open { .. })
            {
                return true;
            }
        }
        for &tid in &self.index.batch_wait_tasks {
            if let Some(TaskNode::Atomic {
                spec,
                status: TaskStatus::Pending,
                ..
            }) = self.find_node(tid)
                && now >= spec.time.release_tick
                && matches!(eval_start_gates(self, tid, now), GateOutcome::Open { .. })
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn expirable_candidates(&mut self) -> Vec<(usize, TaskId)> {
        self.ensure_index();
        self.index
            .expirable_tasks
            .iter()
            .filter_map(|&tid| self.index.idx_of(tid).map(|idx| (idx, tid)))
            .collect()
    }

    fn eval_node_readiness(&self, id: TaskId, now: SimTick) -> NodeReadinessEval {
        let Some(TaskNode::Atomic {
            spec,
            auto_claim,
            status,
            work_progress_ticks,
            ..
        }) = self.find_node(id)
        else {
            return NodeReadinessEval::default();
        };
        if !matches!(status, TaskStatus::Pending | TaskStatus::Suspended { .. }) {
            return NodeReadinessEval::default();
        }
        let is_expirable = node_has_hard_expire(
            &self.nodes,
            &self.index.id_to_idx,
            &self.index.incoming_by_to,
            &self.edges,
            id,
        );
        if !*auto_claim {
            return NodeReadinessEval {
                is_expirable,
                ..NodeReadinessEval::default()
            };
        }
        match status {
            TaskStatus::Pending => {
                let is_batch_wait = spec.facility.batch.max_wait_ticks.is_some()
                    && matches!(
                        spec.facility.target,
                        FacilityTarget::Station { .. } | FacilityTarget::CandidateStations { .. }
                    );
                if now < spec.time.release_tick {
                    return NodeReadinessEval {
                        wake_tick: Some(spec.time.release_tick),
                        is_expirable,
                        is_batch_wait,
                        ..NodeReadinessEval::default()
                    };
                }
                match eval_start_gates(self, id, now) {
                    GateOutcome::Open { .. } => {
                        let has_start_edge = self.incoming_edges(id).any(|e| {
                            matches!(
                                e.kind,
                                super::PrecedenceKind::EndToStart
                                    | super::PrecedenceKind::StartToStart
                            )
                        });
                        NodeReadinessEval {
                            is_ready: true,
                            is_expirable,
                            is_batch_wait,
                            is_ready_pending_with_start_edge: has_start_edge,
                            ..NodeReadinessEval::default()
                        }
                    }
                    GateOutcome::Wait(info) => NodeReadinessEval {
                        wake_tick: info.earliest_tick,
                        is_expirable,
                        is_batch_wait,
                        ..NodeReadinessEval::default()
                    },
                    GateOutcome::HardExpired { .. } => NodeReadinessEval {
                        is_expirable,
                        is_batch_wait,
                        ..NodeReadinessEval::default()
                    },
                }
            }
            TaskStatus::Suspended { .. } => {
                let rem = spec
                    .time
                    .work_ticks
                    .saturating_sub(*work_progress_ticks)
                    .saturating_add(spec.time.auto_ticks)
                    .max(1);
                let is_ready = matches!(
                    eval_resume_gates(self, id, rem, now),
                    GateOutcome::Open { .. }
                );
                NodeReadinessEval {
                    is_ready,
                    is_suspended: true,
                    is_expirable,
                    ..NodeReadinessEval::default()
                }
            }
            _ => NodeReadinessEval::default(),
        }
    }

    #[cfg(debug_assertions)]
    fn compute_full_scan_ready_set(&self, now: SimTick) -> BTreeSet<TaskId> {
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
        ready
    }
}

#[derive(Default)]
struct NodeReadinessEval {
    is_ready: bool,
    wake_tick: Option<SimTick>,
    is_suspended: bool,
    is_expirable: bool,
    is_batch_wait: bool,
    is_ready_pending_with_start_edge: bool,
}

fn node_has_hard_expire(
    nodes: &[TaskNode],
    id_to_idx: &HashMap<TaskId, usize>,
    incoming_by_to: &HashMap<TaskId, Vec<usize>>,
    edges: &[PrecedenceEdge],
    task_id: TaskId,
) -> bool {
    let mut cur = Some(task_id);
    while let Some(tid) = cur {
        if let Some(edge_indices) = incoming_by_to.get(&tid) {
            for &ei in edge_indices {
                let edge = &edges[ei];
                if edge.max_lag.is_some() && matches!(edge.window_policy, WindowPolicy::HardExpire)
                {
                    return true;
                }
            }
        }
        cur = id_to_idx.get(&tid).and_then(|&idx| nodes[idx].parent_id());
    }
    false
}

impl TaskGraph {
    pub(crate) fn from_validated(nodes: Vec<TaskNode>, edges: Vec<PrecedenceEdge>) -> Self {
        let mut graph = Self {
            nodes,
            edges,
            ready_set: BTreeSet::new(),
            index: ReadyIndex::default(),
        };
        graph.ensure_index();
        graph
    }

    pub(crate) fn push_node(&mut self, node: TaskNode) {
        self.nodes.push(node);
        self.index.invalidate_all();
    }

    pub(crate) fn push_edge(&mut self, edge: PrecedenceEdge) {
        self.edges.push(edge);
        self.index.invalidate_all();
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
        self.index.invalidate_all();
        self.ensure_index();
        Ok(())
    }

    pub(crate) fn validate_stn(&self) -> Result<(), StnError> {
        validate_graph_stn(&self.nodes, &self.edges)
    }
}
