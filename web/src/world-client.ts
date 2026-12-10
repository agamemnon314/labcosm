export interface GridPos {
  x: number;
  y: number;
}

export interface RoomRect {
  width: number;
  height: number;
}

export interface StationOccupancy {
  worker_id: number;
  job_id: number;
}

export interface AutonomousProcess {
  task_id: number;
  started_by: number;
  setup_job_id: number;
  task_start_tick: number;
  auto_start_tick: number;
  walk_ticks: number;
  setup_ticks: number;
  ticks_spent: number;
  ticks_remaining: number;
  total_auto_ticks: number;
}

export interface TaskRecord {
  id: number;
  station_id: number;
  kind:
    | { kind: "manual_check"; duration_ticks: number }
    | { kind: "autonomous_self_check"; setup_ticks: number; auto_ticks: number }
    | {
        kind: "sample_process";
        sample_id: number;
        load_ticks: number;
        auto_ticks: number;
        unload_ticks: number;
        reagent_cost: number;
        source_station: number | null;
        followup: Record<string, unknown> | null;
      };
  assigned_worker: number | null;
  auto_claim: boolean;
  cancel_requested?: boolean;
  parent_task_id?: number | null;
  status: { state: string; [key: string]: unknown };
  created_tick: number;
}

export interface WaitRequest {
  id: number;
  worker_id: number;
  task_id: number;
  station_id: number;
  submitted_tick: number;
}

export interface StationReservation {
  station_id: number;
  claimant: number;
  job_id: number;
  task_id: number | null;
  reserved_tick: number;
}

export interface WorkerView {
  id: number;
  name: string;
  pos: GridPos;
  busy: boolean;
  moving: boolean;
  cur_toil_kind: string | null;
  path_remaining: GridPos[];
  active_job_id: number | null;
  ticks_spent: number;
  ticks_remaining: number;
  total_duration: number;
  carried_sample?: number | null;
  tray_capacity?: number;
  carried_samples?: number[];
  active_attention_permille?: number;
  carried_reagent?: number;
  skills?: number;
  carried_reagents?: Record<string, number>;
}

export interface StationView {
  id: number;
  name: string;
  footprint_pos: GridPos;
  interaction_pos: GridPos;
  default_check_duration_ticks: number;
  default_auto_setup_ticks: number;
  default_auto_run_ticks: number;
  occupied_by: StationOccupancy | null;
  autonomous: AutonomousProcess | null;
  is_busy: boolean;
  output_sample?: number | null;
  output_samples?: number[];
  batch_spec?: Record<string, unknown>;
  machine_state?: Record<string, unknown>;
  active_batch?: Record<string, unknown> | null;
}

export interface StorageSlotView {
  id: number;
  name: string;
  pos: GridPos;
  interaction_pos: GridPos;
  occupant: number | null;
  room_supplied?: boolean;
}

export type SampleLocation =
  | { kind: "storage_slot"; slot_id: number }
  | { kind: "carried_by"; worker_id: number }
  | { kind: "inside_station"; station_id: number }
  | { kind: "station_output"; station_id: number };

export interface SampleView {
  id: number;
  name: string;
  home_slot: number;
  location: SampleLocation;
  owner_task: number | null;
}

export interface ReagentLedgerView {
  name: string;
  stock_pos: GridPos;
  interaction_pos: GridPos;
  total_received: number;
  in_stock: number;
  reserved_in_stock: number;
  reservable: number;
  carried_unconsumed: number;
  total_consumed: number;
}

export interface TaskBlockInfo {
  task_id: number;
  reason: { code: string; [key: string]: unknown };
}

export interface CompletionRecord {
  job_id: number;
  task_id: number | null;
  worker_id: number;
  station_id: number | null;
  start_tick: number;
  completed_tick: number;
  walk_ticks: number;
  duration_ticks: number;
  auto_ticks: number;
}

export interface CancellationRecord {
  task_id: number | null;
  job_id: number | null;
  worker_id: number | null;
  station_id: number | null;
  cancelled_tick: number;
  was_moving: boolean;
}

export interface SimLogEntry {
  tick: number;
  kind: string;
  message: string;
}

export interface PhysicalEvent {
  tick: number;
  kind: Record<string, unknown>;
}

export interface RoomCapability {
  room: number;
  station: number;
  storage: number[];
  doors: number[];
  supplied: boolean;
  supply_interrupted: boolean;
  fault: boolean;
  under_repair: boolean;
  reserve_left: number;
  reserve_max?: number;
  effective: string;
}

export interface InterlockView {
  side_a: GridPos;
  side_b: GridPos;
  bay_a?: GridPos | null;
  bay_b?: GridPos | null;
  occupant: number | null;
  queue_len: number;
  first_waiter: number | null;
  phase: string;
  open_side: GridPos | null;
  worker: number | null;
}

export type PhysicalAction =
  | { kind: "move_worker"; worker_id: number; destination: GridPos }
  | { kind: "pickup_sample"; worker_id: number; sample_id: number; slot_id: number }
  | { kind: "place_sample"; worker_id: number; sample_id: number; slot_id: number }
  | { kind: "load_chamber"; worker_id: number; sample_id: number; station_id: number }
  | { kind: "start_process"; station_id: number; process_id: number }
  | { kind: "start_run"; station_id: number; process_id: number; operator: number; remote: boolean }
  | { kind: "unload_chamber"; worker_id: number; sample_id: number; station_id: number }
  | { kind: "maintain"; station_id: number; operator: number; generation: number }
  | { kind: "train"; station_id: number; mentor: number; trainee: number }
  | { kind: "assess"; station_id: number; assessor: number; trainee: number; session: number }
  | { kind: "sanitize_room"; worker_id: number; room_id: number; duration_ticks: number }
  | { kind: string; [key: string]: unknown };

export type WorldIntervention =
  | { kind: "set_station_supply"; station_id: number; available: boolean }
  | { kind: "restock_reagent"; amount: number }
  | { kind: "restock_typed_reagent"; reagent_id: number; amount: number }
  | { kind: "cancel_job"; job_id: number };

export interface WorldView {
  has_workflow?: boolean;
  physical_events?: PhysicalEvent[];
  room_capabilities?: RoomCapability[];
  interlocks?: Array<[number, InterlockView]>;
  scenario_id: string;
  scenario_title: string;
  room: RoomRect;
  obstacles: GridPos[];
  now_tick: number;
  paused: boolean;
  worker: WorkerView;
  workers: WorkerView[];
  station: StationView;
  stations?: StationView[];
  storage_slots?: StorageSlotView[];
  samples?: SampleView[];
  reagent?: ReagentLedgerView | null;
  reagent_catalog?: Array<Record<string, unknown>>;
  task_graph?: Record<string, unknown>;
  cost_summary?: Record<string, unknown>;
  task_blocks?: TaskBlockInfo[];
  tasks: TaskRecord[];
  wait_queue: WaitRequest[];
  reservations: StationReservation[];
  completed_count: number;
  completions: CompletionRecord[];
  cancelled_count: number;
  cancellations: CancellationRecord[];
  logs: SimLogEntry[];
}

export type CommandOutcome =
  | {
      status: "accepted";
      job_id: number;
      start_tick: number;
      expected_end_tick: number;
    }
  | {
      status: "task_enqueued";
      task_id: number;
      started_job_id: number | null;
    }
  | {
      status: "request_submitted";
      request_id: number;
      granted_job_id: number | null;
    }
  | {
      status: "wait_request_cancelled";
      request_id: number;
    }
  | {
      status: "cancelled";
      task_id: number | null;
      job_id: number | null;
      cancelled_tick: number;
    }
  | {
      status: "cancel_requested";
      task_id: number;
      current_tick: number;
    }
  | {
      status: "reagent_restocked";
      amount: number;
      in_stock: number;
      reservable: number;
    }
  | {
      status: "task_graph_enqueued";
      task_ids: number[];
      started_jobs: Array<[number, number]>;
    }
  | {
      status: "rejected";
      reason: { code: string; [key: string]: unknown };
    };

export interface WasmWorldInstance {
  start_manual_check(
    worker_id: number,
    station_id: number,
    duration_ticks?: number | null
  ): string;
  apply_command_json(cmd_json: string): string;
  submit_action_json?(action_json: string): string;
  apply_intervention_json?(intervention_json: string): string;
  save_snapshot_json?(): string;
  try_replace_from_snapshot_json?(snapshot_json: string): void;
  step_tick(): number | bigint;
  advance_to(target_tick: number): number | bigint;
  set_paused(paused: boolean): void;
  view_json(): string;
  state_digest(): string;
  free(): void;
}

export interface WasmWorldConstructor {
  new (scenarioJson: string): WasmWorldInstance;
  physical_only?(scenarioJson: string): WasmWorldInstance;
  default_s17?(): WasmWorldInstance;
  default_s20?(): WasmWorldInstance;
}

export interface WasmWorldBindings {
  WasmWorld: WasmWorldConstructor;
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
  moduleUrl = "../pkg/sim_wasm.js",
  wasmBinaryOrUrl?: string | URL | Uint8Array | BufferSource
): Promise<WasmWorldBindings> {
  try {
    const mod = (await import(moduleUrl)) as {
      default?: (input?: unknown) => Promise<unknown>;
      WasmWorld?: WasmWorldBindings["WasmWorld"];
    };
    if (typeof mod.default !== "function" || typeof mod.WasmWorld !== "function") {
      throw new Error("WASM module missing expected init or WasmWorld export");
    }
    if (wasmBinaryOrUrl !== undefined) {
      await mod.default({ module_or_path: wasmBinaryOrUrl });
    } else {
      await mod.default();
    }
    return { WasmWorld: mod.WasmWorld };
  } catch (err) {
    throw new WasmLoadError(
      `无法加载真实 Rust/WASM 仿真内核 (${moduleUrl}): ${
        err instanceof Error ? err.message : String(err)
      }`,
      err
    );
  }
}

export class WorldClient {
  private world: WasmWorldInstance;
  public view: WorldView;

  constructor(bindings: WasmWorldBindings, scenarioJson: string) {
    this.world = new bindings.WasmWorld(scenarioJson);
    this.view = JSON.parse(this.world.view_json()) as WorldView;
  }

  private static fromInstance(instance: WasmWorldInstance): WorldClient {
    const client = Object.create(WorldClient.prototype) as WorldClient;
    client.world = instance;
    client.view = JSON.parse(instance.view_json()) as WorldView;
    return client;
  }

  public static physicalOnly(bindings: WasmWorldBindings, scenarioJson: string): WorldClient {
    if (!bindings.WasmWorld.physical_only) {
      throw new Error("physical_only not exported by WASM module");
    }
    return WorldClient.fromInstance(bindings.WasmWorld.physical_only(scenarioJson));
  }

  public static fromDefaultS17(bindings: WasmWorldBindings): WorldClient {
    if (!bindings.WasmWorld.default_s17) {
      throw new Error("default_s17 not exported by WASM module");
    }
    return WorldClient.fromInstance(bindings.WasmWorld.default_s17());
  }

  public static fromDefaultS20(bindings: WasmWorldBindings): WorldClient {
    if (!bindings.WasmWorld.default_s20) {
      throw new Error("default_s20 not exported by WASM module");
    }
    return WorldClient.fromInstance(bindings.WasmWorld.default_s20());
  }

  public startManualCheck(
    workerId: number,
    stationId: number,
    durationTicks?: number
  ): CommandOutcome {
    const raw = this.world.start_manual_check(workerId, stationId, durationTicks ?? null);
    this.refreshView();
    return JSON.parse(raw) as CommandOutcome;
  }

  public applyCommand(cmd: Record<string, unknown>): CommandOutcome {
    const raw = this.world.apply_command_json(JSON.stringify(cmd));
    this.refreshView();
    return JSON.parse(raw) as CommandOutcome;
  }

  public submitAction(action: PhysicalAction): CommandOutcome {
    if (!this.world.submit_action_json) {
      return this.applyCommand({ kind: "submit_action", action });
    }
    const raw = this.world.submit_action_json(JSON.stringify(action));
    this.refreshView();
    return JSON.parse(raw) as CommandOutcome;
  }

  public applyIntervention(intervention: WorldIntervention): CommandOutcome {
    if (!this.world.apply_intervention_json) {
      return this.applyCommand({ kind: "apply_intervention", intervention });
    }
    const raw = this.world.apply_intervention_json(JSON.stringify(intervention));
    this.refreshView();
    return JSON.parse(raw) as CommandOutcome;
  }

  public stepTick(): number {
    const now = Number(this.world.step_tick());
    this.refreshView();
    return now;
  }

  public advanceTo(targetTick: number): number {
    const delta = Number(this.world.advance_to(targetTick));
    this.refreshView();
    return delta;
  }

  public setPaused(paused: boolean): void {
    this.world.set_paused(paused);
    this.refreshView();
  }

  public refreshView(): WorldView {
    this.view = JSON.parse(this.world.view_json()) as WorldView;
    return this.view;
  }

  public stateDigest(): string {
    return this.world.state_digest();
  }

  public saveSnapshotJson(): string {
    if (!this.world.save_snapshot_json) {
      throw new Error("save_snapshot_json not exported by WASM module");
    }
    return this.world.save_snapshot_json();
  }

  public loadSnapshotJson(snapshotJson: string): WorldView {
    if (!this.world.try_replace_from_snapshot_json) {
      throw new Error("try_replace_from_snapshot_json not exported by WASM module");
    }
    this.world.try_replace_from_snapshot_json(snapshotJson);
    return this.refreshView();
  }

  public dispose(): void {
    this.world.free();
  }
}
