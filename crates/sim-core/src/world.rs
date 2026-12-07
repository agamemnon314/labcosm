use crate::agent::{
    ActionAffordance, AgentScorecard, AuthorityLevel, CommandDomain, LegalActionSpace,
};
use crate::commands::{
    AdvanceReport, COMMAND_LOG_SCHEMA_VERSION, Command, CommandLogFile, CommandLogOrigin,
    CommandLogRecord, CommandOutcome, ENGINE_SEMANTICS_VERSION, TileEdit,
};
use crate::dispatch::{WorkDirective, WorkSelectionMode};
use crate::event::{EventPayload, EventPhase, EventQueue, MAX_SYNC_CHAIN_STEPS, ScheduledEvent};
use crate::hash::{CANONICAL_HASH_VERSION, StateHash};
use crate::ids::{
    AssignmentId, IdCounters, MaterialId, OperationId, OrderId, ReservationTokenId, SampleId,
    StationId, ToolId, WorkRequestId, WorkerId,
};
use crate::jobs::{
    Assignment, AssignmentStep, ExperimentOrder, InterruptOutcome, JobCondition, JobDriver,
    Operation, OperationKind, OrderPriority, OrderStatus, WorkRequest, WorkRequestKind,
};
use crate::lab::{
    CandidateWork, DispatchKey, ProcessSlot, StationCleanliness, StationFault, StationState,
    WorkerState, evaluate_waiting_reasons, step_label_zh, try_reserve_all,
};
use crate::policy::{ScheduledIncidentDef, StandingPolicySet};
use crate::resources::{
    MaterialLedger, ReservationIndex, ReservationOwner, ReservationTarget, ResourceRequest, Sample,
    SampleLocation, SharedTool, SharedToolState,
};
use crate::rooms;
use crate::scenario::{
    Scenario, ScenarioError, StationAvailability, StationDef, StationKind, TimeAssignment,
    WorkCategory, WorkerDef,
};
use crate::snapshot::{
    BranchComparisonReport, BranchRunSummary, CanonicalWorldState, ReplayReport,
    SNAPSHOT_SCHEMA_VERSION, Snapshot, SnapshotError, WaitingSinceEntry,
};
use crate::spatial::{GridMap, GridPos, MapDef, Orientation, TileKind, WorkerMotion};
use crate::tasks::{TaskId, TaskView};
use crate::think_tree::{
    AttendanceState, DecisionTrace, JobGiverKind, PersonalActivityKind, ThinkContext, ThinkNode,
    ThinkOption, WorkerColonyState, calendar_at,
};
use crate::time::SimTime;
use crate::view::{
    AuditEvent, AuditEventKind, CalendarView, MaterialView, OrderView, ReservationView, SampleView,
    StationView, ToolView, WaitingKind, WaitingReason, WorkerNeedsView, WorkerView,
    WorldSummaryView, WorldView,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

mod decisions;
mod event_validation;
mod job_runtime;
mod navigation;
mod needs;
mod task_board;
mod work_givers;
mod work_selection;
mod worker_commands;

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
    map_override: Option<MapDef>,
    next_custom_station_num: u64,
    custom_room_names: BTreeMap<String, String>,
    god_mode: bool,
    god_mode_tainted: bool,
    standing_policies: StandingPolicySet,
    pending_deliveries: BTreeMap<MaterialId, u8>,
    work_selection_mode: WorkSelectionMode,
    worker_work_modes: BTreeMap<WorkerId, WorkSelectionMode>,
    work_queues: BTreeMap<WorkerId, Vec<WorkDirective>>,
    autonomy_cursor: Option<WorkerId>,
    return_to_work_until: BTreeMap<WorkerId, SimTime>,
    pending_job_interruptions: BTreeMap<WorkerId, JobCondition>,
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
                    facility_capacity: st
                        .facility_capacity
                        .or_else(|| st.kind.default_facility_capacity()),
                    facility_occupants: BTreeSet::new(),
                    cleaning_cycle: 0,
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
            let colony = scenario.day_cycle.as_ref().map(|dc| {
                let schedule = w
                    .initial_schedule
                    .clone()
                    .unwrap_or_else(|| vec![TimeAssignment::Work; 24]);
                let shift_label = w
                    .shift_label_zh
                    .clone()
                    .unwrap_or_else(|| "白班".to_string());
                WorkerColonyState::new_with_tuning(
                    dc.ms_per_game_hour,
                    schedule,
                    shift_label,
                    dc.start_hour,
                    &scenario.needs_tuning,
                )
            });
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
                    colony,
                },
            );
        }

        let map_override = if scenario.day_cycle.is_some() {
            let mut m = scenario.map.clone();
            rooms::recompute_enclosed_rooms(
                &mut m,
                &stations,
                &BTreeMap::new(),
                &scenario.room_tuning,
            );
            Some(m)
        } else {
            None
        };

        let initial_standing_policies = scenario.standing_policies.clone();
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
            map_override,
            next_custom_station_num: 0,
            custom_room_names: BTreeMap::new(),
            god_mode: false,
            god_mode_tainted: false,
            standing_policies: initial_standing_policies,
            pending_deliveries: BTreeMap::new(),
            work_selection_mode: scenario.work_selection_mode,
            worker_work_modes: scenario.worker_work_modes.clone(),
            work_queues: BTreeMap::new(),
            autonomy_cursor: None,
            return_to_work_until: BTreeMap::new(),
            pending_job_interruptions: BTreeMap::new(),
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

        for (index, inc) in world
            .scenario
            .scheduled_incidents
            .clone()
            .iter()
            .enumerate()
        {
            world.push_event(
                inc.at_ms(),
                EventPhase::WorldChange,
                EventPayload::ScheduledIncident { index },
            );
        }

        if let Some(dc) = world.scenario.day_cycle.clone() {
            let first_tick = dc
                .ms_per_game_hour
                .min(world.scenario.decision_tuning.reconsider_ms);
            world.push_event(
                SimTime(first_tick),
                EventPhase::WorldChange,
                EventPayload::CalendarTick,
            );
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

        let _ = snapshot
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

        let active_map = snapshot
            .state
            .map_override
            .as_ref()
            .unwrap_or(&snapshot.scenario.map);
        let footprints: Vec<GridPos> = snapshot
            .state
            .stations
            .values()
            .flat_map(|s| s.footprint.iter().copied())
            .collect();
        let grid = GridMap::build(active_map, &footprints).map_err(|e| {
            SnapshotError::new(format!("invalid map_override/stations in snapshot: {e}"))
        })?;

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
            map_override: snapshot.state.map_override,
            next_custom_station_num: snapshot.state.next_custom_station_num,
            custom_room_names: snapshot.state.custom_room_names,
            god_mode: snapshot.state.god_mode,
            god_mode_tainted: snapshot.state.god_mode_tainted,
            standing_policies: snapshot.state.standing_policies,
            pending_deliveries: snapshot.state.pending_deliveries,
            work_selection_mode: snapshot.state.work_selection_mode,
            worker_work_modes: snapshot.state.worker_work_modes,
            work_queues: snapshot.state.work_queues,
            autonomy_cursor: snapshot.state.autonomy_cursor,
            return_to_work_until: snapshot.state.return_to_work_until,
            pending_job_interruptions: snapshot.state.pending_job_interruptions,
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

    pub fn god_mode(&self) -> bool {
        self.god_mode
    }

    pub fn scorecard(&self) -> AgentScorecard {
        let mut completed = 0usize;
        let mut durations = Vec::new();
        for o in self.orders.values() {
            if let OrderStatus::Completed { completed_at_ms } = o.status {
                completed += 1;
                durations.push(completed_at_ms.saturating_sub(o.created_at_ms));
            }
        }
        let total = self.orders.len();
        let in_prog = total.saturating_sub(completed);
        let raw_reasons = evaluate_waiting_reasons(
            &self.scenario,
            self.now_ms,
            &self.orders,
            &self.samples,
            &self.stations,
            &self.materials,
            &self.workers,
            &self.tools,
            &self.reservations,
            &self.waiting_since,
        );
        let blocked_subjects: BTreeSet<String> = raw_reasons.into_iter().map(|(s, _)| s).collect();
        let blocked = self
            .orders
            .values()
            .filter(|o| {
                matches!(o.status, OrderStatus::Active)
                    && blocked_subjects.contains(&o.id.to_string())
            })
            .count();
        let mean_completed_cycle_ms = if durations.is_empty() {
            None
        } else {
            Some(durations.iter().sum::<u64>() / (durations.len() as u64))
        };
        let total_worker_slack_count = self
            .workers
            .values()
            .filter_map(|w| w.colony.as_ref().map(|c| c.slack_count))
            .sum();
        let pending_dirty_stations = self
            .stations
            .values()
            .filter(|s| {
                s.kind.is_processing() && !matches!(s.cleanliness, StationCleanliness::Clean)
            })
            .count();

        AgentScorecard {
            now_ms: self.now_ms,
            completed_orders: completed,
            total_orders: total,
            in_progress_orders: in_prog,
            blocked_orders: blocked,
            mean_completed_cycle_ms,
            total_worker_slack_count,
            pending_dirty_stations,
            god_mode_tainted: self.god_mode_tainted,
        }
    }

    pub fn legal_actions(&self, authority: AuthorityLevel) -> LegalActionSpace {
        let mut entity_affordances: BTreeMap<String, Vec<ActionAffordance>> = BTreeMap::new();
        let dir_allowed = authority == AuthorityLevel::DirectorGodMode;
        let dir_reason = || {
            (
                "DIRECTOR_MODE_REQUIRED".to_string(),
                "仅导演/上帝模式下可用".to_string(),
            )
        };

        for st in self.stations.values() {
            let mut list = Vec::new();
            if st.kind.is_processing() {
                let can_enable_standby = st.availability == StationAvailability::Standby;
                list.push(ActionAffordance {
                    action_key: "enable_standby".to_string(),
                    domain: CommandDomain::Policy,
                    allowed: can_enable_standby,
                    reason_code: if can_enable_standby {
                        "OK".to_string()
                    } else {
                        "NOT_STANDBY".to_string()
                    },
                    reason_zh: if can_enable_standby {
                        "可启用该备用设备".to_string()
                    } else {
                        "仅备用停机设备可执行启用".to_string()
                    },
                });
                let can_pause = st.availability == StationAvailability::Active;
                list.push(ActionAffordance {
                    action_key: "set_draining".to_string(),
                    domain: CommandDomain::Policy,
                    allowed: can_pause,
                    reason_code: if can_pause {
                        "OK".to_string()
                    } else {
                        "NOT_ACTIVE".to_string()
                    },
                    reason_zh: if can_pause {
                        "可设为停接新单 (Draining)".to_string()
                    } else {
                        "设备当前未处于运行启用态".to_string()
                    },
                });
                let can_resume = st.availability == StationAvailability::Draining;
                list.push(ActionAffordance {
                    action_key: "set_active".to_string(),
                    domain: CommandDomain::Policy,
                    allowed: can_resume,
                    reason_code: if can_resume {
                        "OK".to_string()
                    } else {
                        "NOT_DRAINING".to_string()
                    },
                    reason_zh: if can_resume {
                        "可恢复接单运行".to_string()
                    } else {
                        "仅停接新单态可恢复运行".to_string()
                    },
                });

                if st.fault.is_some() {
                    let (rc, rz) = if dir_allowed {
                        ("OK".to_string(), "导演模式：立即秒修故障".to_string())
                    } else {
                        dir_reason()
                    };
                    list.push(ActionAffordance {
                        action_key: "director_repair".to_string(),
                        domain: CommandDomain::Director,
                        allowed: dir_allowed,
                        reason_code: rc,
                        reason_zh: rz,
                    });
                } else {
                    let (rc, rz) = if dir_allowed {
                        ("OK".to_string(), "导演模式：注入测试故障".to_string())
                    } else {
                        dir_reason()
                    };
                    list.push(ActionAffordance {
                        action_key: "director_inject_fault".to_string(),
                        domain: CommandDomain::Director,
                        allowed: dir_allowed,
                        reason_code: rc,
                        reason_zh: rz,
                    });
                }
            }

            if !matches!(
                st.kind,
                StationKind::Storage
                    | StationKind::Archive
                    | StationKind::ToolDock
                    | StationKind::CampusGate
                    | StationKind::Timeclock
            ) || self.stations.values().filter(|s| s.kind == st.kind).count() > 1
            {
                let in_use = !matches!(st.slot, ProcessSlot::Empty)
                    || !matches!(st.cleanliness, StationCleanliness::Clean)
                    || !st.stored_samples.is_empty()
                    || !st.archived_samples.is_empty()
                    || !st.facility_occupants.is_empty()
                    || self
                        .reservations
                        .facility_tokens
                        .get(&st.id)
                        .is_some_and(|tokens| !tokens.is_empty())
                    || self.reservations.station_tokens.contains_key(&st.id);
                let (allowed, rc, rz) = if !dir_allowed {
                    let (c, z) = dir_reason();
                    (false, c, z)
                } else if in_use {
                    (
                        false,
                        "STATION_IN_USE".to_string(),
                        "设备正占用或待洁，无法直接拆除".to_string(),
                    )
                } else {
                    (true, "OK".to_string(), "导演模式：拆除设备".to_string())
                };
                list.push(ActionAffordance {
                    action_key: "director_demolish".to_string(),
                    domain: CommandDomain::Director,
                    allowed,
                    reason_code: rc,
                    reason_zh: rz,
                });
            }

            entity_affordances.insert(st.id.to_string(), list);
        }

        for w in self.workers.values() {
            let mut list = Vec::new();
            list.push(ActionAffordance {
                action_key: if w.active {
                    "pause_worker".to_string()
                } else {
                    "resume_worker".to_string()
                },
                domain: CommandDomain::Policy,
                allowed: true,
                reason_code: "OK".to_string(),
                reason_zh: if w.active {
                    "可暂停领用新任务".to_string()
                } else {
                    "可恢复接单".to_string()
                },
            });
            let is_slacking = w
                .assignment_id
                .and_then(|aid| self.assignments.get(&aid))
                .is_some_and(|a| {
                    matches!(a.kind, WorkRequestKind::Personal { activity, .. } if activity.is_slack())
                });
            list.push(ActionAffordance {
                action_key: "request_worker_return".to_string(),
                domain: CommandDomain::Policy,
                allowed: is_slacking,
                reason_code: if is_slacking {
                    "OK".to_string()
                } else {
                    "NOT_SLACKING".to_string()
                },
                reason_zh: if is_slacking {
                    "请求结束摸鱼，紧急需求与排班仍优先".to_string()
                } else {
                    "仅摸鱼状态研究员可请求返岗".to_string()
                },
            });
            list.push(ActionAffordance {
                action_key: "set_worker_work_mode".to_string(),
                domain: CommandDomain::Policy,
                allowed: true,
                reason_code: "OK".to_string(),
                reason_zh: "调整此人员接活方式，已领取任务继续完成".to_string(),
            });
            let has_work_category = w.preferences.values().any(|rank| *rank > 0);
            list.push(ActionAffordance {
                action_key: "assign_task".to_string(),
                domain: CommandDomain::Policy,
                allowed: has_work_category,
                reason_code: if has_work_category {
                    "OK"
                } else {
                    "WORK_CATEGORY_DISABLED"
                }
                .to_string(),
                reason_zh: if has_work_category {
                    "为人员指定下一项工作，条件满足后领取"
                } else {
                    "请先为此人员启用至少一种工作类别"
                }
                .to_string(),
            });
            let queue_len = self.work_queues.get(&w.id).map_or(0, Vec::len);
            list.push(ActionAffordance {
                action_key: "enqueue_task".into(),
                domain: CommandDomain::Policy,
                allowed: has_work_category && queue_len < crate::dispatch::MAX_QUEUED_JOBS,
                reason_code: if !has_work_category {
                    "WORK_CATEGORY_DISABLED"
                } else if queue_len >= crate::dispatch::MAX_QUEUED_JOBS {
                    "QUEUE_FULL"
                } else {
                    "OK"
                }
                .into(),
                reason_zh: "把工作加入待办队列，接手前复核条件".into(),
            });
            let has_job = w.assignment_id.is_some();
            list.push(ActionAffordance {
                action_key: "interrupt_worker_job".into(),
                domain: CommandDomain::Policy,
                allowed: has_job,
                reason_code: if !has_job {
                    "NO_CURRENT_JOB"
                } else if self.job_is_safely_interruptible(&w.id) {
                    "OK"
                } else {
                    "DEFERRED"
                }
                .into(),
                reason_zh: if self.job_is_safely_interruptible(&w.id) {
                    "可在当前安全边界结束任务"
                } else {
                    "可登记中止请求；先完成样品、耗材、工具或考勤的安全承诺"
                }
                .into(),
            });
            let has_directive = self.work_queues.contains_key(&w.id);
            list.push(ActionAffordance {
                action_key: "clear_worker_directive".to_string(),
                domain: CommandDomain::Policy,
                allowed: has_directive,
                reason_code: if has_directive {
                    "OK"
                } else {
                    "NO_PENDING_DIRECTIVE"
                }
                .to_string(),
                reason_zh: "撤销尚未领取的工作指令".to_string(),
            });
            let idle_clean = w.assignment_id.is_none()
                && w.carried_sample.is_none()
                && w.carried_tool.is_none()
                && self.workers.len() > 1;
            let (rem_ok, rem_rc, rem_rz) = if !dir_allowed {
                let (c, z) = dir_reason();
                (false, c, z)
            } else if !idle_clean {
                (
                    false,
                    "WORKER_BUSY_OR_LAST".to_string(),
                    "仅空闲且非最后一名员工可在导演模式移除".to_string(),
                )
            } else {
                (true, "OK".to_string(), "导演模式：移除该研究员".to_string())
            };
            list.push(ActionAffordance {
                action_key: "director_remove_worker".to_string(),
                domain: CommandDomain::Director,
                allowed: rem_ok,
                reason_code: rem_rc,
                reason_zh: rem_rz,
            });
            entity_affordances.insert(w.id.to_string(), list);
        }

        for o in self.orders.values() {
            let active = matches!(o.status, OrderStatus::Active);
            let mut list = vec![ActionAffordance {
                action_key: "set_priority".to_string(),
                domain: CommandDomain::Policy,
                allowed: active,
                reason_code: if active {
                    "OK".to_string()
                } else {
                    "ORDER_COMPLETED".to_string()
                },
                reason_zh: if active {
                    "可调整等待中委托优先级".to_string()
                } else {
                    "已完成委托不可再改优".to_string()
                },
            }];
            list.push(ActionAffordance {
                action_key: "cancel_order".to_string(),
                domain: CommandDomain::Policy,
                allowed: false,
                reason_code: "CANCEL_UNSUPPORTED".to_string(),
                reason_zh: "流程规则不允许中途销毁已收样工单".to_string(),
            });
            entity_affordances.insert(o.id.to_string(), list);
        }

        let global_actions = vec![
            ActionAffordance {
                action_key: "set_work_selection_mode".to_string(),
                domain: CommandDomain::Policy,
                allowed: true,
                reason_code: "OK".to_string(),
                reason_zh: "选择集中派工、自主接活或等待指派".to_string(),
            },
            ActionAffordance {
                action_key: "add_order".to_string(),
                domain: CommandDomain::Policy,
                allowed: !self.scenario.recipes.is_empty(),
                reason_code: "OK".to_string(),
                reason_zh: "接收新原始样品并创建委托".to_string(),
            },
            ActionAffordance {
                action_key: "restock_material".to_string(),
                domain: CommandDomain::Policy,
                allowed: !self.materials.is_empty(),
                reason_code: "OK".to_string(),
                reason_zh: "向库房请购补料".to_string(),
            },
            ActionAffordance {
                action_key: "set_standing_policies".to_string(),
                domain: CommandDomain::Policy,
                allowed: true,
                reason_code: "OK".to_string(),
                reason_zh: "配置常驻自动化策略规则".to_string(),
            },
            ActionAffordance {
                action_key: "spawn_worker".to_string(),
                domain: CommandDomain::Director,
                allowed: dir_allowed,
                reason_code: if dir_allowed {
                    "OK".to_string()
                } else {
                    "DIRECTOR_MODE_REQUIRED".to_string()
                },
                reason_zh: if dir_allowed {
                    "导演模式：现场调入新研究员".to_string()
                } else {
                    "仅导演/上帝模式下可用".to_string()
                },
            },
        ];

        LegalActionSpace {
            authority,
            god_mode_active: self.god_mode,
            god_mode_tainted: self.god_mode_tainted,
            entity_affordances,
            available_recipe_ids: self.scenario.recipes.iter().map(|r| r.id.clone()).collect(),
            available_material_ids: self.materials.keys().cloned().collect(),
            global_actions,
        }
    }

    pub fn export_as_scenario(&self, scenario_id: String, name_zh: String) -> Scenario {
        let mut sc = self.scenario.clone();
        sc.scenario_id = scenario_id;
        sc.name_zh = name_zh;
        sc.map = self.active_map().clone();
        sc.stations = self
            .stations
            .values()
            .map(|st| StationDef {
                id: st.id.clone(),
                name_zh: st.name_zh.clone(),
                kind: st.kind,
                footprint: st.footprint.clone(),
                entry_pos: st.entry_pos,
                initial_availability: st.availability,
                clean_ms: st.clean_ms,
                archive_capacity: st.archive_capacity,
                facility_capacity: st.facility_capacity,
            })
            .collect();
        sc.tools = self
            .tools
            .values()
            .map(|t| crate::scenario::ToolDef {
                id: t.id.clone(),
                name_zh: t.name_zh.clone(),
                dock_station_id: t.dock_station_id.clone(),
                initially_accepting: t.accepting_reservations,
            })
            .collect();
        sc.workers = self
            .workers
            .values()
            .map(|w| WorkerDef {
                id: w.id.clone(),
                name_zh: w.name_zh.clone(),
                start_pos: w.pos,
                walk_ms_per_tile: w.walk_ms_per_tile,
                initially_active: w.active,
                preferences: w.preferences.clone(),
                initial_schedule: w.colony.as_ref().map(|c| c.schedule.clone()),
                shift_label_zh: w.colony.as_ref().map(|c| c.shift_label_zh.clone()),
            })
            .collect();
        sc.materials = self
            .materials
            .values()
            .map(|m| crate::scenario::MaterialInitDef {
                id: m.material_id.clone(),
                name_zh: m.name_zh.clone(),
                unit_zh: m.unit_zh.clone(),
                initial_stock: m.reservable().max(1),
            })
            .collect();
        sc.work_selection_mode = self.work_selection_mode;
        sc.worker_work_modes = self.worker_work_modes.clone();
        sc.standing_policies = self.standing_policies.clone();
        sc
    }

    pub fn apply_command_now(&mut self, command: Command) -> Result<CommandOutcome, SimError> {
        self.apply_command_internal(command, None)
    }

    pub fn apply_command_checked(
        &mut self,
        command: Command,
        authority: AuthorityLevel,
    ) -> Result<CommandOutcome, SimError> {
        self.apply_command_internal(command, Some(authority))
    }

    fn apply_command_internal(
        &mut self,
        command: Command,
        authority_opt: Option<AuthorityLevel>,
    ) -> Result<CommandOutcome, SimError> {
        self.flush_all_colony_needs(self.now_ms);
        let seq = self.next_command_sequence;
        self.next_command_sequence += 1;
        let now = self.now_ms;
        let source_ref = format!("cmd-{seq}");

        if let Some(authority) = authority_opt
            && authority == AuthorityLevel::AgentPolicy
            && command.domain() != CommandDomain::Policy
        {
            let msg = "当前为纯运营/智能体权限，无法执行导演/上帝模式越权操作".to_string();
            let reason_code = "DIRECTOR_MODE_REQUIRED".to_string();
            self.command_records.push(CommandLogRecord {
                command_sequence: seq,
                sim_time_ms: now,
                boundary: "after_settle".to_string(),
                command,
                accepted: false,
                reason_code: reason_code.clone(),
                authority: authority_opt,
            });
            self.push_audit(
                AuditEventKind::CommandRejected,
                "agent",
                vec![],
                &source_ref,
                msg.clone(),
            );
            return Ok(CommandOutcome {
                command_sequence: seq,
                sim_time_ms: now,
                boundary: "after_settle".to_string(),
                accepted: false,
                reason_code,
                message_zh: msg,
            });
        }

        let cmd_domain = command.domain();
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
                    if let Some(lead_ms) = self.scenario.procurement_lead_time_ms.filter(|&d| d > 0)
                    {
                        *self
                            .pending_deliveries
                            .entry(material_id.clone())
                            .or_insert(0) += 1;
                        let deliveries = now
                            .checked_add_ms(lead_ms)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                        let name_zh = ledger.name_zh.clone();
                        let unit_zh = ledger.unit_zh.clone();
                        self.push_event(
                            deliveries,
                            EventPhase::WorldChange,
                            EventPayload::MaterialDelivered {
                                material_id: material_id.clone(),
                                quantity,
                                is_policy_auto: false,
                            },
                        );
                        self.push_audit(
                            AuditEventKind::MaterialRestocked,
                            "player",
                            vec![material_id.to_string()],
                            &source_ref,
                            format!(
                                "请购 {name_zh} +{quantity}（预计 {}s 到货）",
                                lead_ms / 1000
                            ),
                        );
                        (
                            true,
                            "OK".to_string(),
                            format!(
                                "已提交 {quantity} {unit_zh} {name_zh} 采购申请，预计 {}s 后到货入库",
                                lead_ms / 1000
                            ),
                            false,
                        )
                    } else {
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
                    }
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
            Command::PaintTiles {
                edits,
                room_label_zh,
            } => self.handle_paint_tiles(&edits, room_label_zh, &source_ref)?,
            Command::PlaceStation {
                station_id,
                name_zh,
                station_kind,
                top_left,
                orientation,
            } => self.handle_place_station(
                station_id,
                name_zh,
                station_kind,
                top_left,
                orientation,
                &source_ref,
            )?,
            Command::DemolishStation { station_id } => {
                self.handle_demolish_station(&station_id, &source_ref)?
            }
            Command::SetWorkerSchedule {
                worker_id,
                hours,
                assignment,
            } => self.handle_set_worker_schedule(&worker_id, &hours, assignment, &source_ref)?,
            Command::SetWorkSelectionMode { mode } => {
                self.handle_set_work_selection_mode(mode, &source_ref)
            }
            Command::SetWorkerWorkMode { worker_id, mode } => {
                self.handle_set_worker_work_mode(&worker_id, mode, &source_ref)
            }
            Command::AssignTask {
                worker_id,
                task_id,
                target_station_id,
            } => self.handle_assign_task(&worker_id, task_id, target_station_id, &source_ref),
            Command::EnqueueTask {
                worker_id,
                task_id,
                target_station_id,
            } => self.handle_queue_task(&worker_id, task_id, target_station_id, true, &source_ref),
            Command::InterruptWorkerJob { worker_id } => {
                self.handle_interrupt_worker(&worker_id, &source_ref)?
            }
            Command::ClearWorkerDirective { worker_id } => {
                self.handle_clear_worker_directive(&worker_id, &source_ref)
            }
            Command::RequestWorkerReturn { worker_id } => {
                self.handle_request_worker_return(&worker_id, &source_ref)?
            }
            Command::NudgeWorker { worker_id } => {
                self.handle_request_worker_return(&worker_id, &source_ref)?
            }
            Command::SetStandingPolicies { policies } => {
                self.handle_set_standing_policies(policies, &source_ref)
            }
            Command::SetGodMode { enabled } => {
                self.god_mode = enabled;
                if enabled {
                    self.god_mode_tainted = true;
                }
                self.push_audit(
                    AuditEventKind::GodModeChanged,
                    "player",
                    vec![],
                    &source_ref,
                    if enabled {
                        "已开启导演/上帝模式 (God Mode · 当前局已标记沙盒干预)".to_string()
                    } else {
                        "已退出导演/上帝模式，恢复纯粹主任运营视角".to_string()
                    },
                );
                (
                    true,
                    "OK".to_string(),
                    if enabled {
                        "已开启导演/上帝模式 (God Mode)".to_string()
                    } else {
                        "已关闭导演/上帝模式".to_string()
                    },
                    false,
                )
            }
            Command::SpawnWorker { worker } => self.handle_spawn_worker(worker, &source_ref)?,
            Command::RemoveWorker { worker_id } => {
                self.handle_remove_worker(&worker_id, &source_ref)?
            }
            Command::DirectorGrantMaterial {
                material_id,
                quantity,
            } => {
                if quantity == 0 {
                    (
                        false,
                        "INVALID_QUANTITY".to_string(),
                        "数量必须大于 0".to_string(),
                        false,
                    )
                } else if let Some(ledger) = self.materials.get_mut(&material_id) {
                    ledger
                        .receive(quantity)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let name_zh = ledger.name_zh.clone();
                    self.push_audit(
                        AuditEventKind::MaterialRestocked,
                        "director",
                        vec![material_id.to_string()],
                        &source_ref,
                        format!("[导演空投] 注入 {name_zh} +{quantity}"),
                    );
                    (
                        true,
                        "OK".to_string(),
                        format!("[导演模式] 已直接入库 {name_zh} +{quantity}"),
                        true,
                    )
                } else {
                    (
                        false,
                        "UNKNOWN_MATERIAL".to_string(),
                        format!("未知物料 {material_id}"),
                        false,
                    )
                }
            }
        };

        if accepted {
            self.prune_work_intents(now);
        }

        if accepted
            && authority_opt == Some(AuthorityLevel::DirectorGodMode)
            && cmd_domain == CommandDomain::Director
        {
            self.god_mode_tainted = true;
        }

        self.command_records.push(CommandLogRecord {
            command_sequence: seq,
            sim_time_ms: now,
            boundary: "after_settle".to_string(),
            command,
            accepted,
            reason_code: reason_code.clone(),
            authority: authority_opt,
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

        let active_map = self.active_map();
        let calendar = self.scenario.day_cycle.as_ref().map(|dc| {
            let (day_index, hour_of_day, minute_of_hour, phase_of_day, ambient_light_permille) =
                calendar_at(now, dc);
            CalendarView {
                day_index,
                hour_of_day,
                minute_of_hour,
                phase_of_day: phase_of_day.to_string(),
                ambient_light_permille,
                ms_per_game_hour: dc.ms_per_game_hour,
            }
        });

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
                let room = rooms::room_for_station(active_map, st);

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
                    facility_capacity: st.facility_capacity,
                    facility_occupants: st.facility_occupants.iter().cloned().collect(),
                    room_id: room.map(|r| r.room_id.clone()),
                    work_speed_permille: room.and_then(|r| r.work_speed_permille).unwrap_or(1000),
                }
            })
            .collect();

        let workers = self
            .workers
            .values()
            .map(|w| {
                let asg = w.assignment_id.and_then(|id| self.assignments.get(&id));
                let step_kind = asg.map(|a| a.step().kind_str().to_string());
                let target_station_id = asg.and_then(|a| a.step().target_station_id(&a.kind));
                let is_slacking = asg
                    .map(|a| {
                        matches!(
                            a.kind,
                            WorkRequestKind::Personal { activity, .. } if activity.is_slack()
                        )
                    })
                    .unwrap_or(false);

                let op_id = asg.and_then(|a| match a.step() {
                    AssignmentStep::PerformingManualStage { operation_id }
                    | AssignmentStep::PerformingClean { operation_id }
                    | AssignmentStep::PerformingPersonal { operation_id, .. } => Some(operation_id),
                    _ => None,
                });
                let step_progress_permille = op_id.and_then(|oid| {
                    self.operations.get(&oid).map(|o| {
                        let rem = if o.paused_by_fault {
                            o.remaining_ms
                        } else {
                            o.remaining_ms
                                .saturating_sub(now.saturating_sub(o.segment_started_at_ms))
                        };
                        if o.total_duration_ms == 0 {
                            1000
                        } else {
                            let done = o.total_duration_ms.saturating_sub(rem);
                            ((done * 1000) / o.total_duration_ms).min(1000) as u16
                        }
                    })
                });

                let (needs, attendance, schedule, current_time_assignment, shift_label_zh) =
                    if let (Some(col), Some(dc)) = (&w.colony, &self.scenario.day_cycle) {
                        let col_copy = self
                            .project_worker_needs(&w.id, now)
                            .unwrap_or_else(|| col.clone());
                        let (_, cur_hr, _, _, _) = calendar_at(now, dc);
                        let cur_ta = col_copy.schedule[cur_hr as usize];
                        let [fd, rd, jd, bd] = col_copy.trends(
                            now,
                            dc,
                            self.worker_needs_context(&w.id),
                            &self.scenario.needs_tuning,
                            &self.scenario.activity_tuning,
                        );
                        (
                            Some(WorkerNeedsView {
                                food: col_copy.food(dc.ms_per_game_hour),
                                rest: col_copy.rest(dc.ms_per_game_hour),
                                joy: col_copy.joy(dc.ms_per_game_hour),
                                bladder: col_copy.bladder(dc.ms_per_game_hour),
                                food_delta: fd,
                                rest_delta: rd,
                                joy_delta: jd,
                                bladder_delta: bd,
                                punch_in_count: col_copy.punch_in_count,
                                punch_out_count: col_copy.punch_out_count,
                                slack_count: col_copy.slack_count,
                                personal_break_ms: col_copy.personal_break_ms,
                                overtime_ms: col_copy.overtime_ms,
                            }),
                            Some(col.attendance.as_str().to_string()),
                            Some(col.schedule.clone()),
                            Some(cur_ta),
                            Some(col.shift_label_zh.clone()),
                        )
                    } else {
                        (None, None, None, None, None)
                    };

                WorkerView {
                    id: w.id.clone(),
                    name_zh: w.name_zh.clone(),
                    pos: w.pos,
                    motion: w.motion.clone(),
                    active: w.active,
                    preferences: w.preferences.clone(),
                    assignment_id: w.assignment_id,
                    assignment_kind: asg.map(|a| a.kind.clone()),
                    step_zh: asg.map(|a| step_label_zh(&a.step()).to_string()),
                    carried_sample: w.carried_sample,
                    carried_materials: asg.map(|a| a.carried_materials.clone()).unwrap_or_default(),
                    carried_tool: w.carried_tool.clone(),
                    metrics: w.metrics_at(&self.assignments, &self.operations, now),
                    step_kind,
                    target_station_id,
                    step_progress_permille,
                    attendance,
                    is_slacking,
                    needs,
                    schedule,
                    current_time_assignment,
                    shift_label_zh,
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
                    ReservationTarget::FacilitySlot { station_id } => {
                        ("facility_slot".into(), station_id.to_string(), 1)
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
        }) && self
            .assignments
            .values()
            .all(|job| matches!(job.kind, WorkRequestKind::Personal { .. }))
            && self
                .operations
                .values()
                .all(|op| op.kind == OperationKind::Personal)
            && self
                .tools
                .values()
                .all(|tool| matches!(tool.state, SharedToolState::Docked { .. }))
            && self.materials.values().all(|m| m.issued_unconsumed == 0)
            && self
                .workers
                .values()
                .all(|worker| worker.carried_sample.is_none() && worker.carried_tool.is_none());
        let lab_settled_and_clean = all_orders_completed && all_clean_and_idle;

        let next_effective_event_ms = self.peek_next_effective_event_time();
        let avg_completed_order_duration_ms = if completed_durations.is_empty() {
            None
        } else {
            let sum: u64 = completed_durations.iter().copied().sum();
            Some(sum / (completed_durations.len() as u64))
        };

        let recent_start = self.audit_log.len().saturating_sub(MAX_RECENT_AUDIT_EVENTS);

        let scorecard = self.scorecard();
        let affordances = self.legal_actions(if self.god_mode {
            AuthorityLevel::DirectorGodMode
        } else {
            AuthorityLevel::AgentPolicy
        });

        WorldView {
            scenario_id: self.scenario.scenario_id.clone(),
            scenario_name_zh: self.scenario.name_zh.clone(),
            scenario_hash: self.scenario_hash.clone(),
            state_hash: self.state_hash(),
            now_ms: now,
            map: self.active_map().clone(),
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
            calendar,
            god_mode: self.god_mode,
            god_mode_tainted: self.god_mode_tainted,
            standing_policies: self.standing_policies.clone(),
            pending_deliveries: self.pending_deliveries.clone(),
            work_selection_mode: self.work_selection_mode,
            worker_work_modes: self.worker_work_modes.clone(),
            tasks: self.discover_tasks(),
            work_directives: self
                .work_queues
                .iter()
                .filter_map(|(id, q)| q.first().map(|d| (id.clone(), d.clone())))
                .collect(),
            work_queues: self.work_queues.clone(),
            return_to_work_until: self.return_to_work_until.clone(),
            pending_job_interruptions: self.pending_job_interruptions.clone(),
            worker_decisions: self
                .workers
                .keys()
                .map(|id| (id.clone(), self.explain_worker_decision(id)))
                .collect(),
            scorecard,
            affordances,
        }
    }

    pub fn validate_invariants(&self) -> Result<(), SimError> {
        self.validate_operation_events()?;
        self.validate_job_runtime()?;
        self.validate_worker_needs()?;
        self.validate_navigation()?;
        let err = |m: String| SimError::InvariantViolation { message: m };

        self.validate_work_intents()?;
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
            if w.colony
                .as_ref()
                .is_some_and(|c| c.attendance == AttendanceState::OffSite)
            {
                if w.carried_sample.is_some() {
                    return Err(err(format!(
                        "worker {} went OffSite while carrying sample",
                        w.id
                    )));
                }
                if w.carried_tool.is_some() {
                    return Err(err(format!(
                        "worker {} went OffSite while carrying tool",
                        w.id
                    )));
                }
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
        if log.engine_semantics_version != ENGINE_SEMANTICS_VERSION {
            return Err(SimError::ReplayMismatch {
                message: format!(
                    "unsupported engine semantics {:?}; expected {}. Recreate the run with this engine; old logs are not silently reinterpreted",
                    log.engine_semantics_version, ENGINE_SEMANTICS_VERSION
                ),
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
            let outcome = match rec.authority {
                Some(auth) => self.apply_command_checked(rec.command.clone(), auth)?,
                None => self.apply_command_now(rec.command.clone())?,
            };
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
            map_override: self.map_override.clone(),
            next_custom_station_num: self.next_custom_station_num,
            custom_room_names: self.custom_room_names.clone(),
            god_mode: self.god_mode,
            god_mode_tainted: self.god_mode_tainted,
            standing_policies: self.standing_policies.clone(),
            pending_deliveries: self.pending_deliveries.clone(),
            work_selection_mode: self.work_selection_mode,
            worker_work_modes: self.worker_work_modes.clone(),
            work_queues: self.work_queues.clone(),
            autonomy_cursor: self.autonomy_cursor.clone(),
            return_to_work_until: self.return_to_work_until.clone(),
            pending_job_interruptions: self.pending_job_interruptions.clone(),
        }
    }

    fn active_map(&self) -> &MapDef {
        self.map_override.as_ref().unwrap_or(&self.scenario.map)
    }

    fn refresh_rooms_if_active(&mut self) {
        if let Some(mut m) = self.map_override.take() {
            let mut parsed = BTreeMap::new();
            for (k, v) in &self.custom_room_names {
                if let Some((xs, ys)) = k.split_once(',')
                    && let (Ok(x), Ok(y)) = (xs.parse::<u16>(), ys.parse::<u16>())
                {
                    parsed.insert(GridPos::new(x, y), v.clone());
                }
            }
            rooms::recompute_enclosed_rooms(
                &mut m,
                &self.stations,
                &parsed,
                &self.scenario.room_tuning,
            );
            self.map_override = Some(m);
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
                motion_generation,
                toil_index,
                path_index,
            } => self.worker_step_event_is_current(
                worker_id,
                *assignment_id,
                *motion_generation,
                *toil_index,
                *path_index,
                ev.time_ms,
            ),
            EventPayload::OperationCompleted {
                operation_id,
                generation,
            } => self.operation_event_is_current(*operation_id, *generation, ev.time_ms),
            EventPayload::StationAutoRepaired {
                station_id,
                repair_generation,
            } => self
                .stations
                .get(station_id)
                .and_then(|s| s.fault.as_ref())
                .map(|f| f.repair_generation == *repair_generation)
                .unwrap_or(false),
            EventPayload::MaterialDelivered { .. } => true,
            EventPayload::ScheduledIncident { index } => {
                *index < self.scenario.scheduled_incidents.len()
            }
            EventPayload::ReturnToWorkExpired {
                worker_id,
                until_ms,
            } => {
                ev.time_ms == *until_ms
                    && self.return_to_work_until.get(worker_id) == Some(until_ms)
            }
            EventPayload::CalendarTick => self.scenario.day_cycle.is_some(),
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
        self.flush_all_colony_needs(now);
        let source_ref = format!("evt-{}", ev.event_sequence);
        match ev.payload {
            EventPayload::WorkerStepArrived {
                worker_id,
                assignment_id,
                motion_generation,
                toil_index,
                path_index,
            } => {
                self.handle_worker_step_arrived(
                    &worker_id,
                    assignment_id,
                    motion_generation,
                    toil_index,
                    path_index,
                    now,
                )?;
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
            EventPayload::MaterialDelivered {
                material_id,
                quantity,
                is_policy_auto,
            } => {
                if let Some(cnt) = self.pending_deliveries.get_mut(&material_id)
                    && *cnt > 0
                {
                    *cnt -= 1;
                    if *cnt == 0 {
                        self.pending_deliveries.remove(&material_id);
                    }
                }
                if let Some(ledger) = self.materials.get_mut(&material_id) {
                    ledger
                        .receive(quantity)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let name_zh = ledger.name_zh.clone();
                    let reservable = ledger.reservable();
                    self.push_audit(
                        if is_policy_auto {
                            AuditEventKind::PolicyAutoAction
                        } else {
                            AuditEventKind::MaterialRestocked
                        },
                        if is_policy_auto { "policy" } else { "supply" },
                        vec![material_id.to_string()],
                        &source_ref,
                        format!("采购到货：{name_zh} +{quantity}（可预约 {reservable}）"),
                    );
                    self.schedule_dispatch(now);
                }
            }
            EventPayload::ScheduledIncident { index } => {
                self.handle_scheduled_incident(index, now, &source_ref)?;
            }
            EventPayload::ReturnToWorkExpired {
                worker_id,
                until_ms,
            } => {
                if now == until_ms && self.return_to_work_until.get(&worker_id) == Some(&until_ms) {
                    self.return_to_work_until.remove(&worker_id);
                    self.schedule_dispatch(now);
                }
            }
            EventPayload::CalendarTick => {
                self.handle_calendar_tick(now)?;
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
            .filter(|a| match &a.step() {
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

    fn handle_calendar_tick(&mut self, now: SimTime) -> Result<(), SimError> {
        let Some(dc) = self.scenario.day_cycle.clone() else {
            return Ok(());
        };
        self.flush_all_colony_needs(now);
        self.refresh_rooms_if_active();
        self.schedule_dispatch(now);

        self.ensure_next_calendar_tick(now, dc.ms_per_game_hour)?;
        Ok(())
    }

    fn ensure_next_calendar_tick(
        &mut self,
        now: SimTime,
        ms_per_game_hour: u64,
    ) -> Result<(), SimError> {
        let step = ms_per_game_hour.min(self.scenario.decision_tuning.reconsider_ms);
        let Some(next) = (now.0 / step + 1)
            .checked_mul(step)
            .filter(|n| *n <= crate::time::MAX_SAFE_SIM_TIME_MS)
        else {
            return Ok(());
        };
        let next_tick = SimTime(next);
        let already_pending = self
            .event_queue
            .to_sorted_vec()
            .iter()
            .any(|ev| matches!(ev.payload, EventPayload::CalendarTick) && ev.time_ms >= now);
        if !already_pending {
            self.push_event(
                next_tick,
                EventPhase::WorldChange,
                EventPayload::CalendarTick,
            );
        }
        Ok(())
    }

    fn parsed_custom_room_names(&self) -> BTreeMap<GridPos, String> {
        let mut parsed = BTreeMap::new();
        for (k, v) in &self.custom_room_names {
            if let Some((xs, ys)) = k.split_once(',')
                && let (Ok(x), Ok(y)) = (xs.parse::<u16>(), ys.parse::<u16>())
            {
                parsed.insert(GridPos::new(x, y), v.clone());
            }
        }
        parsed
    }

    fn handle_paint_tiles(
        &mut self,
        edits: &[TileEdit],
        room_label_zh: Option<String>,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        if edits.is_empty() {
            return Ok((
                false,
                "EMPTY_TILE_EDITS".to_string(),
                "未指定任何需要改造的网格".to_string(),
                false,
            ));
        }

        let mut candidate_map = self.active_map().clone();
        let w_u16 = candidate_map.width;
        let h_u16 = candidate_map.height;

        for ed in edits {
            if ed.pos.x >= w_u16 || ed.pos.y >= h_u16 {
                return Ok((
                    false,
                    "OUT_OF_BOUNDS".to_string(),
                    format!("坐标 ({}, {}) 超出地图范围", ed.pos.x, ed.pos.y),
                    false,
                ));
            }
            if self
                .stations
                .values()
                .any(|s| s.footprint.contains(&ed.pos))
            {
                return Ok((
                    false,
                    "OCCUPIED_BY_STATION".to_string(),
                    format!(
                        "({}, {}) 上已有设备占地，请先拆除或避开该区域",
                        ed.pos.x, ed.pos.y
                    ),
                    false,
                ));
            }
            if ed.tile == TileKind::Wall
                && self
                    .workers
                    .values()
                    .any(|w| w.pos == ed.pos || w.motion.as_ref().is_some_and(|m| m.to == ed.pos))
            {
                return Ok((
                    false,
                    "OCCUPIED_BY_WORKER".to_string(),
                    format!(
                        "({}, {}) 正有人员停留或进入，无法直接砌墙",
                        ed.pos.x, ed.pos.y
                    ),
                    false,
                ));
            }
            let idx = (ed.pos.y as usize) * (w_u16 as usize) + (ed.pos.x as usize);
            candidate_map.tiles[idx] = ed.tile;
        }

        let (candidate_grid, reroutes) =
            match self.verify_and_reroute_grid(&candidate_map, &self.stations) {
                Ok(v) => v,
                Err((code, msg)) => return Ok((false, code, msg, false)),
            };

        if let Some(lbl) = room_label_zh.filter(|s| !s.trim().is_empty()) {
            for ed in edits {
                if ed.tile == TileKind::Floor {
                    self.custom_room_names
                        .insert(format!("{},{}", ed.pos.x, ed.pos.y), lbl.clone());
                }
            }
        }

        let parsed_names = self.parsed_custom_room_names();
        rooms::recompute_enclosed_rooms(
            &mut candidate_map,
            &self.stations,
            &parsed_names,
            &self.scenario.room_tuning,
        );
        self.grid = candidate_grid;
        self.map_override = Some(candidate_map);
        self.apply_rerouted_motions(reroutes);

        let edit_count = edits.len();
        self.push_audit(
            AuditEventKind::MapEdited,
            "player",
            vec![],
            source_ref,
            format!("建造规划：修改 {edit_count} 格地图结构并刷新房间分区"),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("已完成 {edit_count} 格基建施工，房间属性已实时重算"),
            true,
        ))
    }

    fn handle_place_station(
        &mut self,
        station_id_opt: Option<String>,
        name_zh_opt: Option<String>,
        kind: StationKind,
        top_left: GridPos,
        orientation: Orientation,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let cur_map = self.active_map().clone();
        let (footprint, entry_pos) = kind.blueprint_geometry(top_left, orientation);

        for &pos in &footprint {
            if pos.x >= cur_map.width || pos.y >= cur_map.height {
                return Ok((
                    false,
                    "OUT_OF_BOUNDS".to_string(),
                    "设备占地超出地图边界".to_string(),
                    false,
                ));
            }
            let idx = (pos.y as usize) * (cur_map.width as usize) + (pos.x as usize);
            let t = cur_map.tiles[idx];
            let floor_ok = if kind == StationKind::CampusGate {
                matches!(t, TileKind::Floor | TileKind::Outdoor)
            } else {
                t == TileKind::Floor
            };
            if !floor_ok {
                return Ok((
                    false,
                    "INVALID_TERRAIN".to_string(),
                    format!("设备占地 ({}, {}) 必须是铺设好的室内地板", pos.x, pos.y),
                    false,
                ));
            }
            if self.stations.values().any(|s| s.footprint.contains(&pos)) {
                return Ok((
                    false,
                    "OVERLAPPING_STATION".to_string(),
                    format!("位置 ({}, {}) 与现有设备重叠", pos.x, pos.y),
                    false,
                ));
            }
            if self
                .workers
                .values()
                .any(|w| w.pos == pos || w.motion.as_ref().is_some_and(|m| m.to == pos))
            {
                return Ok((
                    false,
                    "WORKER_IN_FOOTPRINT".to_string(),
                    format!("({}, {}) 正有人员站立或经过，请稍后再试", pos.x, pos.y),
                    false,
                ));
            }
        }

        if entry_pos.x >= cur_map.width
            || entry_pos.y >= cur_map.height
            || footprint.contains(&entry_pos)
        {
            return Ok((
                false,
                "INVALID_ENTRY_POS".to_string(),
                "设备操作入口格位置无效".to_string(),
                false,
            ));
        }

        let seq_num = self.next_custom_station_num + 1;
        let st_id_str = station_id_opt
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("custom-{seq_num}"));
        let st_id = match StationId::new(st_id_str.clone()) {
            Ok(id) => id,
            Err(e) => return Ok((false, "INVALID_STATION_ID".to_string(), e, false)),
        };
        if self.stations.contains_key(&st_id) {
            return Ok((
                false,
                "DUPLICATE_STATION_ID".to_string(),
                format!("设备编号 {st_id} 已存在"),
                false,
            ));
        }

        let display_name = name_zh_opt
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{} #{seq_num}", kind.label_zh()));

        let new_station = StationState {
            id: st_id.clone(),
            name_zh: display_name.clone(),
            kind,
            footprint,
            entry_pos,
            availability: StationAvailability::Active,
            clean_ms: kind.default_clean_ms(),
            archive_capacity: (kind == StationKind::Archive).then_some(64),
            cleanliness: StationCleanliness::Clean,
            slot: ProcessSlot::Empty,
            fault: None,
            next_repair_generation: 1,
            stored_samples: BTreeSet::new(),
            archived_samples: BTreeSet::new(),
            metrics_base: Default::default(),
            metrics_last_updated_ms: self.now_ms,
            facility_capacity: kind.default_facility_capacity(),
            facility_occupants: BTreeSet::new(),
            cleaning_cycle: 0,
        };

        let mut candidate_stations = self.stations.clone();
        candidate_stations.insert(st_id.clone(), new_station);

        let (candidate_grid, reroutes) =
            match self.verify_and_reroute_grid(&cur_map, &candidate_stations) {
                Ok(v) => v,
                Err((code, msg)) => return Ok((false, code, msg, false)),
            };

        self.next_custom_station_num = seq_num;
        self.stations = candidate_stations;
        self.grid = candidate_grid;
        self.apply_rerouted_motions(reroutes);

        if kind == StationKind::ToolDock {
            let tid = ToolId::new(format!("tool-custom-{seq_num}")).expect("valid tool id");
            self.tools.insert(
                tid.clone(),
                SharedTool {
                    id: tid,
                    name_zh: format!("清洁套件 #{seq_num}"),
                    dock_station_id: st_id.clone(),
                    accepting_reservations: true,
                    state: SharedToolState::Docked {
                        dock_id: st_id.clone(),
                    },
                },
            );
        }

        let mut next_map = cur_map;
        let parsed_names = self.parsed_custom_room_names();
        rooms::recompute_enclosed_rooms(
            &mut next_map,
            &self.stations,
            &parsed_names,
            &self.scenario.room_tuning,
        );
        self.map_override = Some(next_map);

        self.push_audit(
            AuditEventKind::StationBuilt,
            "player",
            vec![st_id.to_string()],
            source_ref,
            format!("建造新设备「{display_name}」({st_id})"),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("已摆放「{display_name}」，即刻投入使用"),
            true,
        ))
    }

    fn handle_demolish_station(
        &mut self,
        station_id: &StationId,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let Some(st) = self.stations.get(station_id).cloned() else {
            return Ok((
                false,
                "UNKNOWN_STATION".to_string(),
                format!("未知设备 {station_id}"),
                false,
            ));
        };
        if !matches!(st.slot, ProcessSlot::Empty)
            || !matches!(st.cleanliness, StationCleanliness::Clean)
            || !st.stored_samples.is_empty()
            || !st.archived_samples.is_empty()
            || !st.facility_occupants.is_empty()
            || self
                .reservations
                .facility_tokens
                .get(&st.id)
                .is_some_and(|tokens| !tokens.is_empty())
            || self.reservations.station_tokens.contains_key(station_id)
        {
            return Ok((
                false,
                "STATION_IN_USE".to_string(),
                format!(
                    "{} 当前有样品、人员占用、待清洁或预占锁，无法拆除",
                    st.name_zh
                ),
                false,
            ));
        }

        let count_same = self.stations.values().filter(|s| s.kind == st.kind).count();
        if matches!(
            st.kind,
            StationKind::Storage
                | StationKind::Archive
                | StationKind::ToolDock
                | StationKind::CampusGate
                | StationKind::Timeclock
        ) && count_same <= 1
        {
            return Ok((
                false,
                "CANNOT_REMOVE_LAST_CORE_FACILITY".to_string(),
                format!("园区必须保留至少一处{}", st.kind.label_zh()),
                false,
            ));
        }
        if st.kind == StationKind::ToolDock
            && self.tools.values().any(|t| {
                t.dock_station_id == *station_id
                    && (!matches!(t.state, SharedToolState::Docked { .. })
                        || self.reservations.tool_tokens.contains_key(&t.id))
            })
        {
            return Ok((
                false,
                "TOOL_CHECKED_OUT".to_string(),
                "该清洁站有工具正借出使用中，归还后才可拆除".to_string(),
                false,
            ));
        }

        let cur_map = self.active_map().clone();
        let mut candidate_stations = self.stations.clone();
        candidate_stations.remove(station_id);
        let (candidate_grid, reroutes) =
            match self.verify_and_reroute_grid(&cur_map, &candidate_stations) {
                Ok(v) => v,
                Err((code, msg)) => return Ok((false, code, msg, false)),
            };

        self.stations = candidate_stations;
        self.tools.retain(|_, t| t.dock_station_id != *station_id);
        self.grid = candidate_grid;
        self.apply_rerouted_motions(reroutes);

        let mut next_map = cur_map;
        let parsed_names = self.parsed_custom_room_names();
        rooms::recompute_enclosed_rooms(
            &mut next_map,
            &self.stations,
            &parsed_names,
            &self.scenario.room_tuning,
        );
        self.map_override = Some(next_map);

        self.push_audit(
            AuditEventKind::StationDemolished,
            "player",
            vec![station_id.to_string()],
            source_ref,
            format!("已拆除设备「{}」({station_id})", st.name_zh),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("已拆除设备「{}」", st.name_zh),
            true,
        ))
    }

    fn handle_set_worker_schedule(
        &mut self,
        worker_id: &WorkerId,
        hours: &[u8],
        assignment: TimeAssignment,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        let Some(w) = self.workers.get_mut(worker_id) else {
            return Ok((
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            ));
        };
        let Some(ref mut col) = w.colony else {
            return Ok((
                false,
                "NO_DAY_CYCLE".to_string(),
                "当前场景未启用跨天排班制度".to_string(),
                false,
            ));
        };
        if hours.is_empty() || hours.iter().any(|&h| h >= 24) {
            return Ok((
                false,
                "INVALID_HOURS".to_string(),
                "排班小时范围必须为 0..=23".to_string(),
                false,
            ));
        }
        for &h in hours {
            if let Some(slot) = col.schedule.get_mut(h as usize) {
                *slot = assignment;
            }
        }
        let wname = w.name_zh.clone();
        self.push_audit(
            AuditEventKind::WorkerScheduleChanged,
            "player",
            vec![worker_id.to_string()],
            source_ref,
            format!(
                "{wname} 的 {} 个时段排班已调整为「{}」",
                hours.len(),
                assignment.label_zh()
            ),
        );
        if let Some(dc) = self.scenario.day_cycle.as_ref().map(|d| d.ms_per_game_hour) {
            self.ensure_next_calendar_tick(self.now_ms, dc)?;
        }
        Ok((
            true,
            "OK".to_string(),
            format!("已更新 {wname} 的排班日程"),
            true,
        ))
    }

    fn handle_set_standing_policies(
        &mut self,
        policies: StandingPolicySet,
        source_ref: &str,
    ) -> (bool, String, String, bool) {
        for r in &policies.auto_restock {
            if !self.materials.contains_key(&r.material_id) {
                return (
                    false,
                    "UNKNOWN_MATERIAL".to_string(),
                    format!("自动请购规则引用了未知物料 {}", r.material_id),
                    false,
                );
            }
        }
        self.standing_policies = policies;
        self.push_audit(
            AuditEventKind::StandingPolicyUpdated,
            "player",
            vec![],
            source_ref,
            "更新实验室常驻运营策略规则".to_string(),
        );
        (
            true,
            "OK".to_string(),
            "已更新实验室常驻运营策略规则".to_string(),
            true,
        )
    }

    fn handle_spawn_worker(
        &mut self,
        worker: WorkerDef,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        if self.workers.contains_key(&worker.id) {
            return Ok((
                false,
                "DUPLICATE_WORKER_ID".to_string(),
                format!("研究员 ID {} 已存在", worker.id),
                false,
            ));
        }
        if worker.walk_ms_per_tile == 0 {
            return Ok((
                false,
                "INVALID_WALK_SPEED".to_string(),
                "移速毫秒必须大于 0".to_string(),
                false,
            ));
        }
        if !self.grid.is_walkable(worker.start_pos) {
            return Ok((
                false,
                "POSITION_BLOCKED".to_string(),
                format!(
                    "({}, {}) 不可通行，无法投放人员",
                    worker.start_pos.x, worker.start_pos.y
                ),
                false,
            ));
        }
        if let Some(storage_id) = self.default_storage_id()
            && self
                .grid
                .find_path(worker.start_pos, self.stations[&storage_id].entry_pos)
                .is_none()
        {
            return Ok((
                false,
                "POSITION_UNREACHABLE".to_string(),
                "该坐标无法到达库房工作区".to_string(),
                false,
            ));
        }

        let colony = self.scenario.day_cycle.as_ref().map(|dc| {
            let schedule = worker
                .initial_schedule
                .clone()
                .filter(|s| s.len() == 24)
                .unwrap_or_else(|| vec![TimeAssignment::Work; 24]);
            let shift_label = worker
                .shift_label_zh
                .clone()
                .unwrap_or_else(|| "增援班次".to_string());
            let mut col = WorkerColonyState::new_with_tuning(
                dc.ms_per_game_hour,
                schedule,
                shift_label,
                calendar_at(self.now_ms, dc).1,
                &self.scenario.needs_tuning,
            );
            col.needs_last_updated_ms = self.now_ms;
            col
        });

        let wid = worker.id.clone();
        let wname = worker.name_zh.clone();
        self.workers.insert(
            wid.clone(),
            WorkerState {
                id: wid.clone(),
                name_zh: wname.clone(),
                pos: worker.start_pos,
                walk_ms_per_tile: worker.walk_ms_per_tile,
                active: worker.initially_active,
                preferences: worker.preferences,
                assignment_id: None,
                motion: None,
                carried_sample: None,
                carried_tool: None,
                metrics_base: Default::default(),
                metrics_last_updated_ms: self.now_ms,
                colony,
            },
        );
        self.push_audit(
            AuditEventKind::WorkerSpawned,
            "director",
            vec![wid.to_string()],
            source_ref,
            format!("[导演模式] 现场增派研究员 {wname} ({wid})"),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("[导演模式] 已现场增派研究员 {wname}"),
            true,
        ))
    }

    fn handle_remove_worker(
        &mut self,
        worker_id: &WorkerId,
        source_ref: &str,
    ) -> Result<(bool, String, String, bool), SimError> {
        if self.workers.len() <= 1 {
            return Ok((
                false,
                "CANNOT_REMOVE_LAST_WORKER".to_string(),
                "至少须保留一名研究员".to_string(),
                false,
            ));
        }
        let Some(w) = self.workers.get(worker_id) else {
            return Ok((
                false,
                "UNKNOWN_WORKER".to_string(),
                format!("未知人员 {worker_id}"),
                false,
            ));
        };
        if w.assignment_id.is_some()
            || w.carried_sample.is_some()
            || w.carried_tool.is_some()
            || self.reservations.worker_tokens.contains_key(worker_id)
        {
            return Ok((
                false,
                "WORKER_BUSY".to_string(),
                format!("{} 当前正执行任务或携带物品，请先停领并等待空闲", w.name_zh),
                false,
            ));
        }
        let removed = self.workers.remove(worker_id).unwrap();
        self.push_audit(
            AuditEventKind::WorkerRemoved,
            "director",
            vec![worker_id.to_string()],
            source_ref,
            format!("[导演模式] 移除研究员 {} ({worker_id})", removed.name_zh),
        );
        Ok((
            true,
            "OK".to_string(),
            format!("[导演模式] 已移除研究员 {}", removed.name_zh),
            true,
        ))
    }

    fn handle_scheduled_incident(
        &mut self,
        index: usize,
        now: SimTime,
        source_ref: &str,
    ) -> Result<(), SimError> {
        let Some(inc) = self.scenario.scheduled_incidents.get(index).cloned() else {
            return Ok(());
        };
        match inc {
            ScheduledIncidentDef::InjectStationFault {
                station_id,
                auto_repair_after_ms,
                reason_zh,
                ..
            } => {
                let (ok, _, msg, _) = self.handle_inject_fault(
                    &station_id,
                    auto_repair_after_ms,
                    Some(reason_zh),
                    source_ref,
                )?;
                if ok {
                    self.push_audit(
                        AuditEventKind::ScheduledIncidentTriggered,
                        "storyteller",
                        vec![station_id.to_string()],
                        source_ref,
                        format!("[预定事件] {msg}"),
                    );
                    self.schedule_dispatch(now);
                }
            }
            ScheduledIncidentDef::ArriveOrder {
                order_code,
                recipe_id,
                priority,
                ..
            } => {
                if let Some(storage_id) = self.default_storage_id()
                    && let Ok((oid, sid)) = self.create_order_with_raw_sample(
                        Some(order_code.clone()),
                        &recipe_id,
                        priority,
                        &storage_id,
                        source_ref,
                    )
                {
                    self.push_audit(
                        AuditEventKind::ScheduledIncidentTriggered,
                        "storyteller",
                        vec![oid.to_string(), sid.to_string()],
                        source_ref,
                        format!("[预定事件] 紧急新委托「{order_code}」到样收货"),
                    );
                    self.schedule_dispatch(now);
                }
            }
            ScheduledIncidentDef::SupplyDelivery {
                material_id,
                quantity,
                ..
            } => {
                if let Some(ledger) = self.materials.get_mut(&material_id) {
                    ledger
                        .receive(quantity)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let name_zh = ledger.name_zh.clone();
                    self.push_audit(
                        AuditEventKind::ScheduledIncidentTriggered,
                        "storyteller",
                        vec![material_id.to_string()],
                        source_ref,
                        format!("[预定事件] 定期补给到库：{name_zh} +{quantity}"),
                    );
                    self.schedule_dispatch(now);
                }
            }
        }
        Ok(())
    }

    fn evaluate_standing_policies(
        &mut self,
        now: SimTime,
        source_ref: &str,
    ) -> Result<bool, SimError> {
        if self.standing_policies.is_empty() {
            return Ok(false);
        }

        // 1. Auto-restock rules
        let restock_rules = self.standing_policies.auto_restock.clone();
        for rule in restock_rules {
            if !rule.enabled || rule.order_qty == 0 {
                continue;
            }
            let cur_res = self
                .materials
                .get(&rule.material_id)
                .map(|m| m.reservable())
                .unwrap_or(u64::MAX);
            let pending = self
                .pending_deliveries
                .get(&rule.material_id)
                .copied()
                .unwrap_or(0);
            if cur_res <= rule.trigger_at_or_below && pending < rule.max_pending.max(1) {
                let effective_lead = if rule.lead_time_ms > 0 {
                    rule.lead_time_ms
                } else {
                    self.scenario.procurement_lead_time_ms.unwrap_or(0)
                };
                if effective_lead == 0 {
                    if let Some(ledger) = self.materials.get_mut(&rule.material_id) {
                        ledger
                            .receive(rule.order_qty)
                            .map_err(|m| SimError::InvariantViolation { message: m })?;
                        let name_zh = ledger.name_zh.clone();
                        self.push_audit(
                            AuditEventKind::PolicyAutoAction,
                            "policy",
                            vec![rule.material_id.to_string()],
                            source_ref,
                            format!(
                                "[策略触发] {} 可预约量 {cur_res} <= {}，即时补料 +{}",
                                name_zh, rule.trigger_at_or_below, rule.order_qty
                            ),
                        );
                    }
                } else {
                    *self
                        .pending_deliveries
                        .entry(rule.material_id.clone())
                        .or_insert(0) += 1;
                    let deliver_at = now
                        .checked_add_ms(effective_lead)
                        .map_err(|m| SimError::InvariantViolation { message: m })?;
                    let name_zh = self.materials[&rule.material_id].name_zh.clone();
                    self.push_event(
                        deliver_at,
                        EventPhase::WorldChange,
                        EventPayload::MaterialDelivered {
                            material_id: rule.material_id.clone(),
                            quantity: rule.order_qty,
                            is_policy_auto: true,
                        },
                    );
                    self.push_audit(
                        AuditEventKind::PolicyAutoAction,
                        "policy",
                        vec![rule.material_id.to_string()],
                        source_ref,
                        format!(
                            "[策略请购] {} 可预约量 {cur_res} <= {}，下单 +{}（预计 {}s 到货）",
                            name_zh,
                            rule.trigger_at_or_below,
                            rule.order_qty,
                            effective_lead / 1000
                        ),
                    );
                }
            }
        }

        // 2. Backlog-driven Standby/Draining rules
        let standby_rules = self.standing_policies.backlog_standby.clone();
        for rule in standby_rules {
            if !rule.enabled {
                continue;
            }
            let mut backlog = 0u16;
            for ord in self.orders.values() {
                if !matches!(ord.status, OrderStatus::Active) {
                    continue;
                }
                let Some(recipe) = self.scenario.recipes.iter().find(|r| r.id == ord.recipe_id)
                else {
                    continue;
                };
                let Some(stg) = recipe.stages.get(ord.current_stage_index) else {
                    continue;
                };
                if stg.station_kind == rule.station_kind {
                    let smp = &self.samples[&ord.sample_id];
                    if matches!(
                        smp.location,
                        SampleLocation::Stored { .. } | SampleLocation::OnStation { .. }
                    ) {
                        backlog = backlog.saturating_add(1);
                    }
                }
            }

            if backlog >= rule.activate_at_backlog {
                let candidates: Vec<StationId> = self
                    .stations
                    .values()
                    .filter(|s| {
                        s.kind == rule.station_kind
                            && matches!(
                                s.availability,
                                StationAvailability::Standby | StationAvailability::Draining
                            )
                    })
                    .map(|s| s.id.clone())
                    .collect();
                for sid in candidates {
                    let st_name = {
                        let st = self.stations.get_mut(&sid).unwrap();
                        st.flush_metrics(&self.reservations, now);
                        st.availability = StationAvailability::Active;
                        st.name_zh.clone()
                    };
                    self.push_audit(
                        AuditEventKind::PolicyAutoAction,
                        "policy",
                        vec![sid.to_string()],
                        source_ref,
                        format!("[策略扩能] 工序积压达 {backlog} 单，自动唤醒 {st_name}"),
                    );
                }
            } else if backlog <= rule.drain_at_or_below {
                let mut active_ids: Vec<StationId> = self
                    .stations
                    .values()
                    .filter(|s| {
                        s.kind == rule.station_kind && s.availability == StationAvailability::Active
                    })
                    .map(|s| s.id.clone())
                    .collect();
                if active_ids.len() > 1 {
                    // Drain secondary stations (keep the first one active)
                    for sid in active_ids.drain(1..) {
                        let idle = {
                            let st = &self.stations[&sid];
                            matches!(st.slot, ProcessSlot::Empty)
                                && !self.reservations.station_tokens.contains_key(&sid)
                                && st.fault.is_none()
                        };
                        if idle {
                            let st_name = {
                                let st = self.stations.get_mut(&sid).unwrap();
                                st.flush_metrics(&self.reservations, now);
                                st.availability = StationAvailability::Draining;
                                st.name_zh.clone()
                            };
                            self.push_audit(
                                AuditEventKind::PolicyAutoAction,
                                "policy",
                                vec![sid.to_string()],
                                source_ref,
                                format!(
                                    "[策略节能] 工序积压回落至 {backlog} 单，暂停备用 {st_name}"
                                ),
                            );
                        }
                    }
                }
            }
        }

        // 3. Dirty cleaning priority boost
        let boost = if self.standing_policies.dirty_cleaning_boost.enabled {
            let dirty_count = self
                .stations
                .values()
                .filter(|s| {
                    s.kind.is_processing()
                        && matches!(s.cleanliness, StationCleanliness::Dirty { .. })
                })
                .count() as u16;
            dirty_count
                >= self
                    .standing_policies
                    .dirty_cleaning_boost
                    .trigger_dirty_count
        } else {
            false
        };

        Ok(boost)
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
