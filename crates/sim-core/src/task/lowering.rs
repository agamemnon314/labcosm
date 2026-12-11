use super::{
    AtomicTaskSpec, CompositeStatus, CostSpec, FacilitySpec, FacilityTarget, InterruptPolicy,
    MaterialSpec, PersonnelSpec, ReagentAmount, SampleFlowSpec, StationHoldPolicy, TaskGraph,
    TaskGraphDef, TaskKind, TaskNode, TaskNodeDef, TaskStatus, TimeSpec,
};
use crate::ids::{ReagentId, SkillMask, StationId, TaskId};
use crate::scenario::InitialTaskDef;
use crate::station::StationState;
use crate::time::SimTick;
use std::collections::BTreeMap;

/// Lowers one declarative `S1–S10` `InitialTaskDef` into an indivisible [`TaskNode::Atomic`].
pub(crate) fn lower_initial_task(
    id: TaskId,
    t: InitialTaskDef,
    station: &StationState,
) -> TaskNode {
    let legacy_kind = if let Some(sample_id) = t.sample_id {
        TaskKind::SampleProcess {
            sample_id,
            load_ticks: t.duration_ticks.unwrap_or(station.default_auto_setup_ticks),
            auto_ticks: t.auto_ticks.unwrap_or(station.default_auto_run_ticks),
            unload_ticks: t.unload_ticks.unwrap_or(1),
            reagent_cost: t.reagent_cost,
            source_station: None,
            followup: t.followup,
        }
    } else if t.autonomous {
        TaskKind::AutonomousSelfCheck {
            setup_ticks: t.duration_ticks.unwrap_or(station.default_auto_setup_ticks),
            auto_ticks: t.auto_ticks.unwrap_or(station.default_auto_run_ticks),
        }
    } else {
        TaskKind::ManualCheck {
            duration_ticks: t
                .duration_ticks
                .unwrap_or(station.default_check_duration_ticks),
        }
    };
    let spec = spec_from_legacy_kind(t.station_id, &legacy_kind);
    TaskNode::Atomic {
        id,
        name: format!("Task {}", id.0),
        parent_id: None,
        optional: false,
        legacy_kind: Some(legacy_kind),
        spec: Box::new(spec),
        bound_station: Some(t.station_id),
        assigned_worker: t.assigned_worker,
        auto_claim: true,
        status: TaskStatus::Pending,
        created_tick: SimTick(0),
        started_tick: None,
        completed_tick: None,
        estimated_end_tick: None,
        work_progress_ticks: 0,
        resume_credit_permille: 0,
        cancel_requested: false,
        legacy_parent_task_id: None,
        accrued_cost: Default::default(),
    }
}

/// Builds a [`TaskNode::Atomic`] from a runtime legacy enqueue [`TaskKind`].
pub(crate) fn lower_legacy_runtime_task(
    id: TaskId,
    station_id: StationId,
    legacy_kind: TaskKind,
    assigned_worker: Option<crate::ids::WorkerId>,
    auto_claim: bool,
    created_tick: SimTick,
    legacy_parent_task_id: Option<TaskId>,
) -> TaskNode {
    let spec = spec_from_legacy_kind(station_id, &legacy_kind);
    TaskNode::Atomic {
        id,
        name: format!("Task {}", id.0),
        parent_id: None,
        optional: false,
        legacy_kind: Some(legacy_kind),
        spec: Box::new(spec),
        bound_station: Some(station_id),
        assigned_worker,
        auto_claim,
        status: TaskStatus::Pending,
        created_tick,
        started_tick: None,
        completed_tick: None,
        estimated_end_tick: None,
        work_progress_ticks: 0,
        resume_credit_permille: 0,
        cancel_requested: false,
        legacy_parent_task_id,
        accrued_cost: Default::default(),
    }
}

fn spec_from_legacy_kind(station_id: StationId, kind: &TaskKind) -> AtomicTaskSpec {
    let (work_ticks, auto_ticks, unload_ticks, consumes, sample_flow, hold_policy) = match kind {
        TaskKind::ManualCheck { duration_ticks } => (
            *duration_ticks,
            0,
            0,
            Vec::new(),
            SampleFlowSpec::None,
            StationHoldPolicy::ReleaseOnEnd,
        ),
        TaskKind::AutonomousSelfCheck {
            setup_ticks,
            auto_ticks,
        } => (
            *setup_ticks,
            *auto_ticks,
            0,
            Vec::new(),
            SampleFlowSpec::None,
            StationHoldPolicy::ReleaseOnEnd,
        ),
        TaskKind::SampleProcess {
            sample_id,
            load_ticks,
            auto_ticks,
            unload_ticks,
            reagent_cost,
            source_station,
            followup,
        } => {
            let mut consumes = Vec::new();
            if *reagent_cost > 0 {
                consumes.push(ReagentAmount {
                    reagent_id: ReagentId(1),
                    amount: *reagent_cost,
                });
            }
            (
                *load_ticks,
                *auto_ticks,
                *unload_ticks,
                consumes,
                SampleFlowSpec::Single {
                    sample_id: *sample_id,
                    source_station: *source_station,
                    followup: followup.clone(),
                },
                StationHoldPolicy::HoldUntilOutputCleared,
            )
        }
    };
    AtomicTaskSpec {
        facility: FacilitySpec {
            target: FacilityTarget::Station { station_id },
            hold_policy,
            ..FacilitySpec::default()
        },
        personnel: PersonnelSpec {
            worker_count: 1,
            required_skills: SkillMask::ALL,
            attention_permille: 1000,
        },
        material: MaterialSpec {
            consumes,
            produces: Vec::new(),
            sample_flow,
        },
        time: TimeSpec {
            watch_until_confirmation: false,
            work_ticks,
            auto_ticks,
            unload_ticks,
            release_tick: SimTick(0),
            due_tick: None,
            interrupt_policy: InterruptPolicy::NonPreemptive,
        },
        cost: CostSpec::default(),
    }
}

pub(crate) fn nodes_from_graph_def(
    def: TaskGraphDef,
    created_tick: SimTick,
    id_remap: Option<&BTreeMap<TaskId, TaskId>>,
) -> (Vec<TaskNode>, Vec<super::PrecedenceEdge>) {
    let map_id = |raw: TaskId| id_remap.and_then(|m| m.get(&raw).copied()).unwrap_or(raw);
    let nodes = def
        .nodes
        .into_iter()
        .map(|nd| match nd {
            TaskNodeDef::Composite {
                id,
                name,
                parent_id,
                children,
                optional,
            } => TaskNode::Composite {
                id: map_id(id),
                name,
                parent_id: parent_id.map(map_id),
                children: children.into_iter().map(map_id).collect(),
                optional,
                status: CompositeStatus::Pending,
                cancel_requested: false,
                accrued_cost: Default::default(),
            },
            TaskNodeDef::Atomic {
                id,
                name,
                parent_id,
                optional,
                spec,
                assigned_worker,
                auto_claim,
            } => {
                let bound_station = match spec.facility.target {
                    FacilityTarget::Station { station_id } => Some(station_id),
                    _ => None,
                };
                let legacy_kind = legacy_kind_from_spec(&spec);
                TaskNode::Atomic {
                    id: map_id(id),
                    name,
                    parent_id: parent_id.map(map_id),
                    optional,
                    legacy_kind,
                    spec,
                    bound_station,
                    assigned_worker,
                    auto_claim,
                    status: TaskStatus::Pending,
                    created_tick,
                    started_tick: None,
                    completed_tick: None,
                    estimated_end_tick: None,
                    work_progress_ticks: 0,
                    resume_credit_permille: 0,
                    cancel_requested: false,
                    legacy_parent_task_id: None,
                    accrued_cost: Default::default(),
                }
            }
        })
        .collect();
    let edges = def
        .edges
        .into_iter()
        .map(|mut e| {
            e.from = map_id(e.from);
            e.to = map_id(e.to);
            e
        })
        .collect();
    (nodes, edges)
}

fn legacy_kind_from_spec(spec: &AtomicTaskSpec) -> Option<TaskKind> {
    match &spec.material.sample_flow {
        SampleFlowSpec::Single {
            sample_id,
            source_station,
            followup,
        } => Some(TaskKind::SampleProcess {
            sample_id: *sample_id,
            load_ticks: spec.time.work_ticks,
            auto_ticks: spec.time.auto_ticks,
            unload_ticks: spec.time.unload_ticks,
            reagent_cost: spec.material.consumes.iter().map(|r| r.amount).sum(),
            source_station: *source_station,
            followup: followup.clone(),
        }),
        SampleFlowSpec::None if spec.time.auto_ticks > 0 => Some(TaskKind::AutonomousSelfCheck {
            setup_ticks: spec.time.work_ticks,
            auto_ticks: spec.time.auto_ticks,
        }),
        SampleFlowSpec::None => Some(TaskKind::ManualCheck {
            duration_ticks: spec.time.work_ticks.max(1),
        }),
    }
}

pub(crate) fn build_from_task_graph_def(
    def: TaskGraphDef,
) -> Result<(TaskGraph, u64), super::StnError> {
    let mut max_id = 0u64;
    for n in &def.nodes {
        let tid = match n {
            TaskNodeDef::Composite { id, .. } | TaskNodeDef::Atomic { id, .. } => id.0,
        };
        max_id = max_id.max(tid);
    }
    let (nodes, edges) = nodes_from_graph_def(def, SimTick(0), None);
    super::precedence::validate_graph_stn(&nodes, &edges)?;
    Ok((
        TaskGraph::from_validated(nodes, edges),
        max_id.saturating_add(1),
    ))
}
