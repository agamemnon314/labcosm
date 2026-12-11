use super::spec::{
    AtomicTaskSpec, BatchDemand, CostSpec, FacilityRole, FacilitySpec, FacilityTarget,
    InterruptPolicy, MaterialSpec, PersonnelSpec, ReagentAmount, SampleFlowSpec, StationHoldPolicy,
    TimeSpec,
};
use super::{PrecedenceEdge, PrecedenceKind, TaskGraphDef, TaskNodeDef, WindowPolicy};
use crate::catalog::EquipmentArchetype;
use crate::ids::{BatchOrderId, FamilyId, SampleId, SopId, StationId, TaskId};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

/// Target binding inside a reusable SOP step template (`S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SopFacilityTarget {
    Archetype { archetype: EquipmentArchetype },
    Stations { station_ids: Vec<StationId> },
    Unbound,
}

/// Sample routing binding inside a reusable SOP step template (`S15+`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SopSampleMode {
    #[default]
    None,
    FromStorage {
        #[serde(default, skip_serializing_if = "is_zero_usize")]
        sample_slot: usize,
    },
    FromStepOutput {
        #[serde(default, skip_serializing_if = "is_zero_usize")]
        sample_slot: usize,
        from_step_key: u32,
    },
}

/// One parameterized process step inside a [`SopDef`] (`S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopStepDef {
    pub key: u32,
    pub name: String,
    #[serde(default)]
    pub role: FacilityRole,
    pub target: SopFacilityTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family_id: Option<FamilyId>,
    #[serde(default)]
    pub personnel: PersonnelSpec,
    #[serde(default)]
    pub sample_mode: SopSampleMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumes: Vec<ReagentAmount>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub produces: Vec<ReagentAmount>,
    pub work_ticks: u64,
    #[serde(default)]
    pub auto_ticks: u64,
    #[serde(default)]
    pub unload_ticks: u64,
    #[serde(default)]
    pub hold_policy: StationHoldPolicy,
    #[serde(default)]
    pub interrupt_policy: InterruptPolicy,
    #[serde(default)]
    pub cost: CostSpec,
}

/// Internal precedence link inside a [`SopDef`] (`S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopEdgeDef {
    pub from_step: u32,
    pub to_step: u32,
    pub kind: PrecedenceKind,
    #[serde(default)]
    pub min_lag: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lag: Option<i64>,
    #[serde(default)]
    pub window_policy: WindowPolicy,
}

/// Reusable standard operating procedure (`Verse.RecipeDef` analog, `S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopDef {
    pub id: SopId,
    pub name: String,
    #[serde(default)]
    pub sample_slots: usize,
    pub steps: Vec<SopStepDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<SopEdgeDef>,
}

/// Concrete parameterized production order instantiating a [`SopDef`] (`BillUtility.MakeNewBill`, `S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchOrderDef {
    pub id: BatchOrderId,
    pub name: String,
    pub sop_id: SopId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SampleId>,
    #[serde(default)]
    pub release_tick: SimTick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_tick: Option<SimTick>,
    #[serde(default)]
    pub priority_offset: i32,
}

/// Runtime record of a lowered batch order tracked on `World` (`S15+`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchOrderRecord {
    pub id: BatchOrderId,
    pub name: String,
    pub sop_id: SopId,
    pub root_task_id: TaskId,
    pub samples: Vec<SampleId>,
    pub submitted_tick: SimTick,
    pub release_tick: SimTick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_tick: Option<SimTick>,
}

/// Read-only SOP catalog projection (`WorldView.sops`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SopView {
    pub id: SopId,
    pub name: String,
    pub sample_slots: usize,
    pub step_count: usize,
}

/// Read-only batch order projection (`WorldView.batch_orders`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchOrderView {
    pub id: BatchOrderId,
    pub name: String,
    pub sop_id: SopId,
    pub root_task_id: TaskId,
    pub samples: Vec<SampleId>,
    pub submitted_tick: SimTick,
    pub release_tick: SimTick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_tick: Option<SimTick>,
}

/// Validates structural consistency of the SOP catalog (`S15+`).
pub fn validate_sop_catalog(sops: &[SopDef]) -> Result<(), String> {
    let mut seen_ids = BTreeSet::new();
    for sop in sops {
        if !seen_ids.insert(sop.id) {
            return Err(format!("duplicate sop id {}", sop.id));
        }
        validate_single_sop(sop)?;
    }
    Ok(())
}

fn validate_single_sop(sop: &SopDef) -> Result<(), String> {
    if sop.steps.is_empty() {
        return Err(format!("{} must define at least one step", sop.id));
    }
    let mut keys = BTreeSet::new();
    for step in &sop.steps {
        if !keys.insert(step.key) {
            return Err(format!("{} duplicate step key {}", sop.id, step.key));
        }
        if step.work_ticks == 0 && !(step.personnel.worker_count == 0 && step.auto_ticks > 0) {
            return Err(format!("{} step {} has zero work_ticks", sop.id, step.key));
        }
        validate_sop_step_sample(sop, step)?;
    }
    for edge in &sop.edges {
        if edge.from_step == edge.to_step {
            return Err(format!("{} self-edge on step {}", sop.id, edge.from_step));
        }
        if !keys.contains(&edge.from_step) || !keys.contains(&edge.to_step) {
            return Err(format!(
                "{} edge {}->{} references unknown step",
                sop.id, edge.from_step, edge.to_step
            ));
        }
    }
    for step in &sop.steps {
        if let SopSampleMode::FromStepOutput { from_step_key, .. } = step.sample_mode
            && !sop
                .edges
                .iter()
                .any(|e| e.from_step == from_step_key && e.to_step == step.key)
        {
            return Err(format!(
                "{} step {} draws sample output from step {} without an edge",
                sop.id, step.key, from_step_key
            ));
        }
    }
    Ok(())
}

fn validate_sop_step_sample(sop: &SopDef, step: &SopStepDef) -> Result<(), String> {
    match step.sample_mode {
        SopSampleMode::None => Ok(()),
        SopSampleMode::FromStorage { sample_slot } => {
            validate_sample_slot_step(sop, step, sample_slot)
        }
        SopSampleMode::FromStepOutput {
            sample_slot,
            from_step_key,
        } => {
            if from_step_key == step.key {
                return Err(format!(
                    "{} step {} cannot draw output from itself",
                    sop.id, step.key
                ));
            }
            validate_sample_slot_step(sop, step, sample_slot)
        }
    }
}

fn validate_sample_slot_step(sop: &SopDef, step: &SopStepDef, slot: usize) -> Result<(), String> {
    if slot >= sop.sample_slots {
        return Err(format!(
            "{} step {} sample_slot {slot} >= sample_slots {}",
            sop.id, step.key, sop.sample_slots
        ));
    }
    if step.personnel.worker_count != 1 {
        return Err(format!(
            "{} step {} uses sample flow and must require worker_count == 1",
            sop.id, step.key
        ));
    }
    if step.auto_ticks == 0 || step.unload_ticks == 0 {
        return Err(format!(
            "{} step {} uses sample flow and must set auto_ticks > 0 and unload_ticks > 0",
            sop.id, step.key
        ));
    }
    if matches!(step.target, SopFacilityTarget::Unbound) {
        return Err(format!(
            "{} step {} uses sample flow and cannot be Unbound",
            sop.id, step.key
        ));
    }
    Ok(())
}

fn resolve_sop_facility_target(
    sop_id: SopId,
    step: &SopStepDef,
    stations: &[(StationId, EquipmentArchetype)],
) -> Result<FacilityTarget, String> {
    match &step.target {
        SopFacilityTarget::Unbound => Ok(FacilityTarget::Unbound { work_pos: None }),
        SopFacilityTarget::Stations { station_ids } => match station_ids.as_slice() {
            [] => Err(format!("{sop_id} step {} empty station_ids", step.key)),
            [only] => Ok(FacilityTarget::Station { station_id: *only }),
            many => Ok(FacilityTarget::CandidateStations {
                station_ids: many.to_vec(),
            }),
        },
        SopFacilityTarget::Archetype { archetype } => {
            let mut matched: Vec<StationId> = stations
                .iter()
                .filter_map(|&(sid, arch)| (arch == *archetype).then_some(sid))
                .collect();
            matched.sort_unstable();
            match matched.as_slice() {
                [] => Err(format!(
                    "{sop_id} step {} requires missing archetype {:?}",
                    step.key, archetype
                )),
                [only] => Ok(FacilityTarget::Station { station_id: *only }),
                _ => Ok(FacilityTarget::CandidateStations {
                    station_ids: matched,
                }),
            }
        }
    }
}

/// Lowers one [`BatchOrderDef`] + its [`SopDef`] into a composite [`TaskGraphDef`] subgraph.
pub fn lower_batch_order(
    sop: &SopDef,
    order: &BatchOrderDef,
    stations: &[(StationId, EquipmentArchetype)],
    base_task_id: u64,
) -> Result<(TaskId, TaskGraphDef, u64), String> {
    if order.sop_id != sop.id {
        return Err(format!(
            "order {} expects {}, got {}",
            order.id, sop.id, order.sop_id
        ));
    }
    if order.samples.len() != sop.sample_slots {
        return Err(format!(
            "order {} supplies {} samples, but {} requires {} sample_slots",
            order.id,
            order.samples.len(),
            sop.id,
            sop.sample_slots
        ));
    }
    if let Some(due) = order.due_tick
        && due < order.release_tick
    {
        return Err(format!(
            "order {} due_tick ({due}) < release_tick ({})",
            order.id, order.release_tick
        ));
    }

    let mut step_targets = BTreeMap::new();
    let mut step_task_ids = BTreeMap::new();
    for (idx, step) in sop.steps.iter().enumerate() {
        let tid = TaskId(base_task_id.saturating_add(1 + idx as u64));
        step_targets.insert(
            step.key,
            resolve_sop_facility_target(sop.id, step, stations)?,
        );
        step_task_ids.insert(step.key, tid);
    }

    let root_id = TaskId(base_task_id);
    let children: Vec<TaskId> = sop.steps.iter().map(|s| step_task_ids[&s.key]).collect();
    let mut nodes = Vec::with_capacity(1 + sop.steps.len());
    nodes.push(TaskNodeDef::Composite {
        id: root_id,
        name: format!("{} · {}", order.id, order.name),
        parent_id: None,
        children,
        optional: false,
    });

    for step in &sop.steps {
        let tid = step_task_ids[&step.key];
        let target = step_targets[&step.key].clone();
        let sample_flow = lower_step_sample_flow(sop.id, order, step, &step_targets)?;
        let mut cost = step.cost.clone();
        cost.priority = cost.priority.saturating_add(order.priority_offset);
        nodes.push(TaskNodeDef::Atomic {
            id: tid,
            name: format!("{} {}", order.id, step.name),
            parent_id: Some(root_id),
            optional: false,
            assigned_worker: None,
            auto_claim: true,
            spec: Box::new(AtomicTaskSpec {
                facility: FacilitySpec {
                    role: step.role,
                    target,
                    family_id: step.family_id,
                    batch: BatchDemand::default(),
                    hold_policy: step.hold_policy,
                },
                personnel: step.personnel.clone(),
                material: MaterialSpec {
                    consumes: step.consumes.clone(),
                    produces: step.produces.clone(),
                    sample_flow,
                },
                time: TimeSpec {
                    watch_until_confirmation: false,
                    work_ticks: step.work_ticks,
                    auto_ticks: step.auto_ticks,
                    unload_ticks: step.unload_ticks,
                    release_tick: order.release_tick,
                    due_tick: order.due_tick,
                    interrupt_policy: step.interrupt_policy,
                },
                cost,
            }),
        });
    }

    let edges = sop
        .edges
        .iter()
        .map(|e| PrecedenceEdge {
            from: step_task_ids[&e.from_step],
            to: step_task_ids[&e.to_step],
            kind: e.kind,
            min_lag: e.min_lag,
            max_lag: e.max_lag,
            window_policy: e.window_policy,
        })
        .collect();
    let next_tid = base_task_id.saturating_add(1 + sop.steps.len() as u64);
    Ok((root_id, TaskGraphDef { nodes, edges }, next_tid))
}

fn lower_step_sample_flow(
    sop_id: SopId,
    order: &BatchOrderDef,
    step: &SopStepDef,
    step_targets: &BTreeMap<u32, FacilityTarget>,
) -> Result<SampleFlowSpec, String> {
    match step.sample_mode {
        SopSampleMode::None => Ok(SampleFlowSpec::None),
        SopSampleMode::FromStorage { sample_slot } => Ok(SampleFlowSpec::Single {
            sample_id: order.samples[sample_slot],
            source_station: None,
            followup: None,
        }),
        SopSampleMode::FromStepOutput {
            sample_slot,
            from_step_key,
        } => {
            let src = match step_targets.get(&from_step_key) {
                Some(FacilityTarget::Station { station_id }) => *station_id,
                _ => {
                    return Err(format!(
                        "{sop_id} step {} FromStepOutput({from_step_key}) requires single resolved upstream station",
                        step.key
                    ));
                }
            };
            Ok(SampleFlowSpec::Single {
                sample_id: order.samples[sample_slot],
                source_station: Some(src),
                followup: None,
            })
        }
    }
}
