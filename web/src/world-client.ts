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
}

export interface StationView {
  id: number;
  name: string;
  footprint_pos: GridPos;
  interaction_pos: GridPos;
  default_check_duration_ticks: number;
  occupied_by: StationOccupancy | null;
}

export interface CompletionRecord {
  job_id: number;
  worker_id: number;
  station_id: number;
  start_tick: number;
  completed_tick: number;
  walk_ticks: number;
  duration_ticks: number;
}

export interface SimLogEntry {
  tick: number;
  kind: string;
  message: string;
}

export interface WorldView {
  scenario_id: string;
  scenario_title: string;
  room: RoomRect;
  obstacles: GridPos[];
  now_tick: number;
  paused: boolean;
  worker: WorkerView;
  station: StationView;
  completed_count: number;
  completions: CompletionRecord[];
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
      status: "rejected";
      reason: { code: string; [key: string]: unknown };
    };

export interface WasmWorldInstance {
  start_manual_check(
    worker_id: number,
    station_id: number,
    duration_ticks?: number | null
  ): string;
  step_tick(): number | bigint;
  advance_to(target_tick: number): number | bigint;
  set_paused(paused: boolean): void;
  view_json(): string;
  state_digest(): string;
  free(): void;
}

export interface WasmWorldBindings {
  WasmWorld: new (scenarioJson: string) => WasmWorldInstance;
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

  public startManualCheck(
    workerId: number,
    stationId: number,
    durationTicks?: number
  ): CommandOutcome {
    const raw = this.world.start_manual_check(workerId, stationId, durationTicks ?? null);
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

  public dispose(): void {
    this.world.free();
  }
}
