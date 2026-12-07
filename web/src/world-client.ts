export type StationKind =
  | "storage"
  | "buffer_prep"
  | "prep"
  | "centrifuge"
  | "chromatography"
  | "tff"
  | "analytics"
  | "archive"
  | "tool_dock"
  | "campus_gate"
  | "timeclock"
  | "cafeteria"
  | "lounge"
  | "restroom";

export type WorkCategory =
  | "buffer_prep"
  | "prep"
  | "centrifuge"
  | "chromatography"
  | "tff"
  | "analytics"
  | "archive"
  | "cleaning";

export type TimeAssignment = "anything" | "work" | "joy" | "sleep";
export type Orientation = "south" | "north" | "east" | "west";
export type TileKind = "floor" | "wall" | "door" | "outdoor";

export type StationAvailability = "standby" | "active" | "draining";
export type OrderPriority = "low" | "normal" | "high" | "urgent";
export type WorkSelectionMode = "greedy" | "autonomous" | "managed";
export type CommandDomain = "policy" | "director" | "meta";
export type AuthorityLevel = "agent_policy" | "director_god_mode";

export type TaskId =
  | { kind: "advance_order"; order_id: string; stage_index: number }
  | { kind: "clean_station"; station_id: string; cycle: number };

export type TaskStatus = "available" | "blocked" | "claimed" | "running";

export type TaskBlockingReason =
  | "missing_material"
  | "no_active_station"
  | "station_busy"
  | "station_dirty"
  | "station_faulted"
  | "sample_unavailable"
  | "cleaning_tool_unavailable"
  | "no_available_worker"
  | "unreachable"
  | "awaiting_directive_worker";

export interface TaskView {
  id: TaskId;
  label_zh: string;
  category: WorkCategory;
  priority: OrderPriority | null;
  status: TaskStatus;
  station_ids: string[];
  available_station_ids: string[];
  claimed_by: string | null;
  directed_to: string | null;
  blocking_reasons: TaskBlockingReason[];
}

export interface WorkDirective {
  task_id: TaskId;
  target_station_id: string | null;
  issued_at_ms: number;
}

export type JobCondition = "succeeded" | "incompletable" | "interrupt_forced" | "interrupt_optional";

export type PersonalActivityKind =
  | "punch_in"
  | "punch_out"
  | "eat_meal"
  | "use_restroom"
  | "rest_coffee"
  | "slack_phone"
  | "slack_coffee_chat"
  | "slack_wander"
  | "idle_wander";

export type ThinkOption = "punch_in" | "punch_out" | "lab_work" | { personal: PersonalActivityKind };

export type JobGiverKind = "attendance" | "bladder" | "food" | "rest" | "recreation" | "work" | "idle";

export interface DecisionTrace {
  checks: Array<{ giver: JobGiverKind; priority: number; produced_job: boolean }>;
  selected: ThinkOption | null;
  work_giver: string | null;
}

export interface ActionAffordance {
  action_key: string;
  domain: CommandDomain;
  allowed: boolean;
  reason_code: string;
  reason_zh: string;
}

export interface LegalActionSpace {
  authority: AuthorityLevel;
  god_mode_active: boolean;
  god_mode_tainted: boolean;
  entity_affordances: Record<string, ActionAffordance[]>;
  available_recipe_ids: string[];
  available_material_ids: string[];
  global_actions: ActionAffordance[];
}

export interface AgentScorecard {
  now_ms: number;
  completed_orders: number;
  total_orders: number;
  in_progress_orders: number;
  blocked_orders: number;
  mean_completed_cycle_ms: number | null;
  total_worker_slack_count: number;
  pending_dirty_stations: number;
  god_mode_tainted: boolean;
}

export interface AutoRestockRule {
  material_id: string;
  enabled: boolean;
  trigger_at_or_below: number;
  order_qty: number;
  lead_time_ms: number;
  max_pending: number;
}

export interface BacklogStandbyRule {
  station_kind: StationKind;
  enabled: boolean;
  activate_at_backlog: number;
  drain_at_or_below: number;
}

export interface DirtyCleaningBoostRule {
  enabled: boolean;
  trigger_dirty_count: number;
}

export interface StandingPolicySet {
  auto_restock?: AutoRestockRule[];
  backlog_standby?: BacklogStandbyRule[];
  dirty_cleaning_boost?: DirtyCleaningBoostRule;
}

export type ScheduledIncidentDef =
  | {
      kind: "inject_station_fault";
      at_ms: number;
      station_id: string;
      auto_repair_after_ms?: number | null;
      reason_zh: string;
    }
  | {
      kind: "arrive_order";
      at_ms: number;
      order_code: string;
      recipe_id: string;
      priority: OrderPriority;
    }
  | {
      kind: "supply_delivery";
      at_ms: number;
      material_id: string;
      quantity: number;
    };

export interface ScenarioDiagnostic {
  severity: string;
  code: string;
  message_zh: string;
  hint_zh: string;
  entity_id?: string | null;
  pos?: GridPos | null;
}

export interface ScenarioValidationReport {
  valid: boolean;
  scenario_hash?: string | null;
  diagnostics: ScenarioDiagnostic[];
}

export interface DayCycleConfig {
  ms_per_game_hour: number;
  start_hour: number;
  apply_room_speed_effects?: boolean;
}

export interface NeedValues {
  food: number;
  rest: number;
  joy: number;
  bladder: number;
}

export interface NeedsTuning {
  initial: NeedValues;
  idle_drain_per_hour: NeedValues;
  work_drain_per_hour: NeedValues;
  offsite_recovery_per_hour: NeedValues;
  offsite_caps: NeedValues;
}

export interface ActivityParameters {
  duration_ms: number;
  gain: NeedValues;
}

export type ActivityTuning = Record<PersonalActivityKind, ActivityParameters>;

export interface DecisionTuning {
  reconsider_ms: number;
  urgent_food: number;
  hungry_food: number;
  urgent_rest: number;
  tired_rest: number;
  urgent_bladder: number;
  low_bladder: number;
  joy_anything_target: number;
  joy_schedule_target: number;
}

export interface RoomTuning {
  dedicated_speed_permille: number;
  contaminated_speed_permille: number;
  dirty_station_penalty: number;
  mixed_use_penalty: number;
}

export interface StationDef {
  id: string;
  name_zh: string;
  kind: StationKind;
  footprint: GridPos[];
  entry_pos: GridPos;
  initial_availability: StationAvailability;
  clean_ms: number;
  archive_capacity?: number | null;
  facility_capacity?: number | null;
}

export interface MaterialInitDef {
  id: string;
  name_zh: string;
  unit_zh: string;
  initial_stock: number;
}

export interface ToolDef {
  id: string;
  name_zh: string;
  dock_station_id: string;
  initially_accepting: boolean;
}

export interface WorkerDef {
  id: string;
  name_zh: string;
  start_pos: GridPos;
  walk_ms_per_tile: number;
  initially_active: boolean;
  preferences: Partial<Record<WorkCategory, number>>;
  initial_schedule?: TimeAssignment[] | null;
  shift_label_zh?: string | null;
}

export interface StageDef {
  name_zh: string;
  category: WorkCategory;
  station_kind: StationKind;
  manual_ms: number;
  auto_ms?: number | null;
  consumables: Record<string, number>;
}

export interface RecipeDef {
  id: string;
  name_zh: string;
  stages: StageDef[];
}

export interface InitialOrderDef {
  order_code: string;
  recipe_id: string;
  priority: OrderPriority;
}

export interface ScenarioData {
  schema_version: string;
  scenario_id: string;
  name_zh: string;
  description_zh: string;
  map: MapDef;
  stations: StationDef[];
  materials: MaterialInitDef[];
  tools: ToolDef[];
  workers: WorkerDef[];
  recipes: RecipeDef[];
  initial_orders: InitialOrderDef[];
  day_cycle?: DayCycleConfig | null;
  procurement_lead_time_ms?: number | null;
  standing_policies?: StandingPolicySet;
  scheduled_incidents?: ScheduledIncidentDef[];
  work_selection_mode?: WorkSelectionMode;
  worker_work_modes?: Record<string, WorkSelectionMode>;
  needs_tuning?: Partial<NeedsTuning>;
  activity_tuning?: Partial<ActivityTuning>;
  decision_tuning?: Partial<DecisionTuning>;
  room_tuning?: Partial<RoomTuning>;
}

export interface CommandLogRecord {
  command_sequence: number;
  sim_time_ms: number;
  boundary: string;
  command: SimCommand;
  accepted: boolean;
  reason_code: string;
  authority?: AuthorityLevel | null;
}

export interface CommandLogFile {
  schema_version: string;
  engine_semantics_version: string;
  origin:
    | { kind: "scenario"; scenario_hash: string }
    | {
        kind: "snapshot";
        origin_snapshot_hash: string;
        origin_time_ms: number;
        start_command_sequence: number;
      };
  records: CommandLogRecord[];
}

export interface GridPos {
  x: number;
  y: number;
}

export interface RoomDef {
  room_id: string;
  name_zh: string;
  x: number;
  y: number;
  width: number;
  height: number;
  role_kind?: string | null;
  cleanliness_score?: number | null;
  work_speed_permille?: number | null;
  tile_count?: number | null;
  cells?: GridPos[];
}

export interface MapDef {
  width: number;
  height: number;
  tiles: TileKind[];
  rooms: RoomDef[];
}

export interface WorkerMotion {
  generation: number;
  toil_index: number;
  path: GridPos[];
  path_index: number;
  from: GridPos;
  to: GridPos;
  starts_at_ms: number;
  arrives_at_ms: number;
}

export interface StationMetricsView {
  reserved_ms: number;
  manual_work_ms: number;
  auto_run_ms: number;
  output_blocked_ms: number;
  dirty_wait_ms: number;
  cleaning_ms: number;
  faulted_ms: number;
}

export interface StationView {
  id: string;
  name_zh: string;
  kind: StationKind;
  kind_zh: string;
  footprint: GridPos[];
  entry_pos: GridPos;
  availability: StationAvailability;
  availability_zh: string;
  cleanliness_kind: string;
  cleanliness_zh: string;
  slot_kind: string;
  slot_zh: string;
  sample_id: string | null;
  reserved_by: string | null;
  operation_id: string | null;
  operation_kind: "manual_stage" | "auto_stage" | "cleaning" | "personal" | null;
  operation_total_ms: number | null;
  operation_remaining_ms: number | null;
  faulted: boolean;
  fault_reason_zh: string | null;
  fault_repair_remaining_ms: number | null;
  archived_count: number;
  archive_capacity: number | null;
  metrics: StationMetricsView;
  facility_capacity: number | null;
  facility_occupants: string[];
  room_id: string | null;
  work_speed_permille: number;
}

export interface WorkerNeedsView {
  food: number;
  rest: number;
  joy: number;
  bladder: number;
  food_delta: number;
  rest_delta: number;
  joy_delta: number;
  bladder_delta: number;
  punch_in_count: number;
  punch_out_count: number;
  slack_count: number;
  personal_break_ms: number;
  overtime_ms: number;
}

export interface CalendarView {
  day_index: number;
  hour_of_day: number;
  minute_of_hour: number;
  phase_of_day: "day" | "dawn" | "dusk" | "night";
  ambient_light_permille: number;
  ms_per_game_hour: number;
}

export interface WorkerMetricsView {
  idle_ms: number;
  walking_ms: number;
  manual_work_ms: number;
  cleaning_ms: number;
  waiting_fault_ms: number;
}

export interface WorkerView {
  id: string;
  name_zh: string;
  pos: GridPos;
  motion: WorkerMotion | null;
  active: boolean;
  preferences: Partial<Record<WorkCategory, number>>;
  assignment_id: string | null;
  assignment_kind: Record<string, unknown> | null;
  step_zh: string | null;
  carried_sample: string | null;
  carried_materials: Record<string, number>;
  carried_tool: string | null;
  metrics: WorkerMetricsView;
  step_kind: string | null;
  target_station_id: string | null;
  step_progress_permille: number | null;
  attendance: "on_duty" | "off_site" | "punching_in" | "punching_out" | null;
  is_slacking: boolean;
  needs: WorkerNeedsView | null;
  schedule: TimeAssignment[] | null;
  current_time_assignment: TimeAssignment | null;
  shift_label_zh: string | null;
}

export interface SampleView {
  id: string;
  order_id: string;
  order_code: string;
  location_kind: "stored" | "carried" | "on_station" | "archived";
  location_zh: string;
  holder_id: string;
  current_stage_index: number;
  current_stage_zh: string;
}

export interface WaitingReason {
  kind: string;
  label_zh: string;
  subject_id: string;
  resource_id: string;
  blocking_ids: string[];
  since_ms: number;
  detail_zh: string;
}

export interface OrderView {
  id: string;
  order_code: string;
  recipe_id: string;
  recipe_name_zh: string;
  sample_id: string;
  priority: OrderPriority;
  priority_zh: string;
  created_at_ms: number;
  current_stage_index: number;
  total_stages: number;
  current_stage_zh: string;
  completed: boolean;
  completed_at_ms: number | null;
  blocked: boolean;
  waiting_reasons: WaitingReason[];
}

export interface MaterialView {
  material_id: string;
  name_zh: string;
  unit_zh: string;
  total_received: number;
  shelf_available_total: number;
  shelf_reserved: number;
  shelf_reservable: number;
  issued_unconsumed: number;
  consumed: number;
  scrapped: number;
}

export interface ToolView {
  id: string;
  name_zh: string;
  dock_station_id: string;
  accepting_reservations: boolean;
  state_kind: "docked" | "checked_out";
  state_zh: string;
  holder_worker_id: string | null;
}

export interface ReservationView {
  token: string;
  owner_kind: "assignment" | "operation" | "output_sample";
  owner_id: string;
  worker_id: string | null;
  target_kind:
    | "worker"
    | "sample_pickup"
    | "material_shelf"
    | "station_capacity"
    | "station_clean"
    | "shared_tool";
  target_id: string;
  qty: number;
  created_at_ms: number;
}

export interface AuditEvent {
  seq: number;
  time_ms: number;
  kind: string;
  label_zh: string;
  actor: string;
  related_ids: string[];
  source_ref: string;
  detail_zh: string;
}

export interface WorldSummaryView {
  total_orders: number;
  completed_orders: number;
  in_progress_orders: number;
  blocked_orders: number;
  all_orders_completed: boolean;
  lab_settled_and_clean: boolean;
  has_pending_effective_events: boolean;
  next_effective_event_ms: number | null;
  completed_order_durations_ms: number[];
  avg_completed_order_duration_ms: number | null;
  events_processed_total: number;
}

export interface WorldView {
  scenario_id: string;
  scenario_name_zh: string;
  scenario_hash: string;
  state_hash: string;
  now_ms: number;
  map: MapDef;
  stations: StationView[];
  workers: WorkerView[];
  samples: SampleView[];
  orders: OrderView[];
  materials: MaterialView[];
  tools: ToolView[];
  reservations: ReservationView[];
  waiting_reasons: WaitingReason[];
  recent_events: AuditEvent[];
  summary: WorldSummaryView;
  calendar: CalendarView | null;
  god_mode: boolean;
  god_mode_tainted: boolean;
  standing_policies: StandingPolicySet;
  pending_deliveries: Record<string, number>;
  work_selection_mode: WorkSelectionMode;
  worker_work_modes: Record<string, WorkSelectionMode>;
  tasks: TaskView[];
  /** Derived queue heads for clients that only show the next pending task. */
  work_directives: Record<string, WorkDirective>;
  work_queues: Record<string, WorkDirective[]>;
  return_to_work_until: Record<string, number>;
  pending_job_interruptions: Record<string, JobCondition>;
  worker_decisions: Record<string, DecisionTrace>;
  scorecard: AgentScorecard;
  affordances: LegalActionSpace;
}

export interface CommandOutcome {
  command_sequence: number;
  sim_time_ms: number;
  boundary: string;
  accepted: boolean;
  reason_code: string;
  message_zh: string;
}

export interface AdvanceReport {
  from_ms: number;
  to_ms: number;
  events_processed: number;
  state_hash: string;
}

export interface BranchRunSummary {
  branch_name: string;
  commands_applied: number;
  final_now_ms: number;
  final_state_hash: string;
  total_orders: number;
  completed_orders: number;
  in_progress_orders: number;
  blocked_orders: number;
  all_orders_completed: boolean;
  lab_settled_and_clean: boolean;
  completed_order_durations_ms: number[];
  avg_completed_order_duration_ms: number | null;
  waiting_counts_by_kind: Record<string, number>;
  station_metrics: Record<string, StationMetricsView>;
  worker_metrics: Record<string, WorkerMetricsView>;
}

export interface BranchComparisonReport {
  origin_snapshot_hash: string;
  origin_time_ms: number;
  until_ms: number;
  branch_a: BranchRunSummary;
  branch_b: BranchRunSummary;
}

export type SimCommand =
  | { kind: "add_order"; order_code?: string; recipe_id: string; priority: OrderPriority }
  | { kind: "restock_material"; material_id: string; quantity: number }
  | { kind: "set_order_priority"; order_id: string; priority: OrderPriority }
  | { kind: "set_worker_preference"; worker_id: string; category: WorkCategory; rank: number }
  | { kind: "set_worker_active"; worker_id: string; active: boolean }
  | { kind: "set_work_selection_mode"; mode: WorkSelectionMode }
  | { kind: "set_worker_work_mode"; worker_id: string; mode: WorkSelectionMode | null }
  | {
      kind: "assign_task" | "enqueue_task";
      worker_id: string;
      task_id: TaskId;
      target_station_id: string | null;
    }
  | { kind: "clear_worker_directive"; worker_id: string }
  | { kind: "interrupt_worker_job"; worker_id: string }
  | { kind: "request_worker_return"; worker_id: string }
  | { kind: "set_station_active"; station_id: string; active: boolean }
  | { kind: "enable_standby_station"; station_id: string }
  | { kind: "set_tool_accepting"; tool_id: string; accepting: boolean }
  | { kind: "inject_fault"; station_id: string; auto_repair_after_ms?: number | null; reason?: string | null }
  | { kind: "repair_station"; station_id: string }
  | { kind: "cancel_order"; order_id: string }
  | {
      kind: "paint_tiles";
      edits: Array<{ pos: GridPos; tile: TileKind }>;
      room_label_zh?: string | null;
    }
  | {
      kind: "place_station";
      station_id?: string | null;
      name_zh?: string | null;
      station_kind: StationKind;
      top_left: GridPos;
      orientation?: Orientation;
    }
  | { kind: "demolish_station"; station_id: string }
  | {
      kind: "set_worker_schedule";
      worker_id: string;
      hours: number[];
      assignment: TimeAssignment;
    }
  | { kind: "nudge_worker"; worker_id: string }
  | { kind: "set_standing_policies"; policies: StandingPolicySet }
  | { kind: "set_god_mode"; enabled: boolean }
  | { kind: "spawn_worker"; worker: WorkerDef }
  | { kind: "remove_worker"; worker_id: string }
  | { kind: "director_grant_material"; material_id: string; quantity: number };

export interface SelectedEntity {
  kind: "sample" | "worker" | "station" | "tool" | "order";
  id: string;
}

export interface SavedSnapshotEntry {
  id: string;
  label: string;
  now_ms: number;
  state_hash: string;
  snapshot_json: string;
}

export interface WasmWorldInstance {
  advance_to(target_ms: number): string;
  advance_next_event(): string;
  apply_command_json(command_json: string): string;
  apply_ui_command_json?(command_json: string): string;
  legal_actions_json?(as_agent_only: boolean): string;
  export_scenario_json?(scenario_id: string, name_zh: string): string;
  view_json(): string;
  snapshot_json(): string;
  import_snapshot_json(snapshot_json: string): string;
  command_log_json(): string;
  state_hash(): string;
  now_ms(): number;
  fork_world(): WasmWorldInstance;
  free(): void;
}

export interface WasmBindings {
  WasmWorld: {
    new (scenario_json: string): WasmWorldInstance;
    from_snapshot_json(snapshot_json: string): WasmWorldInstance;
  };
  compare_branches_json(
    snapshot_json: string,
    branch_a_name: string,
    branch_a_log_json: string,
    branch_b_name: string,
    branch_b_log_json: string,
    until_ms: number
  ): string;
  replay_scenario_json(
    scenario_json: string,
    command_log_json: string,
    until_ms: number
  ): string;
  validate_scenario_json?(scenario_json: string): string;
}

export class WasmLoadError extends Error {
  public readonly causeError?: unknown;

  constructor(message: string, causeError?: unknown) {
    super(message);
    this.name = "WasmLoadError";
    this.causeError = causeError;
  }
}

export async function loadWasmKernel(
  jsModuleUrl = "../pkg/sim_wasm.js",
  wasmUrlOverride?: string
): Promise<WasmBindings> {
  try {
    const mod = (await import(jsModuleUrl)) as {
      default: (input?: string | URL | Response | BufferSource | WebAssembly.Module) => Promise<unknown>;
      WasmWorld: WasmBindings["WasmWorld"];
      compare_branches_json: WasmBindings["compare_branches_json"];
      replay_scenario_json: WasmBindings["replay_scenario_json"];
      validate_scenario_json?: WasmBindings["validate_scenario_json"];
    };
    if (wasmUrlOverride) {
      await mod.default(wasmUrlOverride);
    } else {
      await mod.default();
    }
    if (typeof mod.WasmWorld !== "function" || typeof mod.compare_branches_json !== "function") {
      throw new Error("WASM 模块缺少必需导出符号 (WasmWorld / compare_branches_json)");
    }
    return {
      WasmWorld: mod.WasmWorld,
      compare_branches_json: mod.compare_branches_json,
      replay_scenario_json: mod.replay_scenario_json,
      validate_scenario_json: mod.validate_scenario_json
    };
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new WasmLoadError(
      `无法加载真实 Rust/WASM 仿真内核，已阻止界面降级运行：${detail}`,
      err
    );
  }
}

export class WorldClient {
  private readonly bindings: WasmBindings;
  private world: WasmWorldInstance;
  private cachedView: WorldView;
  public selected: SelectedEntity | null = null;
  public snapshots: SavedSnapshotEntry[] = [];
  public speedMultiplier: 0 | 1 | 3 | 10 | 30 = 0;

  constructor(bindings: WasmBindings, scenarioJson: string) {
    this.bindings = bindings;
    this.world = new bindings.WasmWorld(scenarioJson);
    this.cachedView = JSON.parse(this.world.view_json()) as WorldView;
  }

  public get view(): WorldView {
    return this.cachedView;
  }

  public refreshView(): WorldView {
    this.cachedView = JSON.parse(this.world.view_json()) as WorldView;
    return this.cachedView;
  }

  public loadScenario(scenarioJson: string): WorldView {
    const next = new this.bindings.WasmWorld(scenarioJson);
    this.world.free();
    this.world = next;
    this.selected = null;
    this.speedMultiplier = 0;
    return this.refreshView();
  }

  public advanceBy(deltaMs: number): AdvanceReport {
    const target = this.cachedView.now_ms + Math.max(0, Math.round(deltaMs));
    const report = JSON.parse(this.world.advance_to(target)) as AdvanceReport;
    this.refreshView();
    return report;
  }

  public advanceTo(targetMs: number): AdvanceReport {
    const report = JSON.parse(this.world.advance_to(targetMs)) as AdvanceReport;
    this.refreshView();
    return report;
  }

  public advanceNextEvent(): AdvanceReport | null {
    const raw = this.world.advance_next_event();
    const report = JSON.parse(raw) as AdvanceReport | null;
    this.refreshView();
    return report;
  }

  public applyCommand(cmd: SimCommand): CommandOutcome {
    const outcome = JSON.parse(
      this.world.apply_command_json(JSON.stringify(cmd))
    ) as CommandOutcome;
    this.refreshView();
    return outcome;
  }

  public applyUiCommand(cmd: SimCommand): CommandOutcome {
    const raw = this.world.apply_ui_command_json
      ? this.world.apply_ui_command_json(JSON.stringify(cmd))
      : this.world.apply_command_json(JSON.stringify(cmd));
    const outcome = JSON.parse(raw) as CommandOutcome;
    this.refreshView();
    return outcome;
  }

  public exportCurrentScenarioJson(scenarioId: string, nameZh: string): string {
    if (!this.world.export_scenario_json) {
      throw new Error("WASM 绑定不支持 export_scenario_json");
    }
    return this.world.export_scenario_json(scenarioId, nameZh);
  }

  public validateScenarioJson(scenarioJson: string): ScenarioValidationReport {
    if (!this.bindings.validate_scenario_json) {
      return {
        valid: false,
        scenario_hash: null,
        diagnostics: [
          {
            severity: "error",
            code: "UNAVAILABLE",
            message_zh: "当前 WASM 内核未导出 validate_scenario_json",
            hint_zh: "请重新编译 WASM 模块。"
          }
        ]
      };
    }
    return JSON.parse(this.bindings.validate_scenario_json(scenarioJson)) as ScenarioValidationReport;
  }

  public exportSnapshotJson(): string {
    return this.world.snapshot_json();
  }

  public saveSnapshot(label?: string): SavedSnapshotEntry {
    const snapJson = this.world.snapshot_json();
    const v = this.cachedView;
    const entry: SavedSnapshotEntry = {
      id: `snap-${this.snapshots.length + 1}`,
      label: label?.trim() || `快照 @ ${formatSimTime(v.now_ms)}`,
      now_ms: v.now_ms,
      state_hash: v.state_hash,
      snapshot_json: snapJson
    };
    this.snapshots.unshift(entry);
    return entry;
  }

  /** Transactional restore: if snapshot JSON is invalid, current world remains untouched. */
  public importSnapshotJson(snapshotJson: string): WorldView {
    const viewStr = this.world.import_snapshot_json(snapshotJson);
    this.cachedView = JSON.parse(viewStr) as WorldView;
    return this.cachedView;
  }

  public exportCommandLogJson(): string {
    return this.world.command_log_json();
  }

  public stateHash(): string {
    return this.world.state_hash();
  }

  public compareBranches(
    snapshotJson: string,
    branchAName: string,
    branchACommands: Array<{ sim_time_ms: number; command: SimCommand }>,
    branchBName: string,
    branchBCommands: Array<{ sim_time_ms: number; command: SimCommand }>,
    untilMs: number
  ): BranchComparisonReport {
    const snap = JSON.parse(snapshotJson) as {
      engine_semantics_version: string;
      expected_state_hash: string;
      state: { now_ms: number; next_command_sequence: number };
    };
    const buildLog = (cmds: Array<{ sim_time_ms: number; command: SimCommand }>) =>
      JSON.stringify({
        schema_version: "pd-world-command-log-v1",
        engine_semantics_version: snap.engine_semantics_version,
        origin: {
          kind: "snapshot",
          origin_snapshot_hash: snap.expected_state_hash,
          origin_time_ms: snap.state.now_ms,
          start_command_sequence: snap.state.next_command_sequence
        },
        records: cmds.map((c, idx) => ({
          command_sequence: snap.state.next_command_sequence + idx,
          sim_time_ms: c.sim_time_ms,
          boundary: "after_settle",
          command: c.command,
          accepted: true,
          reason_code: "OK"
        }))
      });

    const raw = this.bindings.compare_branches_json(
      snapshotJson,
      branchAName,
      buildLog(branchACommands),
      branchBName,
      buildLog(branchBCommands),
      untilMs
    );
    return JSON.parse(raw) as BranchComparisonReport;
  }

  public dispose(): void {
    this.world.free();
  }
}

export function formatSimTime(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const remMs = ms % 1000;
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  const pad2 = (n: number) => String(n).padStart(2, "0");
  return `${pad2(h)}:${pad2(m)}:${pad2(s)}.${String(remMs).padStart(3, "0")}`;
}
