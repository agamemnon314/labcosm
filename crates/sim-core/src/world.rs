use crate::commands::{
    AdvanceReport, COMMAND_LOG_SCHEMA_VERSION, Command, CommandLogFile, CommandLogOrigin,
    CommandLogRecord, CommandOutcome, ENGINE_SEMANTICS_VERSION,
};
use crate::event::{EventPayload, EventPhase, EventQueue, MAX_SYNC_CHAIN_STEPS, ScheduledEvent};
use crate::hash::{CANONICAL_HASH_VERSION, StateHash};
use crate::ids::{
    AssignmentId, IdCounters, MaterialId, OperationId, OrderId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
use crate::jobs::{
    Assignment, AssignmentStep, ExperimentOrder, Operation, OperationKind, OrderPriority,
    OrderStatus, WorkRequest, WorkRequestKind,
};
use crate::lab::{
    CandidateWork, DispatchKey, ProcessSlot, StationCleanliness, StationFault, StationState,
    WorkerState, evaluate_waiting_reasons, step_label_zh, try_reserve_all,
};
use crate::resources::{
    MaterialLedger, ReservationIndex, ReservationOwner, ReservationTarget, ResourceRequest, Sample,
    SampleLocation, SharedTool, SharedToolState,
};
use crate::scenario::{Scenario, ScenarioError, StationAvailability, StationKind, WorkCategory};
use crate::snapshot::{
    BranchComparisonReport, BranchRunSummary, CanonicalWorldState, ReplayReport,
    SNAPSHOT_SCHEMA_VERSION, Snapshot, SnapshotError, WaitingSinceEntry,
};
use crate::spatial::{GridMap, GridPos, WorkerMotion};
use crate::time::SimTime;
use crate::view::{
    AuditEvent, AuditEventKind, MaterialView, OrderView, ReservationView, SampleView, StationView,
    ToolView, WaitingKind, WaitingReason, WorkerView, WorldSummaryView, WorldView,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_RECENT_AUDIT_EVENTS: usize = 250;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimError {
    Scenario(ScenarioError),
    Snapshot(SnapshotError),
    TimeWentBackwards {
        current_ms: SimTime,
        target_ms: SimTime,
    },
    SyncActionChainLimitExceeded {
        detail: String,
    },
    InvariantViolation {
        message: String,
    },
    ReplayMismatch {
        message: String,
    },
    Serialization(String),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scenario(e) => write!(f, "scenario error: {e}"),
            Self::Snapshot(e) => write!(f, "snapshot error: {e}"),
            Self::TimeWentBackwards {
                current_ms,
                target_ms,
            } => write!(f, "target time {target_ms} < current {current_ms}"),
            Self::SyncActionChainLimitExceeded { detail } => {
                write!(f, "synchronous action chain limit exceeded: {detail}")
            }
            Self::InvariantViolation { message } => write!(f, "invariant error: {message}"),
            Self::ReplayMismatch { message } => write!(f, "replay mismatch: {message}"),
            Self::Serialization(m) => write!(f, "serialization error: {m}"),
        }
    }
}

impl std::error::Error for SimError {}

impl From<ScenarioError> for SimError {
    fn from(value: ScenarioError) -> Self {
        Self::Scenario(value)
    }
}

impl From<SnapshotError> for SimError {
    fn from(value: SnapshotError) -> Self {
        Self::Snapshot(value)
    }
}

#[derive(Clone, Debug)]
pub struct World {
    scenario: Scenario,
    scenario_hash: StateHash,
    grid: GridMap,
    now_ms: SimTime,
    id_counters: IdCounters,
    next_event_sequence: u64,
    next_command_sequence: u64,
    pending_dispatch_at: Option<SimTime>,
    events_processed_total: u64,
    stations: BTreeMap<StationId, StationState>,
    workers: BTreeMap<WorkerId, WorkerState>,
    samples: BTreeMap<SampleId, Sample>,
    orders: BTreeMap<OrderId, ExperimentOrder>,
    materials: BTreeMap<MaterialId, MaterialLedger>,
    tools: BTreeMap<ToolId, SharedTool>,
    work_requests: BTreeMap<WorkRequestId, WorkRequest>,
    assignments: BTreeMap<AssignmentId, Assignment>,
    operations: BTreeMap<OperationId, Operation>,
    reservations: ReservationIndex,
    event_queue: EventQueue,
    waiting_since: BTreeMap<(String, String, WaitingKind), SimTime>,
    audit_log: Vec<AuditEvent>,
    next_audit_seq: u64,
    command_records: Vec<CommandLogRecord>,
    origin_info: CommandLogOrigin,
}

impl World {
    pub fn new(scenario: Scenario) -> Result<Self, ScenarioError> {
        let grid = scenario.validate()?;
        let scenario_hash = scenario.canonical_hash()?;

        let mut stations = BTreeMap::new();
        for st in &scenario.stations {
            stations.insert(
                st.id.clone(),
                StationState {
                    id: st.id.clone(),
                    name_zh: st.name_zh.clone(),
                    kind: st.kind,
                    footprint: st.footprint.clone(),
                    entry_pos: st.entry_pos,
                    availability: st.initial_availability,
                    clean_ms: st.clean_ms,
                    archive_capacity: st.archive_capacity,
                    cleanliness: StationCleanliness::Clean,
                    slot: ProcessSlot::Empty,
                    fault: None,
                    next_repair_generation: 1,
                    stored_samples: BTreeSet::new(),
                    archived_samples: BTreeSet::new(),
                    metrics_base: Default::default(),
                    metrics_last_updated_ms: SimTime::ZERO,
                },
            );
        }

        let mut materials = BTreeMap::new();
        for mat in &scenario.materials {
            materials.insert(
                mat.id.clone(),
                MaterialLedger::new(
                    mat.id.clone(),
                    mat.name_zh.clone(),
                    mat.unit_zh.clone(),
                    mat.initial_stock,
                ),
            );
        }

        let mut tools = BTreeMap::new();
        for t in &scenario.tools {
            tools.insert(
                t.id.clone(),
                SharedTool {
                    id: t.id.clone(),
                    name_zh: t.name_zh.clone(),
                    dock_station_id: t.dock_station_id.clone(),
                    accepting_reservations: t.initially_accepting,
                    state: SharedToolState::Docked {
                        dock_id: t.dock_station_id.clone(),
                    },
                },
            );
        }

        let mut workers = BTreeMap::new();
        for w in &scenario.workers {
            workers.insert(
                w.id.clone(),
                WorkerState {
                    id: w.id.clone(),
                    name_zh: w.name_zh.clone(),
                    pos: w.start_pos,
                    walk_ms_per_tile: w.walk_ms_per_tile,
                    active: w.initially_active,
                    preferences: w.preferences.clone(),
                    assignment_id: None,
                    motion: None,
                    carried_sample: None,
                    carried_tool: None,
                    metrics_base: Default::default(),
                    metrics_last_updated_ms: SimTime::ZERO,
                },
            );
        }

        let mut world = Self {
            scenario: scenario.clone(),
            scenario_hash: scenario_hash.clone(),
            grid,
            now_ms: SimTime::ZERO,
            id_counters: IdCounters::default(),
            next_event_sequence: 1,
            next_command_sequence: 1,
            pending_dispatch_at: None,
            events_processed_total: 0,
            stations,
            workers,
            samples: BTreeMap::new(),
            orders: BTreeMap::new(),
            materials,
            tools,
            work_requests: BTreeMap::new(),
            assignments: BTreeMap::new(),
            operations: BTreeMap::new(),
            reservations: ReservationIndex::default(),
            event_queue: EventQueue::new(),
            waiting_since: BTreeMap::new(),
            audit_log: Vec::new(),
            next_audit_seq: 1,
            command_records: Vec::new(),
            origin_info: CommandLogOrigin::Scenario { scenario_hash },
        };

        world.push_audit(
            AuditEventKind::WorldInitialized,
            "system",
            vec![scenario.scenario_id.clone()],
            "init",
            format!("初始化场景「{}」", scenario.name_zh),
        );

        let storage_id = world
            .default_storage_id()
            .ok_or_else(|| ScenarioError::new("scenario missing Storage station"))?;

        for ord in &scenario.initial_orders {
            world
                .create_order_with_raw_sample(
                    Some(ord.order_code.clone()),
                    &ord.recipe_id,
                    ord.priority,
                    &storage_id,
                    "init",
                )
                .map_err(ScenarioError::new)?;
        }

        world.schedule_dispatch(SimTime::ZERO);
        world
            .advance_to(SimTime::ZERO)
            .map_err(|e| ScenarioError::new(e.to_string()))?;
        world
            .validate_invariants()
            .map_err(|e| ScenarioError::new(e.to_string()))?;

        Ok(world)
    }

    pub fn now(&self) -> SimTime {
        self.now_ms
    }

    pub fn scenario_hash(&self) -> &StateHash {
        &self.scenario_hash
    }

    pub fn fork(&self) -> Self {
        self.clone()
    }

    pub fn state_hash(&self) -> StateHash {
        let state = self.canonical_state();
        let bytes = serde_json::to_vec(&state).expect("canonical state serializes cleanly");
        StateHash::from_canonical_bytes(&bytes)
    }

    pub fn snapshot(&self) -> Result<Snapshot, SimError> {
        self.validate_invariants()?;
        let state = self.canonical_state();
        let bytes =
            serde_json::to_vec(&state).map_err(|e| SimError::Serialization(e.to_string()))?;
        let expected_state_hash = StateHash::from_canonical_bytes(&bytes);
        Ok(Snapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION.to_string(),
            engine_semantics_version: ENGINE_SEMANTICS_VERSION.to_string(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_string(),
            scenario: self.scenario.clone(),
            state,
            expected_state_hash,
            audit_log: self.audit_log.clone(),
            command_records: self.command_records.clone(),
        })
    }

    pub fn restore(snapshot: Snapshot) -> Result<Self, SnapshotError> {
        if snapshot.schema_version != SNAPSHOT_SCHEMA_VERSION {
            return Err(SnapshotError::new(format!(
                "unsupported snapshot schema_version {:?}, expected {:?}",
                snapshot.schema_version, SNAPSHOT_SCHEMA_VERSION
            )));
        }
        if snapshot.engine_semantics_version != ENGINE_SEMANTICS_VERSION {
            return Err(SnapshotError::new(format!(
                "unsupported engine_semantics_version {:?}",
                snapshot.engine_semantics_version
            )));
        }
        if snapshot.canonical_hash_version != CANONICAL_HASH_VERSION {
            return Err(SnapshotError::new(format!(
                "unsupported canonical_hash_version {:?}",
                snapshot.canonical_hash_version
            )));
        }

        let grid = snapshot
            .scenario
            .validate()
            .map_err(|e| SnapshotError::new(format!("invalid scenario inside snapshot: {e}")))?;
        let computed_scenario_hash = snapshot
            .scenario
            .canonical_hash()
            .map_err(|e| SnapshotError::new(e.to_string()))?;
        if computed_scenario_hash != snapshot.state.scenario_hash {
            return Err(SnapshotError::new(format!(
                "snapshot scenario_hash mismatch: state has {}, computed {}",
                snapshot.state.scenario_hash, computed_scenario_hash
            )));
        }

        let state_bytes = serde_json::to_vec(&snapshot.state)
            .map_err(|e| SnapshotError::new(format!("failed to re-encode canonical state: {e}")))?;
        let actual_hash = StateHash::from_canonical_bytes(&state_bytes);
        if actual_hash != snapshot.expected_state_hash {
            return Err(SnapshotError::new(format!(
                "snapshot state hash mismatch: expected {}, computed {}",
                snapshot.expected_state_hash, actual_hash
            )));
        }

        // Validate monotonic counters and event timestamps before constructing World.
        if snapshot.state.next_event_sequence == 0 || snapshot.state.next_command_sequence == 0 {
            return Err(SnapshotError::new("sequence counters must be >= 1"));
        }
        for ev in &snapshot.state.event_queue {
            if ev.time_ms < snapshot.state.now_ms {
                return Err(SnapshotError::new(format!(
                    "event {} scheduled in the past ({} < {})",
                    ev.event_sequence, ev.time_ms, snapshot.state.now_ms
                )));
            }
            if ev.event_sequence >= snapshot.state.next_event_sequence {
                return Err(SnapshotError::new(format!(
                    "event_sequence {} >= next_event_sequence {}",
                    ev.event_sequence, snapshot.state.next_event_sequence
                )));
            }
        }

        let next_audit_seq = snapshot.audit_log.last().map(|e| e.seq + 1).unwrap_or(1);

        let world = Self {
            scenario: snapshot.scenario,
            scenario_hash: snapshot.state.scenario_hash,
            grid,
            now_ms: snapshot.state.now_ms,
            id_counters: snapshot.state.id_counters,
            next_event_sequence: snapshot.state.next_event_sequence,
            next_command_sequence: snapshot.state.next_command_sequence,
            pending_dispatch_at: snapshot.state.pending_dispatch_at,
            events_processed_total: snapshot.state.events_processed_total,
            stations: snapshot.state.stations,
            workers: snapshot.state.workers,
            samples: snapshot.state.samples,
            orders: snapshot.state.orders,
            materials: snapshot.state.materials,
            tools: snapshot.state.tools,
            work_requests: snapshot.state.work_requests,
            assignments: snapshot.state.assignments,
            operations: snapshot.state.operations,
            reservations: snapshot.state.reservations,
            event_queue: EventQueue::from_sorted_vec(snapshot.state.event_queue),
            waiting_since: snapshot
                .state
                .waiting_since
                .into_iter()
                .map(|e| ((e.subject_id, e.resource_id, e.kind), e.since_ms))
                .collect(),
            audit_log: snapshot.audit_log,
            next_audit_seq,
            command_records: Vec::new(),
            origin_info: CommandLogOrigin::Snapshot {
                origin_snapshot_hash: snapshot.expected_state_hash,
                origin_time_ms: snapshot.state.now_ms,
                start_command_sequence: snapshot.state.next_command_sequence,
            },
        };

        world
            .validate_invariants()
            .map_err(|e| SnapshotError::new(format!("restored snapshot failed invariants: {e}")))?;

        Ok(world)
    }

    pub fn command_log(&self) -> CommandLogFile {
        CommandLogFile {
            schema_version: COMMAND_LOG_SCHEMA_VERSION.to_string(),
            engine_semantics_version: ENGINE_SEMANTICS_VERSION.to_string(),
            origin: self.origin_info.clone(),
            records: self.command_records.clone(),
        }
    }

    pub fn advance_to(&mut self, target_ms: SimTime) -> Result<AdvanceReport, SimError> {
        if target_ms < self.now_ms {
            return Err(SimError::TimeWentBackwards {
                current_ms: self.now_ms,
                target_ms,
            });
        }
        let from_ms = self.now_ms;
        let mut events_processed = 0usize;

        while let Some(next_ev) = self.event_queue.peek() {
            if next_ev.time_ms > target_ms {
                break;
            }
            let ev = self.event_queue.pop().expect("peeked");
            self.now_ms = ev.time_ms;
            self.process_event(ev)?;
            events_processed += 1;
            self.events_processed_total += 1;
        }

        self.now_ms = target_ms;
        self.validate_invariants()?;

        Ok(AdvanceReport {
            from_ms,
            to_ms: target_ms,
            events_processed,
            state_hash: self.state_hash(),
        })
    }

    pub fn advance_next_event(&mut self) -> Result<Option<AdvanceReport>, SimError> {
        let Some(next_t) = self.peek_next_effective_event_time() else {
            return Ok(None);
        };
        let report = self.advance_to(next_t)?;
        Ok(Some(report))
    }

    pub fn apply_command_now(&mut self, command: Command) -> Result<CommandOutcome, SimError> {
        let seq = self.next_command_sequence;
        self.next_command_sequence += 1;
        let now = self.now_ms;
        let source_ref = format!("cmd-{seq}");

        let (accepted, reason_code, message_zh, should_dispatch) = match command.clone() {
            Command::AddOrder {
                order_code,
                recipe_id,
                priority,
            } => {
                if !self.scenario.recipes.iter().any(|r| r.id == recipe_id) {
                    (
                        false,
                        "UNKNOWN_RECIPE".to_string(),
                        format!("未知工序模板 {recipe_id}"),
                        false,
                    )
                } else {
                    let storage_id = self.default_storage_id().expect("validated storage");
                    match self.create_order_with_raw_sample(
                        order_code,
                        &recipe_id,
                        priority,
                        &storage_id,
                        &source_ref,
                    ) {
                        Ok((order_id, sample_id)) => (
                            true,
                            "OK".to_string(),
                            format!(
                                "已接收原始样品 {sample_id} 并创建订单 {order_id}（不自动补耗材）"
                            ),
                            true,
                        ),
                        Err(err) => (false, "ORDER_CREATE_FAILED".to_string(), err, false),
                    }
                }
            }
            Command::RestockMaterial {
                material_id,
                quantity,
            } => {
                if quantity == 0 {
                    (
                        false,
                        "INVALID_QUANTITY".to_string(),
                        "补料数量必须大于 0".to_string(),
                        false,
                    )
                } else if let Some(ledger) = self.materials.get_mut(&material_id) {
                    ledger
                        .receive(quantity)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let msg = format!(
                        "已补料 {} {} {}（当前货架可预约 {}）",
                        quantity,
                        ledger.unit_zh,
                        ledger.name_zh,
                        ledger.reservable()
                    );
                    let name_zh = ledger.name_zh.clone();
                    self.push_audit(
                        AuditEventKind::MaterialRestocked,
                        "player",
                        vec![material_id.to_string()],
                        &source_ref,
                        format!("补充 {name_zh} +{quantity}"),
                    );
                    (true, "OK".to_string(), msg, true)
                } else {
                    (
                        false,
                        "UNKNOWN_MATERIAL".to_string(),
                        format!("未知物料 {material_id}"),
                        false,
                    )
                }
            }
            Command::SetOrderPriority { order_id, priority } => {
                if let Some(order) = self.orders.get_mut(&order_id) {
                    if !matches!(order.status, OrderStatus::Active) {
                        (
                            false,
                            "ORDER_ALREADY_COMPLETED".to_string(),
                            format!("订单 {order_id} 已完成，无法调整优先级"),
                            false,
                        )
                    } else {
                        order.priority = priority;
                        self.push_audit(
                            AuditEventKind::PriorityChanged,
                            "player",
                            vec![order_id.to_string()],
                            &source_ref,
                            format!(
                                "订单 {order_id} 优先级设为「{}」（仅影响未领取工作）",
                                priority.label_zh()
                            ),
                        );
                        (
                            true,
                            "OK".to_string(),
                            format!("订单 {order_id} 优先级已调整为「{}」", priority.label_zh()),
                            true,
                        )
                    }
                } else {
                    (
                        false,
                        "UNKNOWN_ORDER".to_string(),
                        format!("未知订单 {order_id}"),
                        false,
                    )
                }
            }
            Command::SetWorkerPreference {
                worker_id,
                category,
                rank,
            } => {
                if rank > 4 {
                    (
                        false,
                        "INVALID_PREFERENCE_RANK".to_string(),
                        format!("偏好等级 {rank} 超出 0..=4"),
                        false,
                    )
                } else if let Some(worker) = self.workers.get_mut(&worker_id) {
                    worker.preferences.insert(category, rank);
                    let wname = worker.name_zh.clone();
                    self.push_audit(
                        AuditEventKind::WorkerPreferenceChanged,
                        "player",
                        vec![worker_id.to_string()],
                        &source_ref,
                        format!("{} 类别「{}」偏好设为 {}", wname, category.label_zh(), rank),
                    );
                    (
                        true,
                        "OK".to_string(),
                        format!("已更新 {wname} 的「{}」偏好为 {rank}", category.label_zh()),
                        true,
                    )
                } else {
                    (
                        false,
                        "UNKNOWN_WORKER".to_string(),
                        format!("未知人员 {worker_id}"),
                        false,
                    )
                }
            }
            Command::SetWorkerActive { worker_id, active } => {
                if let Some(worker) = self.workers.get_mut(&worker_id) {
                    worker.active = active;
                    let wname = worker.name_zh.clone();
                    let has_asg = worker.assignment_id.is_some();
                    self.push_audit(
                        AuditEventKind::WorkerStatusChanged,
                        "player",
                        vec![worker_id.to_string()],
                        &source_ref,
                        if active {
                            format!("{wname} 恢复接领新任务")
                        } else if has_asg {
                            format!("{wname} 停领新任务（当前已领任务安全收尾）")
                        } else {
                            format!("{wname} 停领新任务")
                        },
                    );
                    (
                        true,
                        "OK".to_string(),
                        if active {
                            format!("{wname} 已恢复接单")
                        } else {
                            format!("{wname} 已停领新任务")
                        },
                        true,
                    )
                } else {
                    (
                        false,
                        "UNKNOWN_WORKER".to_string(),
                        format!("未知人员 {worker_id}"),
                        false,
                    )
                }
            }
            Command::SetStationActive { station_id, active } => {
                if let Some(st) = self.stations.get_mut(&station_id) {
                    if !st.kind.is_processing() {
                        (
                            false,
                            "STATION_NOT_TOGGLEABLE".to_string(),
                            format!("基础物流位点 {} 不支持停用", st.id),
                            false,
                        )
                    } else {
                        let new_av = if active {
                            StationAvailability::Active
                        } else {
                            StationAvailability::Draining
                        };
                        st.flush_metrics(&self.reservations, now);
                        st.availability = new_av;
                        let st_name = st.name_zh.clone();
                        self.push_audit(
                            AuditEventKind::StationAvailabilityChanged,
                            "player",
                            vec![station_id.to_string()],
                            &source_ref,
                            format!("{} 状态切换为「{}」", st_name, new_av.label_zh()),
                        );
                        (
                            true,
                            "OK".to_string(),
                            format!("{} 已设为「{}」", st_name, new_av.label_zh()),
                            true,
                        )
                    }
                } else {
                    (
                        false,
                        "UNKNOWN_STATION".to_string(),
                        format!("未知设备 {station_id}"),
                        false,
                    )
                }
            }
            Command::EnableStandbyStation { station_id } => {
                if let Some(st) = self.stations.get_mut(&station_id) {
                    if st.availability != StationAvailability::Standby {
                        (
                            false,
                            "STATION_NOT_STANDBY".to_string(),
                            format!("{} 当前不是备用状态", st.name_zh),
                            false,
                        )
                    } else {
                        st.flush_metrics(&self.reservations, now);
                        st.availability = StationAvailability::Active;
                        let st_name = st.name_zh.clone();
                        self.push_audit(
                            AuditEventKind::StationAvailabilityChanged,
                            "player",
                            vec![station_id.to_string()],
                            &source_ref,
                            format!("启用备用设备 {st_name}"),
                        );
                        (
                            true,
                            "OK".to_string(),
                            format!("已启用备用设备 {st_name}"),
                            true,
                        )
                    }
                } else {
                    (
                        false,
                        "UNKNOWN_STATION".to_string(),
                        format!("未知设备 {station_id}"),
                        false,
                    )
                }
            }
            Command::SetToolAccepting { tool_id, accepting } => {
                if let Some(tool) = self.tools.get_mut(&tool_id) {
                    tool.accepting_reservations = accepting;
                    let tname = tool.name_zh.clone();
                    self.push_audit(
                        AuditEventKind::ToolAcceptingChanged,
                        "player",
                        vec![tool_id.to_string()],
                        &source_ref,
                        format!(
                            "{} 清洁预约{}",
                            tname,
                            if accepting {
                                "已开启"
                            } else {
                                "已暂停（已借出仍可归还）"
                            }
                        ),
                    );
                    (
                        true,
                        "OK".to_string(),
                        format!("{} 预约{}", tname, if accepting { "开启" } else { "暂停" }),
                        true,
                    )
                } else {
                    (
                        false,
                        "UNKNOWN_TOOL".to_string(),
                        format!("未知工具 {tool_id}"),
                        false,
                    )
                }
            }
            Command::InjectFault {
                station_id,
                auto_repair_after_ms,
                reason,
            } => {
                self.handle_inject_fault(&station_id, auto_repair_after_ms, reason, &source_ref)?
            }
            Command::RepairStation { station_id } => {
                self.handle_repair_station(&station_id, &source_ref)?
            }
            Command::CancelOrder { order_id } => {
                let msg = format!("本轮不支持取消已接收或运行中订单 {order_id}");
                self.push_audit(
                    AuditEventKind::CommandRejected,
                    "player",
                    vec![order_id.to_string()],
                    &source_ref,
                    msg.clone(),
                );
                (false, "CANCEL_UNSUPPORTED".to_string(), msg, false)
            }
        };

        self.command_records.push(CommandLogRecord {
            command_sequence: seq,
            sim_time_ms: now,
            boundary: "after_settle".to_string(),
            command,
            accepted,
            reason_code: reason_code.clone(),
        });

        if !accepted && reason_code != "CANCEL_UNSUPPORTED" {
            self.push_audit(
                AuditEventKind::CommandRejected,
                "player",
                vec![],
                &source_ref,
                message_zh.clone(),
            );
        }

        if should_dispatch {
            self.schedule_dispatch(now);
            self.advance_to(now)?;
        } else {
            self.refresh_waiting_since(now);
            self.validate_invariants()?;
        }

        Ok(CommandOutcome {
            command_sequence: seq,
            sim_time_ms: now,
            boundary: "after_settle".to_string(),
            accepted,
            reason_code,
            message_zh,
        })
    }

    pub fn view(&self) -> WorldView {
        let now = self.now_ms;
        let recipe_map: BTreeMap<_, _> = self.scenario.recipes.iter().map(|r| (&r.id, r)).collect();

        let raw_reasons = evaluate_waiting_reasons(
            &self.scenario,
            now,
            &self.orders,
            &self.samples,
            &self.stations,
            &self.materials,
            &self.workers,
            &self.tools,
            &self.reservations,
            &self.waiting_since,
        );

        let mut order_reasons: BTreeMap<String, Vec<WaitingReason>> = BTreeMap::new();
        let mut all_reasons = Vec::with_capacity(raw_reasons.len());
        for (subj, r) in raw_reasons {
            order_reasons.entry(subj).or_default().push(r.clone());
            all_reasons.push(r);
        }

        let stations = self
            .stations
            .values()
            .map(|st| {
                let op_id = st.current_operation_id();
                let op = op_id.and_then(|id| self.operations.get(&id));
                let op_remaining = op.map(|o| {
                    if o.paused_by_fault {
                        o.remaining_ms
                    } else {
                        o.remaining_ms
                            .saturating_sub(now.saturating_sub(o.segment_started_at_ms))
                    }
                });
                let fault_repair_remaining_ms = st
                    .fault
                    .as_ref()
                    .and_then(|f| f.auto_repair_at_ms.map(|t| t.saturating_sub(now)));

                StationView {
                    id: st.id.clone(),
                    name_zh: st.name_zh.clone(),
                    kind: st.kind,
                    kind_zh: st.kind.label_zh().to_string(),
                    footprint: st.footprint.clone(),
                    entry_pos: st.entry_pos,
                    availability: st.availability,
                    availability_zh: st.availability.label_zh().to_string(),
                    cleanliness_kind: st.cleanliness.kind_str().to_string(),
                    cleanliness_zh: st.cleanliness.label_zh().to_string(),
                    slot_kind: st.slot.kind_str().to_string(),
                    slot_zh: st.slot.label_zh().to_string(),
                    sample_id: st.slot.sample_id(),
                    reserved_by: self
                        .reservations
                        .station_tokens
                        .get(&st.id)
                        .and_then(|tok| self.reservations.records.get(tok))
                        .map(|r| format!("{:?}", r.owner)),
                    operation_id: op_id,
                    operation_kind: op.map(|o| o.kind),
                    operation_total_ms: op.map(|o| o.total_duration_ms),
                    operation_remaining_ms: op_remaining,
                    faulted: st.fault.is_some(),
                    fault_reason_zh: st.fault.as_ref().map(|f| f.reason_zh.clone()),
                    fault_repair_remaining_ms,
                    archived_count: st.archived_samples.len(),
                    archive_capacity: st.archive_capacity,
                    metrics: st.metrics_at(&self.reservations, now),
                }
            })
            .collect();

        let workers = self
            .workers
            .values()
            .map(|w| {
                let asg = w.assignment_id.and_then(|id| self.assignments.get(&id));
                WorkerView {
                    id: w.id.clone(),
                    name_zh: w.name_zh.clone(),
                    pos: w.pos,
                    motion: w.motion.clone(),
                    active: w.active,
                    preferences: w.preferences.clone(),
                    assignment_id: w.assignment_id,
                    assignment_kind: asg.map(|a| a.kind.clone()),
                    step_zh: asg.map(|a| step_label_zh(&a.step).to_string()),
                    carried_sample: w.carried_sample,
                    carried_materials: asg.map(|a| a.carried_materials.clone()).unwrap_or_default(),
                    carried_tool: w.carried_tool.clone(),
                    metrics: w.metrics_at(&self.assignments, &self.operations, now),
                }
            })
            .collect();

        let samples = self
            .samples
            .values()
            .map(|s| {
                let ord = &self.orders[&s.order_id];
                let recipe = recipe_map[&ord.recipe_id];
                let stage_zh = if matches!(ord.status, OrderStatus::Completed { .. }) {
                    "已完成并归档".to_string()
                } else {
                    recipe
                        .stages
                        .get(s.current_stage_index)
                        .map(|st| st.name_zh.clone())
                        .unwrap_or_else(|| "未知阶段".to_string())
                };
                let (loc_kind, loc_zh, holder_id) = match &s.location {
                    SampleLocation::Stored { station_id } => (
                        "stored".to_string(),
                        format!("库房 {station_id}"),
                        station_id.to_string(),
                    ),
                    SampleLocation::Carried { worker_id } => (
                        "carried".to_string(),
                        format!("人员 {worker_id} 携带"),
                        worker_id.to_string(),
                    ),
                    SampleLocation::OnStation { station_id } => (
                        "on_station".to_string(),
                        format!("位于设备 {station_id}"),
                        station_id.to_string(),
                    ),
                    SampleLocation::Archived { station_id } => (
                        "archived".to_string(),
                        format!("已归档 {station_id}"),
                        station_id.to_string(),
                    ),
                };
                SampleView {
                    id: s.id,
                    order_id: s.order_id,
                    order_code: ord.order_code.clone(),
                    location_kind: loc_kind,
                    location_zh: loc_zh,
                    holder_id,
                    current_stage_index: s.current_stage_index,
                    current_stage_zh: stage_zh,
                }
            })
            .collect();

        let mut completed_orders = 0usize;
        let mut blocked_orders = 0usize;
        let mut completed_durations = Vec::new();
        let orders: Vec<OrderView> = self
            .orders
            .values()
            .map(|o| {
                let recipe = recipe_map[&o.recipe_id];
                let (completed, completed_at_ms, stage_zh) = match o.status {
                    OrderStatus::Completed { completed_at_ms } => {
                        completed_orders += 1;
                        completed_durations.push(completed_at_ms.saturating_sub(o.created_at_ms));
                        (true, Some(completed_at_ms), "全部完成并归档".to_string())
                    }
                    OrderStatus::Active => (
                        false,
                        None,
                        recipe
                            .stages
                            .get(o.current_stage_index)
                            .map(|st| st.name_zh.clone())
                            .unwrap_or_default(),
                    ),
                };
                let wr = order_reasons.remove(&o.id.to_string()).unwrap_or_default();
                let blocked = !completed && !wr.is_empty();
                if blocked {
                    blocked_orders += 1;
                }
                OrderView {
                    id: o.id,
                    order_code: o.order_code.clone(),
                    recipe_id: o.recipe_id.clone(),
                    recipe_name_zh: recipe.name_zh.clone(),
                    sample_id: o.sample_id,
                    priority: o.priority,
                    priority_zh: o.priority.label_zh().to_string(),
                    created_at_ms: o.created_at_ms,
                    current_stage_index: o.current_stage_index,
                    total_stages: recipe.stages.len(),
                    current_stage_zh: stage_zh,
                    completed,
                    completed_at_ms,
                    blocked,
                    waiting_reasons: wr,
                }
            })
            .collect();

        let materials = self
            .materials
            .values()
            .map(|m| MaterialView {
                material_id: m.material_id.clone(),
                name_zh: m.name_zh.clone(),
                unit_zh: m.unit_zh.clone(),
                total_received: m.total_received,
                shelf_available_total: m.shelf_available_total,
                shelf_reserved: m.reserved_total(),
                shelf_reservable: m.reservable(),
                issued_unconsumed: m.issued_unconsumed,
                consumed: m.consumed,
                scrapped: m.scrapped,
            })
            .collect();

        let tools = self
            .tools
            .values()
            .map(|t| {
                let (state_kind, state_zh, holder_worker_id) = match &t.state {
                    SharedToolState::Docked { dock_id } => {
                        ("docked".to_string(), format!("停放于 {dock_id}"), None)
                    }
                    SharedToolState::CheckedOut { worker_id, .. } => (
                        "checked_out".to_string(),
                        format!("由 {worker_id} 借用中"),
                        Some(worker_id.clone()),
                    ),
                };
                ToolView {
                    id: t.id.clone(),
                    name_zh: t.name_zh.clone(),
                    dock_station_id: t.dock_station_id.clone(),
                    accepting_reservations: t.accepting_reservations,
                    state_kind,
                    state_zh,
                    holder_worker_id,
                }
            })
            .collect();

        let reservations = self
            .reservations
            .records
            .values()
            .map(|r| {
                let (owner_kind, owner_id, worker_id) = match &r.owner {
                    ReservationOwner::Assignment { id } => (
                        "assignment".to_string(),
                        id.to_string(),
                        self.assignments.get(id).map(|a| a.worker_id.clone()),
                    ),
                    ReservationOwner::Operation { id } => (
                        "operation".to_string(),
                        id.to_string(),
                        self.operations.get(id).and_then(|o| o.worker_id.clone()),
                    ),
                    ReservationOwner::OutputSample { id } => {
                        ("output_sample".to_string(), id.to_string(), None)
                    }
                };
                let (target_kind, target_id, qty) = match &r.target {
                    ReservationTarget::Worker { worker_id } => {
                        ("worker".to_string(), worker_id.to_string(), 1)
                    }
                    ReservationTarget::SamplePickup { sample_id } => {
                        ("sample_pickup".to_string(), sample_id.to_string(), 1)
                    }
                    ReservationTarget::MaterialShelf { material_id, qty } => {
                        ("material_shelf".to_string(), material_id.to_string(), *qty)
                    }
                    ReservationTarget::StationCapacity { station_id } => {
                        ("station_capacity".to_string(), station_id.to_string(), 1)
                    }
                    ReservationTarget::StationClean { station_id } => {
                        ("station_clean".to_string(), station_id.to_string(), 1)
                    }
                    ReservationTarget::SharedTool { tool_id } => {
                        ("shared_tool".to_string(), tool_id.to_string(), 1)
                    }
                };
                ReservationView {
                    token: r.token,
                    owner_kind,
                    owner_id,
                    worker_id,
                    target_kind,
                    target_id,
                    qty,
                    created_at_ms: r.created_at_ms,
                }
            })
            .collect();

        let total_orders = orders.len();
        let in_progress_orders = total_orders.saturating_sub(completed_orders);
        let all_orders_completed = total_orders > 0 && completed_orders == total_orders;
        let all_clean_and_idle = self.stations.values().all(|st| {
            matches!(st.cleanliness, StationCleanliness::Clean)
                && matches!(st.slot, ProcessSlot::Empty)
        }) && self.assignments.is_empty()
            && self.operations.is_empty();
        let lab_settled_and_clean = all_orders_completed && all_clean_and_idle;

        let next_effective_event_ms = self.peek_next_effective_event_time();
        let avg_completed_order_duration_ms = if completed_durations.is_empty() {
            None
        } else {
            let sum: u64 = completed_durations.iter().copied().sum();
            Some(sum / (completed_durations.len() as u64))
        };

        let recent_start = self.audit_log.len().saturating_sub(MAX_RECENT_AUDIT_EVENTS);

        WorldView {
            scenario_id: self.scenario.scenario_id.clone(),
            scenario_name_zh: self.scenario.name_zh.clone(),
            scenario_hash: self.scenario_hash.clone(),
            state_hash: self.state_hash(),
            now_ms: now,
            map: self.scenario.map.clone(),
            stations,
            workers,
            samples,
            orders,
            materials,
            tools,
            reservations,
            waiting_reasons: all_reasons,
            recent_events: self.audit_log[recent_start..].to_vec(),
            summary: WorldSummaryView {
                total_orders,
                completed_orders,
                in_progress_orders,
                blocked_orders,
                all_orders_completed,
                lab_settled_and_clean,
                has_pending_effective_events: next_effective_event_ms.is_some(),
                next_effective_event_ms,
                completed_order_durations_ms: completed_durations,
                avg_completed_order_duration_ms,
                events_processed_total: self.events_processed_total,
            },
        }
    }

    pub fn validate_invariants(&self) -> Result<(), SimError> {
        let err = |m: String| SimError::InvariantViolation { message: m };

        self.reservations.validate_no_duplicates().map_err(&err)?;

        for ledger in self.materials.values() {
            ledger.check_conservation().map_err(&err)?;
        }

        // Verify every sample exists in exactly one authoritative place matching holder indices.
        let mut stored_per_station: BTreeMap<&StationId, BTreeSet<SampleId>> = BTreeMap::new();
        let mut archived_per_station: BTreeMap<&StationId, BTreeSet<SampleId>> = BTreeMap::new();
        let mut on_station: BTreeMap<&StationId, SampleId> = BTreeMap::new();
        let mut carried_by_worker: BTreeMap<&WorkerId, SampleId> = BTreeMap::new();

        for s in self.samples.values() {
            match &s.location {
                SampleLocation::Stored { station_id } => {
                    stored_per_station
                        .entry(station_id)
                        .or_default()
                        .insert(s.id);
                }
                SampleLocation::Archived { station_id } => {
                    archived_per_station
                        .entry(station_id)
                        .or_default()
                        .insert(s.id);
                }
                SampleLocation::OnStation { station_id } => {
                    if let Some(prev) = on_station.insert(station_id, s.id) {
                        return Err(err(format!(
                            "processing station {station_id} holds multiple samples: {prev} and {}",
                            s.id
                        )));
                    }
                }
                SampleLocation::Carried { worker_id } => {
                    if let Some(prev) = carried_by_worker.insert(worker_id, s.id) {
                        return Err(err(format!(
                            "worker {worker_id} carries multiple samples: {prev} and {}",
                            s.id
                        )));
                    }
                }
            }
        }

        for st in self.stations.values() {
            let expected_stored = stored_per_station.get(&st.id).cloned().unwrap_or_default();
            if st.stored_samples != expected_stored {
                return Err(err(format!(
                    "station {} stored_samples index out of sync",
                    st.id
                )));
            }
            let expected_arch = archived_per_station
                .get(&st.id)
                .cloned()
                .unwrap_or_default();
            if st.archived_samples != expected_arch {
                return Err(err(format!(
                    "station {} archived_samples index out of sync",
                    st.id
                )));
            }
            if let Some(cap) = st.archive_capacity
                && st.archived_samples.len() > cap as usize
            {
                return Err(err(format!(
                    "archive station {} exceeded capacity {}",
                    st.id, cap
                )));
            }
            if st.kind.is_processing() {
                if let Some(slot_sid) = st.slot.sample_id() {
                    if on_station.get(&st.id).copied() != Some(slot_sid) {
                        return Err(err(format!(
                            "station {} slot sample {slot_sid} not mirrored in sample location",
                            st.id
                        )));
                    }
                    if !matches!(st.cleanliness, StationCleanliness::Clean) {
                        return Err(err(format!(
                            "station {} holds sample while cleanliness is {:?}",
                            st.id, st.cleanliness
                        )));
                    }
                } else if on_station.contains_key(&st.id) {
                    return Err(err(format!(
                        "sample claims OnStation({}) while slot is Empty",
                        st.id
                    )));
                }
            }
        }

        for w in self.workers.values() {
            if !self.grid.is_walkable(w.pos) {
                return Err(err(format!(
                    "worker {} on non-walkable tile ({}, {})",
                    w.id, w.pos.x, w.pos.y
                )));
            }
            if w.carried_sample != carried_by_worker.get(&w.id).copied() {
                return Err(err(format!(
                    "worker {} carried_sample index out of sync",
                    w.id
                )));
            }
        }

        // Verify shared tool ownership uniqueness.
        let mut tool_holders: BTreeMap<&ToolId, WorkerId> = BTreeMap::new();
        for w in self.workers.values() {
            if let Some(tid) = &w.carried_tool
                && let Some(prev) = tool_holders.insert(tid, w.id.clone())
            {
                return Err(err(format!(
                    "tool {tid} carried by two workers: {prev} and {}",
                    w.id
                )));
            }
        }
        for tool in self.tools.values() {
            match &tool.state {
                SharedToolState::Docked { .. } => {
                    if tool_holders.contains_key(&tool.id) {
                        return Err(err(format!(
                            "tool {} marked Docked while carried by worker",
                            tool.id
                        )));
                    }
                }
                SharedToolState::CheckedOut { worker_id, .. } => {
                    if tool_holders.get(&tool.id) != Some(worker_id) {
                        return Err(err(format!(
                            "tool {} CheckedOut by {worker_id} mismatch",
                            tool.id
                        )));
                    }
                }
            }
        }

        Ok(())
    }

    pub fn replay_from_scenario(
        scenario: Scenario,
        log: &CommandLogFile,
        until_ms: SimTime,
    ) -> Result<(Self, ReplayReport), SimError> {
        let mut world = Self::new(scenario)?;
        if let CommandLogOrigin::Scenario { scenario_hash } = &log.origin {
            if scenario_hash != world.scenario_hash() {
                return Err(SimError::ReplayMismatch {
                    message: format!(
                        "command log scenario_hash {} does not match scenario {}",
                        scenario_hash,
                        world.scenario_hash()
                    ),
                });
            }
        } else {
            return Err(SimError::ReplayMismatch {
                message: "expected Scenario origin in command log".to_string(),
            });
        }

        let replayed = world.apply_log_records(log, until_ms)?;
        let view = world.view();
        let report = ReplayReport {
            scenario_hash: world.scenario_hash().clone(),
            until_ms,
            commands_replayed: replayed,
            final_state_hash: world.state_hash(),
            completed_orders: view.summary.completed_orders,
            total_orders: view.summary.total_orders,
            all_orders_completed: view.summary.all_orders_completed,
            lab_settled_and_clean: view.summary.lab_settled_and_clean,
            command_log: world.command_log(),
        };
        Ok((world, report))
    }

    pub fn compare_branches(
        snapshot: Snapshot,
        branch_a_name: &str,
        branch_a_log: &CommandLogFile,
        branch_b_name: &str,
        branch_b_log: &CommandLogFile,
        until_ms: SimTime,
    ) -> Result<BranchComparisonReport, SimError> {
        let origin_hash = snapshot.expected_state_hash.clone();
        let origin_time = snapshot.state.now_ms;
        if until_ms < origin_time {
            return Err(SimError::TimeWentBackwards {
                current_ms: origin_time,
                target_ms: until_ms,
            });
        }

        let summary_a = run_branch(
            snapshot.clone(),
            branch_a_name,
            branch_a_log,
            &origin_hash,
            until_ms,
        )?;
        let summary_b = run_branch(
            snapshot,
            branch_b_name,
            branch_b_log,
            &origin_hash,
            until_ms,
        )?;

        Ok(BranchComparisonReport {
            origin_snapshot_hash: origin_hash,
            origin_time_ms: origin_time,
            until_ms,
            branch_a: summary_a,
            branch_b: summary_b,
        })
    }

    fn apply_log_records(
        &mut self,
        log: &CommandLogFile,
        until_ms: SimTime,
    ) -> Result<usize, SimError> {
        if log.schema_version != COMMAND_LOG_SCHEMA_VERSION {
            return Err(SimError::ReplayMismatch {
                message: format!("unsupported command log schema {:?}", log.schema_version),
            });
        }
        let mut records = log.records.clone();
        records.sort_by_key(|r| (r.sim_time_ms, r.command_sequence));

        for rec in &records {
            if rec.sim_time_ms > until_ms {
                return Err(SimError::ReplayMismatch {
                    message: format!(
                        "command {} at {} exceeds until_ms {}",
                        rec.command_sequence, rec.sim_time_ms, until_ms
                    ),
                });
            }
            if rec.sim_time_ms < self.now_ms {
                return Err(SimError::TimeWentBackwards {
                    current_ms: self.now_ms,
                    target_ms: rec.sim_time_ms,
                });
            }
            self.advance_to(rec.sim_time_ms)?;
            let outcome = self.apply_command_now(rec.command.clone())?;
            if outcome.accepted != rec.accepted || outcome.reason_code != rec.reason_code {
                return Err(SimError::ReplayMismatch {
                    message: format!(
                        "command {} at {} outcome mismatch: got ({}, {}), expected ({}, {})",
                        rec.command_sequence,
                        rec.sim_time_ms,
                        outcome.accepted,
                        outcome.reason_code,
                        rec.accepted,
                        rec.reason_code
                    ),
                });
            }
        }
        self.advance_to(until_ms)?;
        Ok(records.len())
    }

    // --- Internal Helpers ---

    fn canonical_state(&self) -> CanonicalWorldState {
        CanonicalWorldState {
            now_ms: self.now_ms,
            scenario_hash: self.scenario_hash.clone(),
            id_counters: self.id_counters.clone(),
            next_event_sequence: self.next_event_sequence,
            next_command_sequence: self.next_command_sequence,
            pending_dispatch_at: self.pending_dispatch_at,
            events_processed_total: self.events_processed_total,
            stations: self.stations.clone(),
            workers: self.workers.clone(),
            samples: self.samples.clone(),
            orders: self.orders.clone(),
            materials: self.materials.clone(),
            tools: self.tools.clone(),
            work_requests: self.work_requests.clone(),
            assignments: self.assignments.clone(),
            operations: self.operations.clone(),
            reservations: self.reservations.clone(),
            event_queue: self.event_queue.to_sorted_vec(),
            waiting_since: self
                .waiting_since
                .iter()
                .map(|((s, r, k), &since_ms)| WaitingSinceEntry {
                    subject_id: s.clone(),
                    resource_id: r.clone(),
                    kind: *k,
                    since_ms,
                })
                .collect(),
        }
    }

    fn default_storage_id(&self) -> Option<StationId> {
        self.stations
            .values()
            .find(|s| s.kind == StationKind::Storage)
            .map(|s| s.id.clone())
    }

    fn push_audit(
        &mut self,
        kind: AuditEventKind,
        actor: &str,
        related_ids: Vec<String>,
        source_ref: &str,
        detail_zh: String,
    ) {
        let seq = self.next_audit_seq;
        self.next_audit_seq += 1;
        self.audit_log.push(AuditEvent {
            seq,
            time_ms: self.now_ms,
            kind,
            label_zh: kind.label_zh().to_string(),
            actor: actor.to_string(),
            related_ids,
            source_ref: source_ref.to_string(),
            detail_zh,
        });
    }

    fn push_event(&mut self, time_ms: SimTime, phase: EventPhase, payload: EventPayload) -> u64 {
        let seq = self.next_event_sequence;
        self.next_event_sequence += 1;
        self.event_queue.push(ScheduledEvent {
            time_ms,
            phase,
            event_sequence: seq,
            payload,
        });
        seq
    }

    fn schedule_dispatch(&mut self, time_ms: SimTime) {
        if self.pending_dispatch_at == Some(time_ms) {
            return;
        }
        self.pending_dispatch_at = Some(time_ms);
        self.push_event(time_ms, EventPhase::Dispatch, EventPayload::DispatchWakeup);
    }

    fn is_effective_event(&self, ev: &ScheduledEvent) -> bool {
        match &ev.payload {
            EventPayload::WorkerStepArrived {
                worker_id,
                assignment_id,
                path_index,
            } => self
                .workers
                .get(worker_id)
                .and_then(|w| {
                    if w.assignment_id == Some(*assignment_id) {
                        w.motion.as_ref()
                    } else {
                        None
                    }
                })
                .map(|m| m.path_index == *path_index)
                .unwrap_or(false),
            EventPayload::OperationCompleted {
                operation_id,
                generation,
            } => self
                .operations
                .get(operation_id)
                .map(|op| !op.paused_by_fault && op.generation == *generation)
                .unwrap_or(false),
            EventPayload::StationAutoRepaired {
                station_id,
                repair_generation,
            } => self
                .stations
                .get(station_id)
                .and_then(|s| s.fault.as_ref())
                .map(|f| f.repair_generation == *repair_generation)
                .unwrap_or(false),
            EventPayload::DispatchWakeup => self.pending_dispatch_at == Some(ev.time_ms),
        }
    }

    fn peek_next_effective_event_time(&self) -> Option<SimTime> {
        let mut events = self.event_queue.to_sorted_vec();
        events.sort();
        events
            .into_iter()
            .find(|ev| self.is_effective_event(ev))
            .map(|ev| ev.time_ms)
    }

    fn create_order_with_raw_sample(
        &mut self,
        order_code_opt: Option<String>,
        recipe_id: &crate::ids::RecipeId,
        priority: OrderPriority,
        storage_id: &StationId,
        source_ref: &str,
    ) -> Result<(OrderId, SampleId), String> {
        let order_id = self.id_counters.alloc_order();
        let sample_id = self.id_counters.alloc_sample();
        let order_code = match order_code_opt {
            Some(c) if !c.trim().is_empty() => c,
            _ => format!("ORD-{}", order_id.0),
        };
        if self.orders.values().any(|o| o.order_code == order_code) {
            return Err(format!("duplicate order_code {order_code}"));
        }

        let sample = Sample {
            id: sample_id,
            order_id,
            location: SampleLocation::Stored {
                station_id: storage_id.clone(),
            },
            current_stage_index: 0,
            received_at_ms: self.now_ms,
        };
        self.samples.insert(sample_id, sample);
        self.stations
            .get_mut(storage_id)
            .expect("storage exists")
            .stored_samples
            .insert(sample_id);

        let order = ExperimentOrder {
            id: order_id,
            order_code: order_code.clone(),
            recipe_id: recipe_id.clone(),
            sample_id,
            priority,
            created_at_ms: self.now_ms,
            current_stage_index: 0,
            status: OrderStatus::Active,
        };
        self.orders.insert(order_id, order);

        self.push_audit(
            AuditEventKind::RawSampleReceived,
            "storage",
            vec![sample_id.to_string(), storage_id.to_string()],
            source_ref,
            format!("库房 {storage_id} 接收原始样品 {sample_id}"),
        );
        self.push_audit(
            AuditEventKind::OrderCreated,
            "order",
            vec![
                order_id.to_string(),
                sample_id.to_string(),
                recipe_id.to_string(),
            ],
            source_ref,
            format!(
                "创建实验订单 {order_code} ({order_id})，绑定样品 {sample_id}，优先级「{}」",
                priority.label_zh()
            ),
        );

        Ok((order_id, sample_id))
    }

    fn process_event(&mut self, ev: ScheduledEvent) -> Result<(), SimError> {
        let now = ev.time_ms;
        let source_ref = format!("evt-{}", ev.event_sequence);
        match ev.payload {
            EventPayload::WorkerStepArrived {
                worker_id,
                assignment_id,
                path_index,
            } => {
                self.handle_worker_step_arrived(&worker_id, assignment_id, path_index, now)?;
            }
            EventPayload::OperationCompleted {
                operation_id,
                generation,
            } => {
                self.handle_operation_completed(operation_id, generation, now, &source_ref)?;
            }
            EventPayload::StationAutoRepaired {
                station_id,
                repair_generation,
            } => {
                let valid = self
                    .stations
                    .get(&station_id)
                    .and_then(|s| s.fault.as_ref())
                    .map(|f| f.repair_generation == repair_generation)
                    .unwrap_or(false);
                if valid {
                    self.clear_station_fault(&station_id, now, &source_ref, true)?;
                }
            }
            EventPayload::DispatchWakeup => {
                if self.pending_dispatch_at == Some(now) {
                    self.pending_dispatch_at = None;
                    self.dispatch_phase(now, &source_ref)?;
                }
            }
        }
        Ok(())
    }

    fn handle_worker_step_arrived(
        &mut self,
        worker_id: &WorkerId,
        assignment_id: AssignmentId,
        path_index: usize,
        now: SimTime,
    ) -> Result<(), SimError> {
        let mut arrived_dest = false;
        {
            let Some(worker) = self.workers.get_mut(worker_id) else {
                return Ok(());
            };
            if worker.assignment_id != Some(assignment_id) {
                return Ok(());
            }
            let Some(motion) = worker.motion.as_mut() else {
                return Ok(());
            };
            if motion.path_index != path_index {
                return Ok(());
            }
            worker.pos = motion.to;
            if motion.path_index + 1 < motion.path.len() {
                let next_idx = motion.path_index + 1;
                let from = worker.pos;
                let to = motion.path[next_idx];
                let arrives = now
                    .checked_add_ms(worker.walk_ms_per_tile)
                    .map_err(|m| SimError::InvariantViolation { message: m })?;
                motion.path_index = next_idx;
                motion.from = from;
                motion.to = to;
                motion.starts_at_ms = now;
                motion.arrives_at_ms = arrives;
                let wid = worker_id.clone();
                self.push_event(
                    arrives,
                    EventPhase::WorldChange,
                    EventPayload::WorkerStepArrived {
                        worker_id: wid,
                        assignment_id,
                        path_index: next_idx,
                    },
                );
            } else {
                worker.flush_metrics(&self.assignments, &self.operations, now);
                worker.motion = None;
                arrived_dest = true;
            }
        }
        if arrived_dest {
            self.advance_assignment_sync(assignment_id, now)?;
        }
        Ok(())
    }

    fn start_worker_walk(
        &mut self,
        worker_id: &WorkerId,
        assignment_id: AssignmentId,
        goal: GridPos,
        now: SimTime,
    ) -> Result<bool, SimError> {
        let (pos, walk_ms) = {
            let w = &self.workers[worker_id];
            (w.pos, w.walk_ms_per_tile)
        };
        if pos == goal {
            return Ok(false);
        }
        let path = self
            .grid
            .find_path(pos, goal)
            .ok_or_else(|| SimError::InvariantViolation {
                message: format!(
                    "worker {worker_id} cannot find path from ({},{}) to ({},{})",
                    pos.x, pos.y, goal.x, goal.y
                ),
            })?;
        if path.len() < 2 {
            return Ok(false);
        }
        let arrives = now
            .checked_add_ms(walk_ms)
            .map_err(|m| SimError::InvariantViolation { message: m })?;
        let motion = WorkerMotion {
            from: path[0],
            to: path[1],
            path,
            path_index: 1,
            starts_at_ms: now,
            arrives_at_ms: arrives,
        };
        {
            let w = self.workers.get_mut(worker_id).expect("worker exists");
            w.flush_metrics(&self.assignments, &self.operations, now);
            w.motion = Some(motion);
        }
        self.push_event(
            arrives,
            EventPhase::WorldChange,
            EventPayload::WorkerStepArrived {
                worker_id: worker_id.clone(),
                assignment_id,
                path_index: 1,
            },
        );
        Ok(true)
    }

    fn move_sample(
        &mut self,
        sample_id: SampleId,
        new_loc: SampleLocation,
    ) -> Result<(), SimError> {
        let old_loc = {
            let s = self
                .samples
                .get(&sample_id)
                .ok_or_else(|| SimError::InvariantViolation {
                    message: format!("missing sample {sample_id}"),
                })?;
            s.location.clone()
        };

        match old_loc {
            SampleLocation::Stored { station_id } => {
                if let Some(st) = self.stations.get_mut(&station_id) {
                    st.stored_samples.remove(&sample_id);
                }
            }
            SampleLocation::Carried { worker_id } => {
                if let Some(w) = self.workers.get_mut(&worker_id)
                    && w.carried_sample == Some(sample_id)
                {
                    w.carried_sample = None;
                }
            }
            SampleLocation::OnStation { .. } | SampleLocation::Archived { .. } => {}
        }

        match &new_loc {
            SampleLocation::Stored { station_id } => {
                self.stations
                    .get_mut(station_id)
                    .expect("station exists")
                    .stored_samples
                    .insert(sample_id);
            }
            SampleLocation::Carried { worker_id } => {
                self.workers
                    .get_mut(worker_id)
                    .expect("worker exists")
                    .carried_sample = Some(sample_id);
            }
            SampleLocation::OnStation { .. } => {}
            SampleLocation::Archived { station_id } => {
                self.stations
                    .get_mut(station_id)
                    .expect("station exists")
                    .archived_samples
                    .insert(sample_id);
            }
        }

        self.samples.get_mut(&sample_id).unwrap().location = new_loc;
        Ok(())
    }

    fn advance_assignment_sync(
        &mut self,
        assignment_id: AssignmentId,
        now: SimTime,
    ) -> Result<(), SimError> {
        for _step_iter in 0..MAX_SYNC_CHAIN_STEPS {
            let Some(asg) = self.assignments.get(&assignment_id).cloned() else {
                return Ok(());
            };
            let worker_id = asg.worker_id.clone();
            if self.workers[&worker_id].motion.is_some() {
                return Ok(());
            }
            let worker_pos = self.workers[&worker_id].pos;

            match asg.step.clone() {
                AssignmentStep::WalkToStorageForMaterials { storage_id, goal } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    // Issue reserved materials from storage shelf.
                    let mut issued_list = Vec::new();
                    for (mat_id, (tok, qty)) in &asg.material_tokens {
                        let ledger = self.materials.get_mut(mat_id).ok_or_else(|| {
                            SimError::InvariantViolation {
                                message: format!("missing material {mat_id}"),
                            }
                        })?;
                        ledger
                            .issue_reserved(*tok, *qty)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                        issued_list.push((mat_id.clone(), *qty));
                    }
                    {
                        let asg_mut = self.assignments.get_mut(&assignment_id).unwrap();
                        for (mat_id, qty) in &issued_list {
                            *asg_mut.carried_materials.entry(mat_id.clone()).or_insert(0) += *qty;
                        }
                    }
                    for (mat_id, qty) in issued_list {
                        self.push_audit(
                            AuditEventKind::MaterialIssued,
                            worker_id.as_str(),
                            vec![mat_id.to_string(), storage_id.to_string()],
                            &assignment_id.to_string(),
                            format!("{} 从库房领出 {} x{}", worker_id, mat_id, qty),
                        );
                    }

                    let sample_id = match &asg.kind {
                        WorkRequestKind::AdvanceSampleStage { sample_id, .. } => *sample_id,
                        _ => unreachable!(),
                    };
                    let source_station_id = match &self.samples[&sample_id].location {
                        SampleLocation::Stored { station_id }
                        | SampleLocation::OnStation { station_id } => station_id.clone(),
                        other => {
                            return Err(SimError::InvariantViolation {
                                message: format!("unexpected sample location {other:?}"),
                            });
                        }
                    };
                    let source_goal = self.stations[&source_station_id].entry_pos;
                    self.assignments.get_mut(&assignment_id).unwrap().step =
                        AssignmentStep::WalkToSampleSource {
                            source_station_id,
                            goal: source_goal,
                        };
                }
                AssignmentStep::WalkToSampleSource {
                    source_station_id,
                    goal,
                } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    let (sample_id, target_station_id) = match &asg.kind {
                        WorkRequestKind::AdvanceSampleStage {
                            sample_id,
                            target_station_id,
                            ..
                        } => (*sample_id, target_station_id.clone()),
                        _ => unreachable!(),
                    };

                    // Pick up sample physically.
                    let was_on_processing = {
                        let st = &self.stations[&source_station_id];
                        st.kind.is_processing()
                    };
                    self.move_sample(
                        sample_id,
                        SampleLocation::Carried {
                            worker_id: worker_id.clone(),
                        },
                    )?;

                    if let Some(sample_tok) = asg.sample_token {
                        self.reservations
                            .release(
                                sample_tok,
                                &ReservationOwner::Assignment { id: assignment_id },
                                &mut self.materials,
                            )
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                        self.assignments
                            .get_mut(&assignment_id)
                            .unwrap()
                            .sample_token = None;
                    }

                    self.push_audit(
                        AuditEventKind::SamplePickedUp,
                        worker_id.as_str(),
                        vec![sample_id.to_string(), source_station_id.to_string()],
                        &assignment_id.to_string(),
                        format!(
                            "{} 从 {} 取走样品 {}",
                            worker_id, source_station_id, sample_id
                        ),
                    );

                    // Release upstream OutputReady ONLY when sample is physically picked up!
                    if was_on_processing {
                        let upstream_tok = self
                            .reservations
                            .station_tokens
                            .get(&source_station_id)
                            .copied();
                        if let Some(tok) = upstream_tok {
                            self.reservations
                                .release(
                                    tok,
                                    &ReservationOwner::OutputSample { id: sample_id },
                                    &mut self.materials,
                                )
                                .map_err(|m| SimError::InvariantViolation { message: m })?;
                        }
                        {
                            let st = self.stations.get_mut(&source_station_id).unwrap();
                            st.flush_metrics(&self.reservations, now);
                            st.slot = ProcessSlot::Empty;
                            st.cleanliness = StationCleanliness::Dirty { since_ms: now };
                        }
                        self.push_audit(
                            AuditEventKind::StationDirty,
                            source_station_id.as_str(),
                            vec![source_station_id.to_string(), sample_id.to_string()],
                            &assignment_id.to_string(),
                            format!(
                                "样品 {} 已取走，{} 进入待清洁状态",
                                sample_id, source_station_id
                            ),
                        );
                        self.schedule_dispatch(now);
                    }

                    let target_goal = self.stations[&target_station_id].entry_pos;
                    self.assignments.get_mut(&assignment_id).unwrap().step =
                        AssignmentStep::WalkToTargetStation { goal: target_goal };
                }
                AssignmentStep::WalkToTargetStation { goal } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    let (order_id, sample_id, stage_index, target_station_id) = match &asg.kind {
                        WorkRequestKind::AdvanceSampleStage {
                            order_id,
                            sample_id,
                            stage_index,
                            target_station_id,
                            ..
                        } => (
                            *order_id,
                            *sample_id,
                            *stage_index,
                            target_station_id.clone(),
                        ),
                        _ => unreachable!(),
                    };

                    if self.stations[&target_station_id].fault.is_some() {
                        self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                            &self.assignments,
                            &self.operations,
                            now,
                        );
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::WaitStationRepairForSetup {
                                station_id: target_station_id,
                            };
                        return Ok(());
                    }

                    // Consume carried materials upon manual stage start.
                    let carried = std::mem::take(
                        &mut self
                            .assignments
                            .get_mut(&assignment_id)
                            .unwrap()
                            .carried_materials,
                    );
                    for (mat_id, qty) in carried {
                        self.materials
                            .get_mut(&mat_id)
                            .unwrap()
                            .consume_issued(qty)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                        self.push_audit(
                            AuditEventKind::MaterialConsumed,
                            worker_id.as_str(),
                            vec![mat_id.to_string(), target_station_id.to_string()],
                            &assignment_id.to_string(),
                            format!(
                                "{} 在 {} 消耗 {} x{}",
                                worker_id, target_station_id, mat_id, qty
                            ),
                        );
                    }

                    self.move_sample(
                        sample_id,
                        SampleLocation::OnStation {
                            station_id: target_station_id.clone(),
                        },
                    )?;
                    self.push_audit(
                        AuditEventKind::SamplePlaced,
                        worker_id.as_str(),
                        vec![sample_id.to_string(), target_station_id.to_string()],
                        &assignment_id.to_string(),
                        format!(
                            "{} 将样品 {} 放到 {}",
                            worker_id, sample_id, target_station_id
                        ),
                    );

                    let manual_ms = {
                        let ord = &self.orders[&order_id];
                        let rec = self
                            .scenario
                            .recipes
                            .iter()
                            .find(|r| r.id == ord.recipe_id)
                            .unwrap();
                        rec.stages[stage_index].manual_ms
                    };
                    let station_token =
                        asg.station_token
                            .ok_or_else(|| SimError::InvariantViolation {
                                message: format!(
                                    "assignment {assignment_id} missing station_token"
                                ),
                            })?;
                    let op_id = self.id_counters.alloc_operation();
                    self.reservations
                        .transfer_owner(
                            station_token,
                            &ReservationOwner::Assignment { id: assignment_id },
                            ReservationOwner::Operation { id: op_id },
                        )
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    self.assignments
                        .get_mut(&assignment_id)
                        .unwrap()
                        .station_token = None;

                    let finishes_at = now
                        .checked_add_ms(manual_ms)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let op = Operation {
                        id: op_id,
                        kind: OperationKind::ManualStage,
                        station_id: target_station_id.clone(),
                        worker_id: Some(worker_id.clone()),
                        assignment_id: Some(assignment_id),
                        order_id: Some(order_id),
                        sample_id: Some(sample_id),
                        stage_index: Some(stage_index),
                        tool_id: None,
                        station_token,
                        generation: 1,
                        total_duration_ms: manual_ms,
                        remaining_ms: manual_ms,
                        segment_started_at_ms: now,
                        paused_by_fault: false,
                    };
                    self.operations.insert(op_id, op);

                    {
                        let st = self.stations.get_mut(&target_station_id).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.slot = ProcessSlot::ManualLoading {
                            sample_id,
                            worker_id: worker_id.clone(),
                            operation_id: op_id,
                        };
                    }
                    {
                        let w = self.workers.get_mut(&worker_id).unwrap();
                        w.flush_metrics(&self.assignments, &self.operations, now);
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::PerformingManualStage {
                                operation_id: op_id,
                            };
                    }
                    self.push_event(
                        finishes_at,
                        EventPhase::WorldChange,
                        EventPayload::OperationCompleted {
                            operation_id: op_id,
                            generation: 1,
                        },
                    );
                    self.push_audit(
                        AuditEventKind::OperationStarted,
                        worker_id.as_str(),
                        vec![
                            op_id.to_string(),
                            target_station_id.to_string(),
                            sample_id.to_string(),
                        ],
                        &assignment_id.to_string(),
                        format!(
                            "{} 在 {} 开始人工上机（{}ms）",
                            worker_id, target_station_id, manual_ms
                        ),
                    );
                    return Ok(());
                }
                AssignmentStep::WaitStationRepairForSetup { station_id } => {
                    if self.stations[&station_id].fault.is_none() {
                        let goal = self.stations[&station_id].entry_pos;
                        self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                            &self.assignments,
                            &self.operations,
                            now,
                        );
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::WalkToTargetStation { goal };
                    } else {
                        return Ok(());
                    }
                }
                AssignmentStep::WalkToToolDockForCheckout { dock_id, goal } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    let (station_id, tool_id) = match &asg.kind {
                        WorkRequestKind::CleanStation {
                            station_id,
                            tool_id,
                        } => (station_id.clone(), tool_id.clone()),
                        _ => unreachable!(),
                    };
                    self.tools.get_mut(&tool_id).unwrap().state = SharedToolState::CheckedOut {
                        worker_id: worker_id.clone(),
                        assignment_id,
                    };
                    self.workers.get_mut(&worker_id).unwrap().carried_tool = Some(tool_id.clone());
                    self.push_audit(
                        AuditEventKind::ToolCheckedOut,
                        worker_id.as_str(),
                        vec![tool_id.to_string(), dock_id.to_string()],
                        &assignment_id.to_string(),
                        format!("{} 从 {} 借出清洁工具 {}", worker_id, dock_id, tool_id),
                    );
                    let dirty_goal = self.stations[&station_id].entry_pos;
                    self.assignments.get_mut(&assignment_id).unwrap().step =
                        AssignmentStep::WalkToDirtyStation { goal: dirty_goal };
                }
                AssignmentStep::WalkToDirtyStation { goal } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    let (station_id, tool_id) = match &asg.kind {
                        WorkRequestKind::CleanStation {
                            station_id,
                            tool_id,
                        } => (station_id.clone(), tool_id.clone()),
                        _ => unreachable!(),
                    };
                    if self.stations[&station_id].fault.is_some() {
                        self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                            &self.assignments,
                            &self.operations,
                            now,
                        );
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::WaitStationRepairForClean { station_id };
                        return Ok(());
                    }

                    let clean_ms = self.stations[&station_id].clean_ms;
                    let station_token =
                        asg.station_token
                            .ok_or_else(|| SimError::InvariantViolation {
                                message: format!(
                                    "clean assignment {assignment_id} missing station_token"
                                ),
                            })?;
                    let op_id = self.id_counters.alloc_operation();
                    self.reservations
                        .transfer_owner(
                            station_token,
                            &ReservationOwner::Assignment { id: assignment_id },
                            ReservationOwner::Operation { id: op_id },
                        )
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    self.assignments
                        .get_mut(&assignment_id)
                        .unwrap()
                        .station_token = None;

                    let finishes_at = now
                        .checked_add_ms(clean_ms)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    self.operations.insert(
                        op_id,
                        Operation {
                            id: op_id,
                            kind: OperationKind::Cleaning,
                            station_id: station_id.clone(),
                            worker_id: Some(worker_id.clone()),
                            assignment_id: Some(assignment_id),
                            order_id: None,
                            sample_id: None,
                            stage_index: None,
                            tool_id: Some(tool_id.clone()),
                            station_token,
                            generation: 1,
                            total_duration_ms: clean_ms,
                            remaining_ms: clean_ms,
                            segment_started_at_ms: now,
                            paused_by_fault: false,
                        },
                    );
                    {
                        let st = self.stations.get_mut(&station_id).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.cleanliness = StationCleanliness::CleaningInProgress {
                            worker_id: worker_id.clone(),
                            tool_id: tool_id.clone(),
                            operation_id: op_id,
                        };
                    }
                    {
                        let w = self.workers.get_mut(&worker_id).unwrap();
                        w.flush_metrics(&self.assignments, &self.operations, now);
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::PerformingClean {
                                operation_id: op_id,
                            };
                    }
                    self.push_event(
                        finishes_at,
                        EventPhase::WorldChange,
                        EventPayload::OperationCompleted {
                            operation_id: op_id,
                            generation: 1,
                        },
                    );
                    self.push_audit(
                        AuditEventKind::CleaningStarted,
                        worker_id.as_str(),
                        vec![
                            op_id.to_string(),
                            station_id.to_string(),
                            tool_id.to_string(),
                        ],
                        &assignment_id.to_string(),
                        format!(
                            "{} 使用 {} 开始清洁 {}（{}ms）",
                            worker_id, tool_id, station_id, clean_ms
                        ),
                    );
                    return Ok(());
                }
                AssignmentStep::WaitStationRepairForClean { station_id } => {
                    if self.stations[&station_id].fault.is_none() {
                        let goal = self.stations[&station_id].entry_pos;
                        self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                            &self.assignments,
                            &self.operations,
                            now,
                        );
                        self.assignments.get_mut(&assignment_id).unwrap().step =
                            AssignmentStep::WalkToDirtyStation { goal };
                    } else {
                        return Ok(());
                    }
                }
                AssignmentStep::WalkToToolDockForReturn { dock_id, goal } => {
                    if worker_pos != goal {
                        self.start_worker_walk(&worker_id, assignment_id, goal, now)?;
                        return Ok(());
                    }
                    let (station_id, tool_id) = match &asg.kind {
                        WorkRequestKind::CleanStation {
                            station_id,
                            tool_id,
                        } => (station_id.clone(), tool_id.clone()),
                        _ => unreachable!(),
                    };

                    // Return tool (even if tool.accepting_reservations == false) and mark station Clean.
                    self.tools.get_mut(&tool_id).unwrap().state = SharedToolState::Docked {
                        dock_id: dock_id.clone(),
                    };
                    {
                        let w = self.workers.get_mut(&worker_id).unwrap();
                        w.flush_metrics(&self.assignments, &self.operations, now);
                        w.carried_tool = None;
                        w.assignment_id = None;
                    }
                    {
                        let st = self.stations.get_mut(&station_id).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.cleanliness = StationCleanliness::Clean;
                    }

                    let owner = ReservationOwner::Assignment { id: assignment_id };
                    if let Some(tok) = asg.station_token {
                        self.reservations
                            .release(tok, &owner, &mut self.materials)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                    }
                    if let Some(tok) = asg.tool_token {
                        self.reservations
                            .release(tok, &owner, &mut self.materials)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                    }
                    self.reservations
                        .release(asg.worker_token, &owner, &mut self.materials)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;

                    self.assignments.remove(&assignment_id);
                    self.push_audit(
                        AuditEventKind::ToolReturned,
                        worker_id.as_str(),
                        vec![tool_id.to_string(), dock_id.to_string()],
                        &assignment_id.to_string(),
                        format!("{} 归还清洁工具 {} 至 {}", worker_id, tool_id, dock_id),
                    );
                    self.push_audit(
                        AuditEventKind::StationCleaned,
                        station_id.as_str(),
                        vec![station_id.to_string()],
                        &assignment_id.to_string(),
                        format!("{} 清洁收尾完成，恢复可接新单", station_id),
                    );
                    self.schedule_dispatch(now);
                    return Ok(());
                }
                AssignmentStep::PerformingManualStage { .. }
                | AssignmentStep::PerformingClean { .. } => {
                    return Ok(());
                }
            }
        }

        Err(SimError::SyncActionChainLimitExceeded {
            detail: format!(
                "assignment {assignment_id} exceeded {MAX_SYNC_CHAIN_STEPS} sync steps"
            ),
        })
    }

    fn handle_operation_completed(
        &mut self,
        operation_id: OperationId,
        generation: u64,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let Some(op) = self.operations.get(&operation_id).cloned() else {
            return Ok(());
        };
        if op.paused_by_fault || op.generation != generation {
            // Stale event from before fault/pause: ignore cleanly.
            return Ok(());
        }
        self.stations
            .get_mut(&op.station_id)
            .unwrap()
            .flush_metrics(&self.reservations, now);
        if let Some(ref wid) = op.worker_id {
            self.workers.get_mut(wid).unwrap().flush_metrics(
                &self.assignments,
                &self.operations,
                now,
            );
        }
        self.operations.remove(&operation_id);

        match op.kind {
            OperationKind::ManualStage => {
                let worker_id = op.worker_id.clone().expect("manual op has worker");
                let assignment_id = op.assignment_id.expect("manual op has assignment");
                let order_id = op.order_id.expect("manual op has order");
                let sample_id = op.sample_id.expect("manual op has sample");
                let stage_index = op.stage_index.expect("manual op has stage_index");
                let station_id = op.station_id.clone();

                // Free worker & assignment immediately upon manual completion.
                if let Some(asg) = self.assignments.remove(&assignment_id) {
                    let w = self.workers.get_mut(&worker_id).unwrap();
                    w.flush_metrics(&self.assignments, &self.operations, now);
                    w.assignment_id = None;
                    self.reservations
                        .release(
                            asg.worker_token,
                            &ReservationOwner::Assignment { id: assignment_id },
                            &mut self.materials,
                        )
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                }

                let stage_def = {
                    let ord = &self.orders[&order_id];
                    let rec = self
                        .scenario
                        .recipes
                        .iter()
                        .find(|r| r.id == ord.recipe_id)
                        .unwrap();
                    rec.stages[stage_index].clone()
                };

                self.push_audit(
                    AuditEventKind::OperationCompleted,
                    worker_id.as_str(),
                    vec![
                        operation_id.to_string(),
                        station_id.to_string(),
                        sample_id.to_string(),
                    ],
                    source_ref,
                    format!(
                        "{} 在 {} 完成工序「{}」人工操作",
                        worker_id, station_id, stage_def.name_zh
                    ),
                );

                if stage_def.station_kind == StationKind::Archive {
                    self.move_sample(
                        sample_id,
                        SampleLocation::Archived {
                            station_id: station_id.clone(),
                        },
                    )?;
                    {
                        let st = self.stations.get_mut(&station_id).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.slot = ProcessSlot::Empty;
                    }
                    self.reservations
                        .release(
                            op.station_token,
                            &ReservationOwner::Operation { id: operation_id },
                            &mut self.materials,
                        )
                        .map_err(|m| SimError::InvariantViolation { message: m })?;

                    let ord = self.orders.get_mut(&order_id).unwrap();
                    ord.status = OrderStatus::Completed {
                        completed_at_ms: now,
                    };
                    let ocode = ord.order_code.clone();
                    self.push_audit(
                        AuditEventKind::OrderCompleted,
                        "order",
                        vec![order_id.to_string(), sample_id.to_string()],
                        source_ref,
                        format!("实验订单 {ocode} ({order_id}) 已归档完成"),
                    );
                    self.schedule_dispatch(now);
                } else if let Some(auto_ms) = stage_def.auto_ms {
                    // Start unattended AutoStage; worker is already released.
                    let auto_op_id = self.id_counters.alloc_operation();
                    self.reservations
                        .transfer_owner(
                            op.station_token,
                            &ReservationOwner::Operation { id: operation_id },
                            ReservationOwner::Operation { id: auto_op_id },
                        )
                        .map_err(|m| SimError::InvariantViolation { message: m })?;

                    let finishes_at = now
                        .checked_add_ms(auto_ms)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    self.operations.insert(
                        auto_op_id,
                        Operation {
                            id: auto_op_id,
                            kind: OperationKind::AutoStage,
                            station_id: station_id.clone(),
                            worker_id: None,
                            assignment_id: None,
                            order_id: Some(order_id),
                            sample_id: Some(sample_id),
                            stage_index: Some(stage_index),
                            tool_id: None,
                            station_token: op.station_token,
                            generation: 1,
                            total_duration_ms: auto_ms,
                            remaining_ms: auto_ms,
                            segment_started_at_ms: now,
                            paused_by_fault: false,
                        },
                    );
                    {
                        let st = self.stations.get_mut(&station_id).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.slot = ProcessSlot::AutoRunning {
                            sample_id,
                            operation_id: auto_op_id,
                        };
                    }
                    self.push_event(
                        finishes_at,
                        EventPhase::WorldChange,
                        EventPayload::OperationCompleted {
                            operation_id: auto_op_id,
                            generation: 1,
                        },
                    );
                    self.push_audit(
                        AuditEventKind::OperationStarted,
                        station_id.as_str(),
                        vec![auto_op_id.to_string(), sample_id.to_string()],
                        source_ref,
                        format!(
                            "{} 开始无人值守运行「{}」（{}ms，人员已释放）",
                            station_id, stage_def.name_zh, auto_ms
                        ),
                    );
                    self.schedule_dispatch(now);
                } else {
                    self.finish_stage_to_output(
                        operation_id,
                        op.station_token,
                        &station_id,
                        order_id,
                        sample_id,
                        now,
                    )?;
                }
            }
            OperationKind::AutoStage => {
                let order_id = op.order_id.expect("auto op has order");
                let sample_id = op.sample_id.expect("auto op has sample");
                let station_id = op.station_id.clone();

                self.push_audit(
                    AuditEventKind::OperationCompleted,
                    station_id.as_str(),
                    vec![
                        operation_id.to_string(),
                        station_id.to_string(),
                        sample_id.to_string(),
                    ],
                    source_ref,
                    format!("{} 完成无人值守自动运行", station_id),
                );
                self.finish_stage_to_output(
                    operation_id,
                    op.station_token,
                    &station_id,
                    order_id,
                    sample_id,
                    now,
                )?;
            }
            OperationKind::Cleaning => {
                let worker_id = op.worker_id.clone().expect("clean op has worker");
                let assignment_id = op.assignment_id.expect("clean op has assignment");
                let tool_id = op.tool_id.clone().expect("clean op has tool");
                let station_id = op.station_id.clone();
                let dock_id = self.tools[&tool_id].dock_station_id.clone();
                let dock_goal = self.stations[&dock_id].entry_pos;

                self.reservations
                    .transfer_owner(
                        op.station_token,
                        &ReservationOwner::Operation { id: operation_id },
                        ReservationOwner::Assignment { id: assignment_id },
                    )
                    .map_err(|m| SimError::InvariantViolation { message: m })?;

                {
                    let st = self.stations.get_mut(&station_id).unwrap();
                    st.flush_metrics(&self.reservations, now);
                    st.cleanliness = StationCleanliness::WaitingToolReturn {
                        worker_id: worker_id.clone(),
                        tool_id: tool_id.clone(),
                        assignment_id,
                    };
                }
                {
                    let w = self.workers.get_mut(&worker_id).unwrap();
                    w.flush_metrics(&self.assignments, &self.operations, now);
                    let asg = self.assignments.get_mut(&assignment_id).unwrap();
                    asg.station_token = Some(op.station_token);
                    asg.step = AssignmentStep::WalkToToolDockForReturn {
                        dock_id,
                        goal: dock_goal,
                    };
                }
                self.push_audit(
                    AuditEventKind::OperationCompleted,
                    worker_id.as_str(),
                    vec![
                        operation_id.to_string(),
                        station_id.to_string(),
                        tool_id.to_string(),
                    ],
                    source_ref,
                    format!(
                        "{} 完成 {} 清洁操作，返回归还工具 {}",
                        worker_id, station_id, tool_id
                    ),
                );
                self.advance_assignment_sync(assignment_id, now)?;
            }
        }
        Ok(())
    }

    fn finish_stage_to_output(
        &mut self,
        operation_id: OperationId,
        station_token: ReservationTokenId,
        station_id: &StationId,
        order_id: OrderId,
        sample_id: SampleId,
        now: SimTime,
    ) -> Result<(), SimError> {
        self.reservations
            .transfer_owner(
                station_token,
                &ReservationOwner::Operation { id: operation_id },
                ReservationOwner::OutputSample { id: sample_id },
            )
            .map_err(|m| SimError::InvariantViolation { message: m })?;

        {
            let st = self.stations.get_mut(station_id).unwrap();
            st.flush_metrics(&self.reservations, now);
            st.slot = ProcessSlot::OutputReady {
                sample_id,
                ready_since_ms: now,
            };
        }

        if let Some(ord) = self.orders.get_mut(&order_id) {
            ord.current_stage_index += 1;
        }
        if let Some(smp) = self.samples.get_mut(&sample_id) {
            smp.current_stage_index += 1;
        }
        self.schedule_dispatch(now);
        Ok(())
    }

    fn handle_inject_fault(
        &mut self,
        station_id: &StationId,
        auto_repair_after_ms: Option<u64>,
        reason: Option<String>,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let now = self.now_ms;
        let Some(st_check) = self.stations.get(station_id) else {
            return Ok((
                false,
                "UNKNOWN_STATION".to_string(),
                format!("未知设备 {station_id}"),
                false,
            ));
        };
        if !st_check.kind.is_processing() {
            return Ok((
                false,
                "STATION_NOT_FAULTABLE".to_string(),
                format!("基础物流位点 {station_id} 不支持注入故障"),
                false,
            ));
        }
        if st_check.fault.is_some() {
            return Ok((
                false,
                "ALREADY_FAULTED".to_string(),
                format!("{} 当前已处于故障状态", st_check.name_zh),
                false,
            ));
        }
        if let Some(d) = auto_repair_after_ms
            && d == 0
        {
            return Ok((
                false,
                "INVALID_REPAIR_DURATION".to_string(),
                "自动修复时长必须大于 0 ms".to_string(),
                false,
            ));
        }

        let op_id_opt = st_check.current_operation_id();
        let reason_zh = reason
            .filter(|r| !r.trim().is_empty())
            .unwrap_or_else(|| "人工注入设备故障".to_string());

        if let Some(op_id) = op_id_opt {
            if let Some(w_id) = self
                .operations
                .get(&op_id)
                .and_then(|o| o.worker_id.clone())
            {
                self.workers.get_mut(&w_id).unwrap().flush_metrics(
                    &self.assignments,
                    &self.operations,
                    now,
                );
            }
            if let Some(op) = self.operations.get_mut(&op_id)
                && !op.paused_by_fault
            {
                let elapsed = now.saturating_sub(op.segment_started_at_ms);
                op.remaining_ms = op.remaining_ms.saturating_sub(elapsed);
                op.paused_by_fault = true;
                op.generation += 1;
            }
        }

        let auto_repair_at_ms = match auto_repair_after_ms {
            Some(d) => Some(
                now.checked_add_ms(d)
                    .map_err(|m| SimError::InvariantViolation { message: m })?,
            ),
            None => None,
        };

        let (repair_gen, st_name) = {
            let st = self.stations.get_mut(station_id).unwrap();
            st.flush_metrics(&self.reservations, now);
            let repair_gen = st.next_repair_generation;
            st.next_repair_generation += 1;
            st.fault = Some(StationFault {
                injected_at_ms: now,
                reason_zh: reason_zh.clone(),
                auto_repair_at_ms,
                repair_generation: repair_gen,
            });
            (repair_gen, st.name_zh.clone())
        };

        if let Some(repair_at) = auto_repair_at_ms {
            self.push_event(
                repair_at,
                EventPhase::WorldChange,
                EventPayload::StationAutoRepaired {
                    station_id: station_id.clone(),
                    repair_generation: repair_gen,
                },
            );
        }

        self.push_audit(
            AuditEventKind::FaultInjected,
            "player",
            vec![station_id.to_string()],
            source_ref,
            format!("{st_name}({station_id}) 发生故障：{reason_zh}"),
        );
        if let Some(op_id) = op_id_opt {
            let rem = self.operations[&op_id].remaining_ms;
            self.push_audit(
                AuditEventKind::OperationPausedByFault,
                station_id.as_str(),
                vec![op_id.to_string(), station_id.to_string()],
                source_ref,
                format!("作业 {op_id} 因故障暂停，保留剩余时长 {rem}ms"),
            );
        }

        Ok((
            true,
            "OK".to_string(),
            format!("{st_name} 已注入故障"),
            true,
        ))
    }

    fn handle_repair_station(
        &mut self,
        station_id: &StationId,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let Some(st) = self.stations.get(station_id) else {
            return Ok((
                false,
                "UNKNOWN_STATION".to_string(),
                format!("未知设备 {station_id}"),
                false,
            ));
        };
        if st.fault.is_none() {
            return Ok((
                false,
                "STATION_NOT_FAULTED".to_string(),
                format!("{} 当前未处于故障状态", st.name_zh),
                false,
            ));
        }
        let st_name = st.name_zh.clone();
        self.clear_station_fault(station_id, self.now_ms, source_ref, false)?;
        Ok((true, "OK".to_string(), format!("{st_name} 已修复"), true))
    }

    fn clear_station_fault(
        &mut self,
        station_id: &StationId,
        now: SimTime,
        source_ref: &str,
        is_auto: bool,
    ) -> Result<(), SimError> {
        let (op_id_opt, st_name) = {
            let st = self.stations.get_mut(station_id).unwrap();
            st.flush_metrics(&self.reservations, now);
            st.fault = None;
            st.next_repair_generation += 1;
            (st.current_operation_id(), st.name_zh.clone())
        };

        self.push_audit(
            AuditEventKind::StationRepaired,
            if is_auto {
                station_id.as_str()
            } else {
                "player"
            },
            vec![station_id.to_string()],
            source_ref,
            format!(
                "{}({}){}",
                st_name,
                station_id,
                if is_auto {
                    "自然修复完成"
                } else {
                    "手动修复完成"
                }
            ),
        );

        if let Some(op_id) = op_id_opt {
            if let Some(w_id) = self
                .operations
                .get(&op_id)
                .and_then(|o| o.worker_id.clone())
            {
                self.workers.get_mut(&w_id).unwrap().flush_metrics(
                    &self.assignments,
                    &self.operations,
                    now,
                );
            }
            if let Some(op) = self.operations.get_mut(&op_id)
                && op.paused_by_fault
            {
                op.paused_by_fault = false;
                op.generation += 1;
                op.segment_started_at_ms = now;
                let new_gen = op.generation;
                let rem = op.remaining_ms;
                if rem == 0 {
                    // Should only happen if fault hit at exact completion boundary before event popped,
                    // handle synchronously via WorldChange at `now`.
                    self.push_event(
                        now,
                        EventPhase::WorldChange,
                        EventPayload::OperationCompleted {
                            operation_id: op_id,
                            generation: new_gen,
                        },
                    );
                } else {
                    let finish_at = now
                        .checked_add_ms(rem)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    self.push_event(
                        finish_at,
                        EventPhase::WorldChange,
                        EventPayload::OperationCompleted {
                            operation_id: op_id,
                            generation: new_gen,
                        },
                    );
                }
                self.push_audit(
                    AuditEventKind::OperationResumed,
                    station_id.as_str(),
                    vec![op_id.to_string(), station_id.to_string()],
                    source_ref,
                    format!("作业 {op_id} 从原剩余时长 {rem}ms 继续执行"),
                );
            }
        }

        // Resume any worker waiting at this station's entry for repair.
        let waiting_asgs: Vec<AssignmentId> = self
            .assignments
            .values()
            .filter(|a| match &a.step {
                AssignmentStep::WaitStationRepairForSetup { station_id: sid }
                | AssignmentStep::WaitStationRepairForClean { station_id: sid } => {
                    sid == station_id
                }
                _ => false,
            })
            .map(|a| a.id)
            .collect();

        for asg_id in waiting_asgs {
            self.advance_assignment_sync(asg_id, now)?;
        }

        self.schedule_dispatch(now);
        Ok(())
    }

    fn dispatch_phase(&mut self, now: SimTime, source_ref: &str) -> Result<(), SimError> {
        let default_storage = self.default_storage_id();
        let mut dist_tables: BTreeMap<GridPos, Vec<u32>> = BTreeMap::new();

        loop {
            let idle_workers: Vec<WorkerId> = self
                .workers
                .values()
                .filter(|w| {
                    w.active
                        && w.assignment_id.is_none()
                        && !self.reservations.worker_tokens.contains_key(&w.id)
                })
                .map(|w| w.id.clone())
                .collect();

            if idle_workers.is_empty() {
                break;
            }

            let mut candidates: Vec<CandidateWork> = Vec::new();

            // 1. CleanStation candidates
            let docked_tool = self
                .tools
                .values()
                .find(|t| {
                    t.accepting_reservations
                        && matches!(t.state, SharedToolState::Docked { .. })
                        && !self.reservations.tool_tokens.contains_key(&t.id)
                })
                .cloned();

            if let Some(tool) = docked_tool {
                for st in self.stations.values() {
                    if st.kind.is_processing()
                        && matches!(st.cleanliness, StationCleanliness::Dirty { .. })
                        && matches!(st.slot, ProcessSlot::Empty)
                        && st.fault.is_none()
                        && !self.reservations.station_tokens.contains_key(&st.id)
                    {
                        candidates.push(CandidateWork::CleanStation {
                            station_id: st.id.clone(),
                            tool_id: tool.id.clone(),
                            dock_id: tool.dock_station_id.clone(),
                        });
                    }
                }
            }

            // 2. AdvanceOrder candidates
            for ord in self.orders.values() {
                if !matches!(ord.status, OrderStatus::Active) {
                    continue;
                }
                let sample = &self.samples[&ord.sample_id];
                if self.reservations.sample_tokens.contains_key(&sample.id) {
                    continue;
                }
                let source_station_id = match &sample.location {
                    SampleLocation::Stored { station_id } => station_id.clone(),
                    SampleLocation::OnStation { station_id } => {
                        let st = &self.stations[station_id];
                        if !matches!(st.slot, ProcessSlot::OutputReady { sample_id, .. } if sample_id == sample.id)
                        {
                            continue;
                        }
                        station_id.clone()
                    }
                    SampleLocation::Carried { .. } | SampleLocation::Archived { .. } => continue,
                };

                let Some(recipe) = self.scenario.recipes.iter().find(|r| r.id == ord.recipe_id)
                else {
                    continue;
                };
                let Some(stage) = recipe.stages.get(ord.current_stage_index) else {
                    continue;
                };

                // Check material availability
                let mut mats_ok = true;
                for (mat_id, &qty) in &stage.consumables {
                    if self
                        .materials
                        .get(mat_id)
                        .map(|m| m.reservable() < qty)
                        .unwrap_or(true)
                    {
                        mats_ok = false;
                        break;
                    }
                }
                if !mats_ok {
                    continue;
                }

                for st in self.stations.values() {
                    if st.kind != stage.station_kind
                        || st.availability != StationAvailability::Active
                        || st.fault.is_some()
                        || self.reservations.station_tokens.contains_key(&st.id)
                    {
                        continue;
                    }
                    let cap_ok = if st.kind == StationKind::Archive {
                        st.archived_samples.len() < st.archive_capacity.unwrap_or(0) as usize
                    } else {
                        matches!(st.slot, ProcessSlot::Empty)
                            && matches!(st.cleanliness, StationCleanliness::Clean)
                    };
                    if !cap_ok {
                        continue;
                    }
                    candidates.push(CandidateWork::AdvanceOrder {
                        order_id: ord.id,
                        sample_id: sample.id,
                        stage_index: ord.current_stage_index,
                        category: stage.category,
                        priority: ord.priority,
                        source_station_id: source_station_id.clone(),
                        target_station_id: st.id.clone(),
                        consumables: stage.consumables.clone(),
                        storage_id: if stage.consumables.is_empty() {
                            None
                        } else {
                            default_storage.clone()
                        },
                    });
                }
            }

            if candidates.is_empty() {
                break;
            }

            let mut best: Option<(DispatchKey, usize)> = None;
            for wid in &idle_workers {
                let worker = &self.workers[wid];
                for (cand_idx, cand) in candidates.iter().enumerate() {
                    let (cat, urgency_rank, stage_rev, primary_id, target_st_id, waypoints) =
                        match cand {
                            CandidateWork::CleanStation {
                                station_id,
                                dock_id,
                                ..
                            } => (
                                WorkCategory::Cleaning,
                                1u8,
                                0u8,
                                station_id.to_string(),
                                station_id.clone(),
                                vec![
                                    self.stations[dock_id].entry_pos,
                                    self.stations[station_id].entry_pos,
                                    self.stations[dock_id].entry_pos,
                                ],
                            ),
                            CandidateWork::AdvanceOrder {
                                order_id,
                                stage_index,
                                category,
                                priority,
                                source_station_id,
                                target_station_id,
                                storage_id,
                                ..
                            } => {
                                let mut wps = Vec::with_capacity(3);
                                if let Some(sid) = storage_id {
                                    wps.push(self.stations[sid].entry_pos);
                                }
                                wps.push(self.stations[source_station_id].entry_pos);
                                wps.push(self.stations[target_station_id].entry_pos);
                                (
                                    *category,
                                    priority.urgency_rank(),
                                    u8::MAX.saturating_sub((*stage_index).min(255) as u8),
                                    order_id.to_string(),
                                    target_station_id.clone(),
                                    wps,
                                )
                            }
                        };

                    let pref_rank = worker.preferences.get(&cat).copied().unwrap_or(0);
                    if pref_rank == 0 {
                        continue;
                    }
                    let mut total_tiles = 0u32;
                    let mut cur_pos = worker.pos;
                    let mut reachable = true;
                    for &wp in &waypoints {
                        let table = dist_tables
                            .entry(cur_pos)
                            .or_insert_with(|| self.grid.distances_from(cur_pos));
                        let Some(d) = self.grid.lookup_distance(table, wp) else {
                            reachable = false;
                            break;
                        };
                        total_tiles = total_tiles.saturating_add(d);
                        cur_pos = wp;
                    }
                    if !reachable {
                        continue;
                    }
                    let key = DispatchKey {
                        worker_pref_rank: pref_rank,
                        urgency_rank,
                        stage_reverse: stage_rev,
                        total_route_tiles: total_tiles,
                        primary_id,
                        worker_id: wid.clone(),
                        target_station_id: target_st_id,
                    };
                    if best.as_ref().map(|(bkey, _)| &key < bkey).unwrap_or(true) {
                        best = Some((key, cand_idx));
                    }
                }
            }

            let Some((best_key, cand_idx)) = best else {
                break;
            };

            let chosen = candidates.swap_remove(cand_idx);
            let worker_id = best_key.worker_id;
            let asg_id = self.id_counters.alloc_assignment();
            let req_id = self.id_counters.alloc_work_request();
            let owner = ReservationOwner::Assignment { id: asg_id };

            match chosen {
                CandidateWork::CleanStation {
                    station_id,
                    tool_id,
                    dock_id,
                } => {
                    self.stations
                        .get_mut(&station_id)
                        .unwrap()
                        .flush_metrics(&self.reservations, now);
                    self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                        &self.assignments,
                        &self.operations,
                        now,
                    );
                    let requests = vec![
                        ResourceRequest::Worker(worker_id.clone()),
                        ResourceRequest::StationClean(station_id.clone()),
                        ResourceRequest::SharedTool(tool_id.clone()),
                    ];
                    let tokens = try_reserve_all(
                        owner,
                        &requests,
                        now,
                        &mut self.id_counters,
                        &mut self.reservations,
                        &self.workers,
                        &self.samples,
                        &self.stations,
                        &mut self.materials,
                        &self.tools,
                    )
                    .map_err(|m| SimError::InvariantViolation { message: m })?;

                    let kind = WorkRequestKind::CleanStation {
                        station_id: station_id.clone(),
                        tool_id: tool_id.clone(),
                    };
                    self.work_requests.insert(
                        req_id,
                        WorkRequest {
                            id: req_id,
                            kind: kind.clone(),
                            created_at_ms: now,
                        },
                    );
                    let dock_goal = self.stations[&dock_id].entry_pos;
                    self.assignments.insert(
                        asg_id,
                        Assignment {
                            id: asg_id,
                            work_request_id: req_id,
                            worker_id: worker_id.clone(),
                            kind,
                            step: AssignmentStep::WalkToToolDockForCheckout {
                                dock_id: dock_id.clone(),
                                goal: dock_goal,
                            },
                            started_at_ms: now,
                            worker_token: tokens[0],
                            sample_token: None,
                            material_tokens: BTreeMap::new(),
                            station_token: Some(tokens[1]),
                            tool_token: Some(tokens[2]),
                            carried_materials: BTreeMap::new(),
                        },
                    );
                    self.workers.get_mut(&worker_id).unwrap().assignment_id = Some(asg_id);
                    self.push_audit(
                        AuditEventKind::AssignmentStarted,
                        worker_id.as_str(),
                        vec![
                            asg_id.to_string(),
                            station_id.to_string(),
                            tool_id.to_string(),
                        ],
                        source_ref,
                        format!(
                            "{} 领取清洁 {} 任务（工具 {}）",
                            worker_id, station_id, tool_id
                        ),
                    );
                    self.advance_assignment_sync(asg_id, now)?;
                }
                CandidateWork::AdvanceOrder {
                    order_id,
                    sample_id,
                    stage_index,
                    category,
                    source_station_id,
                    target_station_id,
                    consumables,
                    storage_id,
                    ..
                } => {
                    self.stations
                        .get_mut(&target_station_id)
                        .unwrap()
                        .flush_metrics(&self.reservations, now);
                    self.workers.get_mut(&worker_id).unwrap().flush_metrics(
                        &self.assignments,
                        &self.operations,
                        now,
                    );
                    let mut requests = vec![
                        ResourceRequest::Worker(worker_id.clone()),
                        ResourceRequest::SamplePickup(sample_id),
                        ResourceRequest::StationCapacity(target_station_id.clone()),
                    ];
                    let mat_list: Vec<(MaterialId, u64)> = consumables.into_iter().collect();
                    for (mid, qty) in &mat_list {
                        requests.push(ResourceRequest::MaterialShelf {
                            material_id: mid.clone(),
                            qty: *qty,
                        });
                    }
                    let tokens = try_reserve_all(
                        owner,
                        &requests,
                        now,
                        &mut self.id_counters,
                        &mut self.reservations,
                        &self.workers,
                        &self.samples,
                        &self.stations,
                        &mut self.materials,
                        &self.tools,
                    )
                    .map_err(|m| SimError::InvariantViolation { message: m })?;

                    let mut material_tokens = BTreeMap::new();
                    for (idx, (mid, qty)) in mat_list.iter().enumerate() {
                        material_tokens.insert(mid.clone(), (tokens[3 + idx], *qty));
                    }

                    let initial_step = if let Some(sid) = storage_id {
                        let goal = self.stations[&sid].entry_pos;
                        AssignmentStep::WalkToStorageForMaterials {
                            storage_id: sid,
                            goal,
                        }
                    } else {
                        let goal = self.stations[&source_station_id].entry_pos;
                        AssignmentStep::WalkToSampleSource {
                            source_station_id: source_station_id.clone(),
                            goal,
                        }
                    };

                    let kind = WorkRequestKind::AdvanceSampleStage {
                        order_id,
                        sample_id,
                        stage_index,
                        category,
                        target_station_id: target_station_id.clone(),
                    };
                    self.work_requests.insert(
                        req_id,
                        WorkRequest {
                            id: req_id,
                            kind: kind.clone(),
                            created_at_ms: now,
                        },
                    );
                    self.assignments.insert(
                        asg_id,
                        Assignment {
                            id: asg_id,
                            work_request_id: req_id,
                            worker_id: worker_id.clone(),
                            kind,
                            step: initial_step,
                            started_at_ms: now,
                            worker_token: tokens[0],
                            sample_token: Some(tokens[1]),
                            material_tokens,
                            station_token: Some(tokens[2]),
                            tool_token: None,
                            carried_materials: BTreeMap::new(),
                        },
                    );
                    self.workers.get_mut(&worker_id).unwrap().assignment_id = Some(asg_id);
                    self.push_audit(
                        AuditEventKind::AssignmentStarted,
                        worker_id.as_str(),
                        vec![
                            asg_id.to_string(),
                            order_id.to_string(),
                            sample_id.to_string(),
                            target_station_id.to_string(),
                        ],
                        source_ref,
                        format!(
                            "{} 领取订单 {}（样品 {} → {}）",
                            worker_id, order_id, sample_id, target_station_id
                        ),
                    );
                    self.advance_assignment_sync(asg_id, now)?;
                }
            }
        }

        self.refresh_waiting_since(now);
        Ok(())
    }

    fn refresh_waiting_since(&mut self, now: SimTime) {
        let reasons = evaluate_waiting_reasons(
            &self.scenario,
            now,
            &self.orders,
            &self.samples,
            &self.stations,
            &self.materials,
            &self.workers,
            &self.tools,
            &self.reservations,
            &self.waiting_since,
        );
        let mut active_keys = BTreeSet::new();
        for (subj, r) in reasons {
            let key = (subj, r.resource_id, r.kind);
            active_keys.insert(key.clone());
            self.waiting_since.entry(key).or_insert(now);
        }
        self.waiting_since.retain(|k, _| active_keys.contains(k));
    }
}

fn run_branch(
    snapshot: Snapshot,
    branch_name: &str,
    log: &CommandLogFile,
    origin_hash: &StateHash,
    until_ms: SimTime,
) -> Result<BranchRunSummary, SimError> {
    match &log.origin {
        CommandLogOrigin::Snapshot {
            origin_snapshot_hash,
            ..
        } => {
            if origin_snapshot_hash != origin_hash {
                return Err(SimError::ReplayMismatch {
                    message: format!(
                        "branch {branch_name} origin_snapshot_hash {origin_snapshot_hash} != snapshot {origin_hash}"
                    ),
                });
            }
        }
        CommandLogOrigin::Scenario { .. } => {
            return Err(SimError::ReplayMismatch {
                message: format!("branch {branch_name} log must have Snapshot origin"),
            });
        }
    }

    let mut world = World::restore(snapshot)?;
    let commands_applied = world.apply_log_records(log, until_ms)?;
    let view = world.view();

    let mut waiting_counts_by_kind = BTreeMap::new();
    for wr in &view.waiting_reasons {
        *waiting_counts_by_kind.entry(wr.kind).or_insert(0) += 1;
    }

    let mut station_metrics = BTreeMap::new();
    for st in view.stations {
        station_metrics.insert(st.id, st.metrics);
    }
    let mut worker_metrics = BTreeMap::new();
    for w in view.workers {
        worker_metrics.insert(w.id, w.metrics);
    }

    Ok(BranchRunSummary {
        branch_name: branch_name.to_string(),
        commands_applied,
        final_now_ms: view.now_ms,
        final_state_hash: view.state_hash,
        total_orders: view.summary.total_orders,
        completed_orders: view.summary.completed_orders,
        in_progress_orders: view.summary.in_progress_orders,
        blocked_orders: view.summary.blocked_orders,
        all_orders_completed: view.summary.all_orders_completed,
        lab_settled_and_clean: view.summary.lab_settled_and_clean,
        completed_order_durations_ms: view.summary.completed_order_durations_ms,
        avg_completed_order_duration_ms: view.summary.avg_completed_order_duration_ms,
        waiting_counts_by_kind,
        station_metrics,
        worker_metrics,
    })
}
