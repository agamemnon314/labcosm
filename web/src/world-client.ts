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
  | { kind: "nudge_worker"; worker_id: string };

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
      replay_scenario_json: mod.replay_scenario_json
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
      expected_state_hash: string;
      state: { now_ms: number; next_command_sequence: number };
    };
    const buildLog = (cmds: Array<{ sim_time_ms: number; command: SimCommand }>) =>
      JSON.stringify({
        schema_version: "pd-world-command-log-v1",
        engine_semantics_version: "0.2.0",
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
