use crate::ids::{
    AssignmentId, MaterialId, OperationId, OrderId, ReservationTokenId, SampleId, StationId,
    ToolId, WorkerId,
};
use crate::jobs::{Assignment, AssignmentStep, Operation, OrderPriority, OrderStatus};
use crate::resources::{
    MaterialLedger, ReservationIndex, ReservationOwner, ReservationTarget, ResourceRequest,
    SampleLocation, SharedTool, SharedToolState,
};
use crate::scenario::{Scenario, StationAvailability, StationKind, WorkCategory};
use crate::spatial::{GridMap, GridPos, WorkerMotion};
use crate::think_tree::{AttendanceState, PersonalActivityKind, WorkerColonyState};
use crate::time::SimTime;
use crate::view::{StationMetricsView, WaitingKind, WaitingReason, WorkerMetricsView};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StationCleanliness {
    Clean,
    Dirty {
        since_ms: SimTime,
    },
    CleaningInProgress {
        worker_id: WorkerId,
        tool_id: ToolId,
        operation_id: OperationId,
    },
    WaitingToolReturn {
        worker_id: WorkerId,
        tool_id: ToolId,
        assignment_id: AssignmentId,
    },
}

impl StationCleanliness {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Dirty { .. } => "dirty",
            Self::CleaningInProgress { .. } => "cleaning_in_progress",
            Self::WaitingToolReturn { .. } => "waiting_tool_return",
        }
    }

    pub fn label_zh(&self) -> &'static str {
        match self {
            Self::Clean => "已清洁",
            Self::Dirty { .. } => "待清洁",
            Self::CleaningInProgress { .. } => "清洁中",
            Self::WaitingToolReturn { .. } => "待归还清洁工具",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcessSlot {
    Empty,
    ManualLoading {
        sample_id: SampleId,
        worker_id: WorkerId,
        operation_id: OperationId,
    },
    AutoRunning {
        sample_id: SampleId,
        operation_id: OperationId,
    },
    OutputReady {
        sample_id: SampleId,
        ready_since_ms: SimTime,
    },
}

impl ProcessSlot {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::ManualLoading { .. } => "manual_loading",
            Self::AutoRunning { .. } => "auto_running",
            Self::OutputReady { .. } => "output_ready",
        }
    }

    pub fn label_zh(&self) -> &'static str {
        match self {
            Self::Empty => "空闲",
            Self::ManualLoading { .. } => "人工上机中",
            Self::AutoRunning { .. } => "无人值守运行中",
            Self::OutputReady { .. } => "产物待取走",
        }
    }

    pub fn sample_id(&self) -> Option<SampleId> {
        match self {
            Self::Empty => None,
            Self::ManualLoading { sample_id, .. }
            | Self::AutoRunning { sample_id, .. }
            | Self::OutputReady { sample_id, .. } => Some(*sample_id),
        }
    }

    pub fn operation_id(&self) -> Option<OperationId> {
        match self {
            Self::ManualLoading { operation_id, .. } | Self::AutoRunning { operation_id, .. } => {
                Some(*operation_id)
            }
            Self::Empty | Self::OutputReady { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationFault {
    pub injected_at_ms: SimTime,
    pub reason_zh: String,
    pub auto_repair_at_ms: Option<SimTime>,
    pub repair_generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    pub id: StationId,
    pub name_zh: String,
    pub kind: StationKind,
    pub footprint: Vec<GridPos>,
    pub entry_pos: GridPos,
    pub availability: StationAvailability,
    pub clean_ms: u64,
    pub archive_capacity: Option<u32>,
    pub cleanliness: StationCleanliness,
    /// Increments only when an output pickup creates a new dirty episode.
    #[serde(default)]
    pub cleaning_cycle: u64,
    pub slot: ProcessSlot,
    pub fault: Option<StationFault>,
    pub next_repair_generation: u64,
    pub stored_samples: BTreeSet<SampleId>,
    pub archived_samples: BTreeSet<SampleId>,
    pub metrics_base: StationMetricsView,
    pub metrics_last_updated_ms: SimTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facility_capacity: Option<u8>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub facility_occupants: BTreeSet<WorkerId>,
}

impl StationState {
    pub fn current_operation_id(&self) -> Option<OperationId> {
        if let Some(op_id) = self.slot.operation_id() {
            return Some(op_id);
        }
        if let StationCleanliness::CleaningInProgress { operation_id, .. } = self.cleanliness {
            return Some(operation_id);
        }
        None
    }

    pub fn flush_metrics(&mut self, reservations: &ReservationIndex, now: SimTime) {
        let dt = now.saturating_sub(self.metrics_last_updated_ms);
        if dt > 0 && self.kind.is_processing() {
            if self.fault.is_some() {
                self.metrics_base.faulted_ms += dt;
            } else {
                match self.slot {
                    ProcessSlot::ManualLoading { .. } => self.metrics_base.manual_work_ms += dt,
                    ProcessSlot::AutoRunning { .. } => self.metrics_base.auto_run_ms += dt,
                    ProcessSlot::OutputReady { .. } => self.metrics_base.output_blocked_ms += dt,
                    ProcessSlot::Empty => match self.cleanliness {
                        StationCleanliness::CleaningInProgress { .. }
                        | StationCleanliness::WaitingToolReturn { .. } => {
                            self.metrics_base.cleaning_ms += dt
                        }
                        StationCleanliness::Dirty { .. } => self.metrics_base.dirty_wait_ms += dt,
                        StationCleanliness::Clean => {
                            if reservations.station_tokens.contains_key(&self.id) {
                                self.metrics_base.reserved_ms += dt;
                            }
                        }
                    },
                }
            }
        }
        self.metrics_last_updated_ms = now;
    }

    pub fn metrics_at(&self, reservations: &ReservationIndex, now: SimTime) -> StationMetricsView {
        let mut copy = self.clone();
        copy.flush_metrics(reservations, now);
        copy.metrics_base
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerState {
    pub id: WorkerId,
    pub name_zh: String,
    pub pos: GridPos,
    pub walk_ms_per_tile: u64,
    pub active: bool,
    pub preferences: BTreeMap<WorkCategory, u8>,
    pub assignment_id: Option<AssignmentId>,
    pub motion: Option<WorkerMotion>,
    pub carried_sample: Option<SampleId>,
    pub carried_tool: Option<ToolId>,
    pub metrics_base: WorkerMetricsView,
    pub metrics_last_updated_ms: SimTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colony: Option<WorkerColonyState>,
}

impl WorkerState {
    pub fn flush_metrics(
        &mut self,
        assignments: &BTreeMap<AssignmentId, Assignment>,
        operations: &BTreeMap<OperationId, Operation>,
        now: SimTime,
    ) {
        let dt = now.saturating_sub(self.metrics_last_updated_ms);
        if dt > 0 {
            if self.motion.is_some() {
                self.metrics_base.walking_ms += dt;
            } else if let Some(asg_id) = self.assignment_id {
                if let Some(asg) = assignments.get(&asg_id) {
                    match asg.step() {
                        AssignmentStep::WaitStationRepairForSetup { .. }
                        | AssignmentStep::WaitStationRepairForClean { .. } => {
                            self.metrics_base.waiting_fault_ms += dt;
                        }
                        AssignmentStep::PerformingManualStage { operation_id } => {
                            let paused = operations
                                .get(&operation_id)
                                .map(|o| o.paused_by_fault)
                                .unwrap_or(false);
                            if paused {
                                self.metrics_base.waiting_fault_ms += dt;
                            } else {
                                self.metrics_base.manual_work_ms += dt;
                            }
                        }
                        AssignmentStep::PerformingClean { operation_id } => {
                            let paused = operations
                                .get(&operation_id)
                                .map(|o| o.paused_by_fault)
                                .unwrap_or(false);
                            if paused {
                                self.metrics_base.waiting_fault_ms += dt;
                            } else {
                                self.metrics_base.cleaning_ms += dt;
                            }
                        }
                        AssignmentStep::PerformingPersonal { .. } => {
                            self.metrics_base.idle_ms += dt;
                        }
                        _ => self.metrics_base.walking_ms += dt,
                    }
                }
            } else {
                self.metrics_base.idle_ms += dt;
            }
        }
        self.metrics_last_updated_ms = now;
    }

    pub fn metrics_at(
        &self,
        assignments: &BTreeMap<AssignmentId, Assignment>,
        operations: &BTreeMap<OperationId, Operation>,
        now: SimTime,
    ) -> WorkerMetricsView {
        let mut copy = self.clone();
        copy.flush_metrics(assignments, operations, now);
        copy.metrics_base
    }
}

pub fn step_label_zh(step: &AssignmentStep) -> &'static str {
    match step {
        AssignmentStep::Finished => "任务已结束",
        AssignmentStep::WalkToStorageForMaterials { .. } => "前往库房领取耗材",
        AssignmentStep::WalkToSampleSource { .. } => "前往取样",
        AssignmentStep::WalkToTargetStation { .. } => "搬运样品前往目标设备",
        AssignmentStep::WaitStationRepairForSetup { .. } => "在设备入口等待维修后上机",
        AssignmentStep::PerformingManualStage { .. } => "执行人工上机/装样",
        AssignmentStep::WalkToToolDockForCheckout { .. } => "前往工具架领取清洁工具",
        AssignmentStep::WalkToDirtyStation { .. } => "携带清洁工具前往待清洁设备",
        AssignmentStep::WaitStationRepairForClean { .. } => "等待设备维修后执行清洁",
        AssignmentStep::PerformingClean { .. } => "正在清洁设备",
        AssignmentStep::WalkToToolDockForReturn { .. } => "前往工具架归还清洁工具",
        AssignmentStep::WalkToPersonalFacility { .. } => "前往生活/考勤设施",
        AssignmentStep::PerformingPersonal { activity, .. } => activity.label_zh(),
        AssignmentStep::WalkToGateToExit { .. } => "前往园区大门离园下班",
    }
}

pub fn personal_step_duration_hint(activity: PersonalActivityKind) -> u64 {
    activity.duration_ms()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DispatchKey {
    pub worker_pref_rank: u8,
    pub urgency_rank: u8,
    pub stage_reverse: u8,
    pub total_route_tiles: u32,
    pub primary_id: String,
    pub worker_id: WorkerId,
    pub target_station_id: StationId,
}

#[derive(Clone, Debug)]
pub enum CandidateWork {
    AdvanceOrder {
        order_id: OrderId,
        sample_id: SampleId,
        stage_index: usize,
        category: WorkCategory,
        priority: OrderPriority,
        source_station_id: StationId,
        target_station_id: StationId,
        consumables: BTreeMap<MaterialId, u64>,
        storage_id: Option<StationId>,
    },
    CleanStation {
        station_id: StationId,
        tool_id: ToolId,
        dock_id: StationId,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn try_reserve_all(
    owner: ReservationOwner,
    requests: &[ResourceRequest],
    now: SimTime,
    id_counters: &mut crate::ids::IdCounters,
    reservations: &mut ReservationIndex,
    workers: &BTreeMap<WorkerId, WorkerState>,
    samples: &BTreeMap<SampleId, crate::resources::Sample>,
    stations: &BTreeMap<StationId, StationState>,
    materials: &mut BTreeMap<MaterialId, MaterialLedger>,
    tools: &BTreeMap<ToolId, SharedTool>,
) -> Result<Vec<ReservationTokenId>, String> {
    let mut req_workers = BTreeSet::new();
    let mut req_samples = BTreeSet::new();
    let mut req_stations = BTreeSet::new();
    let mut req_tools = BTreeSet::new();
    let mut req_facilities = BTreeSet::new();
    let mut req_materials: BTreeMap<MaterialId, u64> = BTreeMap::new();

    // Pass 1: validate internal conflicts and live availability without mutating anything.
    for req in requests {
        match req {
            ResourceRequest::Worker(wid) => {
                if !req_workers.insert(wid.clone()) {
                    return Err(format!("duplicate worker request {wid}"));
                }
                let w = workers
                    .get(wid)
                    .ok_or_else(|| format!("unknown worker {wid}"))?;
                // This layer checks physical exclusivity. Permission to take
                // lab work belongs to the shared task-claim validator; paused
                // workers can still eat, rest, and clock out.
                if w.assignment_id.is_some() {
                    return Err(format!("worker {wid} unavailable"));
                }
                if reservations.worker_tokens.contains_key(wid) {
                    return Err(format!("worker {wid} already reserved"));
                }
            }
            ResourceRequest::SamplePickup(sid) => {
                if !req_samples.insert(*sid) {
                    return Err(format!("duplicate sample request {sid}"));
                }
                let s = samples
                    .get(sid)
                    .ok_or_else(|| format!("unknown sample {sid}"))?;
                match &s.location {
                    SampleLocation::Stored { .. } => {}
                    SampleLocation::OnStation { station_id } => {
                        let st = stations
                            .get(station_id)
                            .ok_or_else(|| format!("unknown station {station_id}"))?;
                        if !matches!(st.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == *sid)
                        {
                            return Err(format!("sample {sid} on station {station_id} not ready"));
                        }
                    }
                    _ => {
                        return Err(format!(
                            "sample {sid} cannot be picked up from current location"
                        ));
                    }
                }
                if reservations.sample_tokens.contains_key(sid) {
                    return Err(format!("sample {sid} already reserved"));
                }
            }
            ResourceRequest::MaterialShelf { material_id, qty } => {
                if *qty == 0 {
                    return Err(format!("zero quantity material request for {material_id}"));
                }
                let sum = req_materials.entry(material_id.clone()).or_insert(0);
                *sum = sum
                    .checked_add(*qty)
                    .ok_or_else(|| format!("material request total overflow for {material_id}"))?;
                let ledger = materials
                    .get(material_id)
                    .ok_or_else(|| format!("unknown material {material_id}"))?;
                if ledger.reservable() < *sum {
                    return Err(format!(
                        "insufficient reservable {} (need {}, have {})",
                        material_id,
                        *sum,
                        ledger.reservable()
                    ));
                }
            }
            ResourceRequest::StationCapacity(stid) => {
                if !req_stations.insert(stid.clone()) {
                    return Err(format!("duplicate station request {stid}"));
                }
                let st = stations
                    .get(stid)
                    .ok_or_else(|| format!("unknown station {stid}"))?;
                if st.availability != StationAvailability::Active || st.fault.is_some() {
                    return Err(format!("station {stid} not active/healthy"));
                }
                if st.kind == StationKind::Archive {
                    let cap = st.archive_capacity.unwrap_or(0) as usize;
                    if st.archived_samples.len() >= cap {
                        return Err(format!("archive station {stid} full"));
                    }
                } else {
                    if !matches!(st.slot, ProcessSlot::Empty)
                        || !matches!(st.cleanliness, StationCleanliness::Clean)
                    {
                        return Err(format!("station {stid} not empty+clean"));
                    }
                }
                if reservations.station_tokens.contains_key(stid) {
                    return Err(format!("station {stid} already reserved"));
                }
            }
            ResourceRequest::StationClean(stid) => {
                if !req_stations.insert(stid.clone()) {
                    return Err(format!("duplicate station clean request {stid}"));
                }
                let st = stations
                    .get(stid)
                    .ok_or_else(|| format!("unknown station {stid}"))?;
                if st.fault.is_some()
                    || !matches!(st.slot, ProcessSlot::Empty)
                    || !matches!(st.cleanliness, StationCleanliness::Dirty { .. })
                {
                    return Err(format!("station {stid} not ready for cleaning"));
                }
                if reservations.station_tokens.contains_key(stid) {
                    return Err(format!("station {stid} already reserved"));
                }
            }
            ResourceRequest::FacilitySlot(stid) => {
                if !req_facilities.insert(stid.clone()) {
                    return Err(format!("duplicate facility request {stid}"));
                }
                let station = stations
                    .get(stid)
                    .ok_or_else(|| format!("unknown facility {stid}"))?;
                if !matches!(
                    station.kind,
                    StationKind::Cafeteria
                        | StationKind::Restroom
                        | StationKind::Lounge
                        | StationKind::Timeclock
                ) || station.availability != StationAvailability::Active
                    || station.fault.is_some()
                {
                    return Err(format!("facility {stid} is unavailable"));
                }
                let count = reservations
                    .facility_tokens
                    .get(stid)
                    .map_or(0, BTreeSet::len);
                if count >= station.facility_capacity.unwrap_or(4) as usize {
                    return Err(format!("facility {stid} has no reservable places"));
                }
            }
            ResourceRequest::SharedTool(tid) => {
                if !req_tools.insert(tid.clone()) {
                    return Err(format!("duplicate tool request {tid}"));
                }
                let tool = tools
                    .get(tid)
                    .ok_or_else(|| format!("unknown tool {tid}"))?;
                if !tool.accepting_reservations
                    || !matches!(tool.state, SharedToolState::Docked { .. })
                {
                    return Err(format!("tool {tid} unavailable"));
                }
                if reservations.tool_tokens.contains_key(tid) {
                    return Err(format!("tool {tid} already reserved"));
                }
            }
        }
    }

    // Pass 2: atomic commit.
    let mut tokens = Vec::with_capacity(requests.len());
    for req in requests {
        let token = id_counters.alloc_reservation();
        let target = match req {
            ResourceRequest::Worker(wid) => {
                reservations.worker_tokens.insert(wid.clone(), token);
                ReservationTarget::Worker {
                    worker_id: wid.clone(),
                }
            }
            ResourceRequest::SamplePickup(sid) => {
                reservations.sample_tokens.insert(*sid, token);
                ReservationTarget::SamplePickup { sample_id: *sid }
            }
            ResourceRequest::MaterialShelf { material_id, qty } => {
                materials
                    .get_mut(material_id)
                    .expect("validated")
                    .reserved_on_shelf
                    .insert(token, *qty);
                ReservationTarget::MaterialShelf {
                    material_id: material_id.clone(),
                    qty: *qty,
                }
            }
            ResourceRequest::StationCapacity(stid) => {
                reservations.station_tokens.insert(stid.clone(), token);
                ReservationTarget::StationCapacity {
                    station_id: stid.clone(),
                }
            }
            ResourceRequest::StationClean(stid) => {
                reservations.station_tokens.insert(stid.clone(), token);
                ReservationTarget::StationClean {
                    station_id: stid.clone(),
                }
            }
            ResourceRequest::FacilitySlot(stid) => {
                reservations
                    .facility_tokens
                    .entry(stid.clone())
                    .or_default()
                    .insert(token);
                ReservationTarget::FacilitySlot {
                    station_id: stid.clone(),
                }
            }
            ResourceRequest::SharedTool(tid) => {
                reservations.tool_tokens.insert(tid.clone(), token);
                ReservationTarget::SharedTool {
                    tool_id: tid.clone(),
                }
            }
        };
        reservations.records.insert(
            token,
            crate::resources::ReservationRecord {
                token,
                owner: owner.clone(),
                target,
                created_at_ms: now,
            },
        );
        tokens.push(token);
    }

    Ok(tokens)
}

pub fn compute_route_tiles(
    grid: &GridMap,
    worker_pos: GridPos,
    waypoints: &[GridPos],
) -> Option<u32> {
    let mut cur = worker_pos;
    let mut sum = 0u32;
    for &wp in waypoints {
        let d = grid.tile_distance(cur, wp)?;
        sum = sum.saturating_add(d);
        cur = wp;
    }
    Some(sum)
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_waiting_reasons(
    scenario: &Scenario,
    now: SimTime,
    orders: &BTreeMap<OrderId, crate::jobs::ExperimentOrder>,
    samples: &BTreeMap<SampleId, crate::resources::Sample>,
    stations: &BTreeMap<StationId, StationState>,
    materials: &BTreeMap<MaterialId, MaterialLedger>,
    workers: &BTreeMap<WorkerId, WorkerState>,
    tools: &BTreeMap<ToolId, SharedTool>,
    reservations: &ReservationIndex,
    waiting_since: &BTreeMap<(String, String, WaitingKind), SimTime>,
) -> Vec<(String, WaitingReason)> {
    let mut out = Vec::new();
    let recipe_map: BTreeMap<_, _> = scenario.recipes.iter().map(|r| (&r.id, r)).collect();

    let mut push_reason = |subject: String,
                           kind: WaitingKind,
                           resource_id: String,
                           blocking_ids: Vec<String>,
                           detail_zh: String| {
        let since_ms = waiting_since
            .get(&(subject.clone(), resource_id.clone(), kind))
            .copied()
            .unwrap_or(now);
        out.push((
            subject.clone(),
            WaitingReason {
                kind,
                label_zh: kind.label_zh().to_string(),
                subject_id: subject,
                resource_id,
                blocking_ids,
                since_ms,
                detail_zh,
            },
        ));
    };

    // Check active orders whose sample is waiting to advance.
    for order in orders.values() {
        if !matches!(order.status, OrderStatus::Active) {
            continue;
        }
        let Some(sample) = samples.get(&order.sample_id) else {
            continue;
        };
        if reservations.sample_tokens.contains_key(&sample.id) {
            continue;
        }
        match &sample.location {
            SampleLocation::Carried { .. } | SampleLocation::Archived { .. } => continue,
            SampleLocation::OnStation { station_id } => {
                if let Some(st) = stations.get(station_id)
                    && !matches!(st.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == sample.id)
                {
                    continue;
                }
            }
            SampleLocation::Stored { .. } => {}
        }

        let Some(recipe) = recipe_map.get(&order.recipe_id) else {
            continue;
        };
        let Some(stage) = recipe.stages.get(order.current_stage_index) else {
            continue;
        };

        let subj = order.id.to_string();

        // 1. Missing materials
        for (mat_id, &qty) in &stage.consumables {
            if let Some(ledger) = materials.get(mat_id) {
                let avail = ledger.reservable();
                if avail < qty {
                    push_reason(
                        subj.clone(),
                        WaitingKind::MissingMaterial,
                        mat_id.to_string(),
                        vec![mat_id.to_string()],
                        format!(
                            "工序「{}」需要 {} {} {}，当前可预约库存 {}",
                            stage.name_zh, qty, ledger.unit_zh, ledger.name_zh, avail
                        ),
                    );
                }
            }
        }

        // 2. Target station availability & blocking conditions
        let matching_stations: Vec<&StationState> = stations
            .values()
            .filter(|s| s.kind == stage.station_kind)
            .collect();

        let active_stations: Vec<&StationState> = matching_stations
            .iter()
            .copied()
            .filter(|s| s.availability == StationAvailability::Active)
            .collect();

        if active_stations.is_empty() {
            let ids: Vec<String> = matching_stations.iter().map(|s| s.id.to_string()).collect();
            push_reason(
                subj.clone(),
                WaitingKind::NoActiveStation,
                stage.station_kind.label_zh().to_string(),
                ids,
                format!(
                    "所有{}当前均处于备用或停接新单状态",
                    stage.station_kind.label_zh()
                ),
            );
        } else {
            let any_ready_now = active_stations.iter().any(|st| {
                st.fault.is_none()
                    && !reservations.station_tokens.contains_key(&st.id)
                    && if st.kind == StationKind::Archive {
                        st.archived_samples.len() < st.archive_capacity.unwrap_or(0) as usize
                    } else {
                        matches!(st.slot, ProcessSlot::Empty)
                            && matches!(st.cleanliness, StationCleanliness::Clean)
                    }
            });

            if !any_ready_now {
                for st in &active_stations {
                    if st.fault.is_some() {
                        push_reason(
                            subj.clone(),
                            WaitingKind::StationFaulted,
                            st.id.to_string(),
                            vec![st.id.to_string()],
                            format!("{}({})故障待修", st.name_zh, st.id),
                        );
                    } else if let ProcessSlot::OutputReady { sample_id, .. } = st.slot {
                        push_reason(
                            subj.clone(),
                            WaitingKind::StationOutputBlocked,
                            st.id.to_string(),
                            vec![sample_id.to_string()],
                            format!(
                                "{}({})输出槽被样品 {} 占满，等待下游取走",
                                st.name_zh, st.id, sample_id
                            ),
                        );
                    } else if !matches!(st.cleanliness, StationCleanliness::Clean) {
                        push_reason(
                            subj.clone(),
                            WaitingKind::StationDirty,
                            st.id.to_string(),
                            vec![st.id.to_string()],
                            format!(
                                "{}({})状态为「{}」",
                                st.name_zh,
                                st.id,
                                st.cleanliness.label_zh()
                            ),
                        );
                    } else {
                        let mut blockers = Vec::new();
                        if let Some(tok) = reservations.station_tokens.get(&st.id) {
                            blockers.push(tok.to_string());
                        }
                        if let Some(sid) = st.slot.sample_id() {
                            blockers.push(sid.to_string());
                        }
                        push_reason(
                            subj.clone(),
                            WaitingKind::StationCapacityBusy,
                            st.id.to_string(),
                            blockers,
                            format!("{}({})正在运行或已预占", st.name_zh, st.id),
                        );
                    }
                }
            }
        }

        // 3. Available capable worker check
        let has_worker = workers.values().any(|w| {
            w.active
                && w.assignment_id.is_none()
                && w.colony
                    .as_ref()
                    .map(|c| c.attendance == AttendanceState::OnDuty)
                    .unwrap_or(true)
                && w.preferences.get(&stage.category).copied().unwrap_or(0) > 0
        });
        if !has_worker {
            let all_paused = workers.values().all(|w| !w.active);
            let kind = if all_paused {
                WaitingKind::WorkerPaused
            } else {
                WaitingKind::NoAvailableWorker
            };
            let busy_workers: Vec<String> = workers.values().map(|w| w.id.to_string()).collect();
            push_reason(
                subj.clone(),
                kind,
                stage.category.label_zh().to_string(),
                busy_workers,
                format!(
                    "当前无空闲且开启「{}」偏好的人员",
                    stage.category.label_zh()
                ),
            );
        }
    }

    // Check dirty stations waiting to be cleaned.
    for st in stations.values() {
        if !st.kind.is_processing() {
            continue;
        }
        if !matches!(st.cleanliness, StationCleanliness::Dirty { .. })
            || !matches!(st.slot, ProcessSlot::Empty)
            || reservations.station_tokens.contains_key(&st.id)
        {
            continue;
        }
        let subj = st.id.to_string();
        if st.fault.is_some() {
            push_reason(
                subj.clone(),
                WaitingKind::StationFaulted,
                st.id.to_string(),
                vec![st.id.to_string()],
                format!("{}({})故障中，暂不能清洁", st.name_zh, st.id),
            );
        }
        let free_tool = tools.values().any(|t| {
            t.accepting_reservations
                && matches!(t.state, SharedToolState::Docked { .. })
                && !reservations.tool_tokens.contains_key(&t.id)
        });
        if !free_tool {
            let all_paused = tools.values().all(|t| !t.accepting_reservations);
            let kind = if all_paused {
                WaitingKind::ToolReservationsPaused
            } else {
                WaitingKind::CleaningToolBusy
            };
            let tool_ids: Vec<String> = tools.values().map(|t| t.id.to_string()).collect();
            push_reason(
                subj.clone(),
                kind,
                "shared_tool".to_string(),
                tool_ids,
                if all_paused {
                    "共享清洁工具暂停接受新预约".to_string()
                } else {
                    "共享清洁工具正在被其他清洁任务占用".to_string()
                },
            );
        }
        let has_cleaner = workers.values().any(|w| {
            w.active
                && w.assignment_id.is_none()
                && w.colony
                    .as_ref()
                    .map(|c| c.attendance == AttendanceState::OnDuty)
                    .unwrap_or(true)
                && w.preferences
                    .get(&WorkCategory::Cleaning)
                    .copied()
                    .unwrap_or(0)
                    > 0
        });
        if !has_cleaner {
            let all_paused = workers.values().all(|w| !w.active);
            let kind = if all_paused {
                WaitingKind::WorkerPaused
            } else {
                WaitingKind::NoAvailableWorker
            };
            push_reason(
                subj,
                kind,
                WorkCategory::Cleaning.label_zh().to_string(),
                workers.keys().map(|w| w.to_string()).collect(),
                "当前无空闲且开启清洁偏好的人员".to_string(),
            );
        }
    }

    out
}
