import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import init, {
  WasmWorld,
  compare_branches_json,
  replay_scenario_json
} from "../pkg/sim_wasm.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const repoDir = path.resolve(webDir, "..");
const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
await init({ module_or_path: wasmBytes });

function resolveCliPath() {
  const exe = process.platform === "win32" ? "sim-cli.exe" : "sim-cli";
  const releaseBin = path.join(repoDir, "target", "release", exe);
  if (fs.existsSync(releaseBin)) return releaseBin;
  const debugBin = path.join(repoDir, "target", "debug", exe);
  if (fs.existsSync(debugBin)) return debugBin;
  throw new Error(`sim-cli binary not found in target/release or target/debug`);
}

function runCli(args) {
  const cli = resolveCliPath();
  const stdout = execFileSync(cli, args, { cwd: repoDir, encoding: "utf8" });
  return JSON.parse(stdout);
}

function readScenario(name) {
  return fs.readFileSync(path.join(repoDir, "scenarios", `${name}.json`), "utf8");
}

test("T16: native CLI and WASM produce identical canonical hashes on legacy and autonomous scenarios", () => {
  const cases = [
    { name: "single_order", untilMs: 38_000 },
    { name: "pd_baseline", untilMs: 86_400_000 },
    { name: "blocked_analysis", untilMs: 7_200_000 },
    { name: "pd_campus_v3", untilMs: 2_880_000 },
    { name: "pd_campus_autonomous", untilMs: 2_880_000 }
  ];

  for (const c of cases) {
    const cliOut = runCli([
      "run",
      `scenarios/${c.name}.json`,
      "--until-ms",
      String(c.untilMs)
    ]);

    const world = new WasmWorld(readScenario(c.name));
    const rep = JSON.parse(world.advance_to(c.untilMs));
    const view = JSON.parse(world.view_json());
    world.free();

    assert.equal(
      rep.state_hash,
      cliOut.final_state_hash,
      `${c.name} final_state_hash mismatch between native and WASM`
    );
    assert.deepEqual(view.summary, cliOut.summary, `${c.name} summary mismatch`);
  }
});

test("Managed directives, restoration, and autonomy commands have native/WASM parity", () => {
  const scenario = JSON.parse(readScenario("single_order"));
  scenario.work_selection_mode = "managed";
  scenario.materials[0].initial_stock = 0;
  const scenarioJson = JSON.stringify(scenario);
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "pd-autonomy-"));
  const scenarioPath = path.join(tmpDir, "managed.json");
  fs.writeFileSync(scenarioPath, scenarioJson);
  const assignment = {
    kind: "assign_task", worker_id: "w-1",
    task_id: { kind: "advance_order", order_id: "ord-1", stage_index: 0 },
    target_station_id: "prep-1"
  };
  const requests = [
    { op: "act", command: assignment },
    { op: "step_until", until_ms: 1_000 },
    { op: "observe" },
    { op: "act", command: { kind: "clear_worker_directive", worker_id: "w-1" } },
    { op: "act", command: assignment },
    { op: "act", command: { kind: "restock_material", material_id: "prep_kit", quantity: 1 } },
    { op: "act", command: { kind: "set_worker_work_mode", worker_id: "w-1", mode: "managed" } },
    { op: "act", command: { kind: "set_work_selection_mode", mode: "autonomous" } },
    { op: "act", command: { kind: "set_worker_work_mode", worker_id: "w-1", mode: null } },
    { op: "step_until", until_ms: 100_000 },
    { op: "observe" }
  ];
  let world = new WasmWorld(scenarioJson);
  let originSnapshot;
  try {
    const responses = execFileSync(resolveCliPath(), ["agent-session", scenarioPath], {
      cwd: repoDir, encoding: "utf8",
      input: requests.map((req) => JSON.stringify(req)).join("\n") + "\n",
      maxBuffer: 8 * 1024 * 1024
    }).trim().split("\n").map((line) => JSON.parse(line));
    assert.equal(responses.length, requests.length);
    for (const [index, request] of requests.entries()) {
      const native = responses[index];
      assert.equal(native.ok, true, JSON.stringify(native));
      if (request.op === "act") {
        const result = JSON.parse(world.apply_ui_command_json(JSON.stringify(request.command)));
        assert.equal(result.accepted, true, JSON.stringify(result));
        assert.deepEqual(result, native.outcome);
      } else if (request.op === "step_until") {
        const result = JSON.parse(world.advance_to(request.until_ms));
        assert.equal(result.state_hash, native.report.state_hash);
      } else {
        const view = JSON.parse(world.view_json());
        assert.equal(view.state_hash, native.view.state_hash);
        assert.deepEqual(view.tasks, native.view.tasks);
        assert.deepEqual(view.work_directives, native.view.work_directives);
        if (index === 2) {
          assert.equal(view.reservations.length, 0);
          assert.equal(view.tasks[0].directed_to, "w-1");
          originSnapshot = world.snapshot_json();
          const restored = WasmWorld.from_snapshot_json(originSnapshot);
          assert.equal(restored.state_hash(), world.state_hash());
          world.free();
          world = restored;
        }
      }
    }
    assert.equal(JSON.parse(world.view_json()).summary.all_orders_completed, true);
    // Restoring intentionally starts a snapshot-origin command log.
    const log = world.command_log_json();
    const replay = JSON.parse(compare_branches_json(
      originSnapshot, "restored", log, "repeated", log, 100_000
    ));
    assert.equal(replay.branch_a.final_state_hash, world.state_hash());
    assert.equal(replay.branch_b.final_state_hash, world.state_hash());
  } finally {
    world.free();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("FIFO queues and deferred interruption preserve samples and reservations in native/WASM", () => {
  const scenario = JSON.parse(readScenario("single_order"));
  scenario.work_selection_mode = "managed";
  scenario.materials[0].initial_stock = 0;
  scenario.initial_orders.push({ ...scenario.initial_orders[0], order_code: "queued-second-order" });
  const enqueue = (orderId) => ({
    kind: "enqueue_task", worker_id: "w-1",
    task_id: { kind: "advance_order", order_id: orderId, stage_index: 0 },
    target_station_id: "prep-1"
  });
  const requests = [
    { op: "act", command: enqueue("ord-1") },
    { op: "act", command: enqueue("ord-2") },
    { op: "observe" },
    { op: "act", command: enqueue("ord-2") },
    { op: "act", command: { ...enqueue("ord-2"), kind: "assign_task" } },
    { op: "act", command: enqueue("ord-1") },
    { op: "observe" },
    { op: "act", command: { kind: "restock_material", material_id: "prep_kit", quantity: 2 } },
    { op: "act", command: { kind: "interrupt_worker_job", worker_id: "w-1" } },
    { op: "observe" },
    { op: "step_until", until_ms: 9_000 },
    { op: "observe" },
    { op: "act", command: { kind: "clear_worker_directive", worker_id: "w-1" } },
    { op: "act", command: { kind: "set_work_selection_mode", mode: "autonomous" } },
    { op: "step_until", until_ms: 160_000 },
    { op: "observe" }
  ];
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "pd-job-queue-"));
  const scenarioPath = path.join(tmpDir, "queue.json");
  fs.writeFileSync(scenarioPath, JSON.stringify(scenario));
  let world = new WasmWorld(JSON.stringify(scenario));
  try {
    const native = execFileSync(resolveCliPath(), ["agent-session", scenarioPath], {
      cwd: repoDir, encoding: "utf8", maxBuffer: 8 * 1024 * 1024,
      input: requests.map((request) => JSON.stringify(request)).join("\n") + "\n"
    }).trim().split("\n").map((line) => JSON.parse(line));
    assert.equal(native.length, requests.length);
    for (const [index, request] of requests.entries()) {
      assert.equal(native[index].ok, true, JSON.stringify(native[index]));
      if (request.op === "act") {
        const outcome = JSON.parse(world.apply_ui_command_json(JSON.stringify(request.command)));
        assert.deepEqual(outcome, native[index].outcome);
        assert.equal(outcome.accepted, index !== 3, JSON.stringify(outcome));
        if (index === 3) assert.equal(outcome.reason_code, "TASK_ALREADY_QUEUED");
        if (index === 8) assert.equal(outcome.reason_code, "DEFERRED");
      } else if (request.op === "step_until") {
        const report = JSON.parse(world.advance_to(request.until_ms));
        assert.equal(report.state_hash, native[index].report.state_hash);
      } else {
        const view = JSON.parse(world.view_json());
        assert.equal(view.state_hash, native[index].view.state_hash);
        assert.deepEqual(view.work_queues, native[index].view.work_queues);
        assert.deepEqual(view.pending_job_interruptions, native[index].view.pending_job_interruptions);
        assert.deepEqual(view.worker_decisions, native[index].view.worker_decisions);
        if (index === 2 || index === 6) {
          assert.deepEqual(view.work_queues["w-1"].map((entry) => entry.task_id.order_id),
            index === 2 ? ["ord-1", "ord-2"] : ["ord-2", "ord-1"]);
          assert.equal(view.reservations.length, 0, "pending intentions must not reserve physical resources");
        } else if (index === 9) {
          assert.equal(view.pending_job_interruptions["w-1"], "interrupt_forced");
          assert.equal(view.workers[0].carried_sample, "smp-2");
          assert.equal(view.materials[0].issued_unconsumed, 1);
          const restored = WasmWorld.from_snapshot_json(world.snapshot_json());
          assert.equal(restored.state_hash(), world.state_hash());
          world.free();
          world = restored;
        } else if (index === 11) {
          assert.deepEqual(view.pending_job_interruptions, {});
          assert.equal(view.workers[0].assignment_id, null);
          assert.equal(view.workers[0].carried_sample, null);
          assert.equal(view.materials[0].issued_unconsumed, 0);
          assert.equal(view.materials[0].consumed, 1);
          assert.equal(view.stations.find((station) => station.id === "prep-1").slot_kind, "auto_running");
        } else if (index === 15) {
          assert.equal(view.summary.completed_orders, 2);
          assert.equal(view.summary.lab_settled_and_clean, true);
          assert.equal(view.reservations.length, 0, "successful cleanup must leave no orphaned reservations");
          assert.equal(view.materials[0].total_received,
            view.materials[0].shelf_available_total + view.materials[0].issued_unconsumed
              + view.materials[0].consumed + view.materials[0].scrapped);
        }
      }
    }
  } finally {
    world.free();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("Safe interruption before material pickup releases all reservations in native/WASM", () => {
  const scenario = JSON.parse(readScenario("single_order"));
  scenario.work_selection_mode = "managed";
  scenario.workers[0].start_pos = { x: 3, y: 1 };
  const requests = [
    { op: "act", command: {
      kind: "enqueue_task", worker_id: "w-1",
      task_id: { kind: "advance_order", order_id: "ord-1", stage_index: 0 },
      target_station_id: "prep-1"
    } },
    { op: "act", command: { kind: "interrupt_worker_job", worker_id: "w-1" } },
    { op: "step_until", until_ms: 10_000 },
    { op: "observe" }
  ];
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "pd-job-stop-"));
  const scenarioPath = path.join(tmpDir, "stop.json");
  fs.writeFileSync(scenarioPath, JSON.stringify(scenario));
  const world = new WasmWorld(JSON.stringify(scenario));
  try {
    const responses = execFileSync(resolveCliPath(), ["agent-session", scenarioPath], {
      cwd: repoDir, encoding: "utf8", maxBuffer: 8 * 1024 * 1024,
      input: requests.map((request) => JSON.stringify(request)).join("\n") + "\n"
    }).trim().split("\n").map((line) => JSON.parse(line));
    for (const [index, request] of requests.entries()) {
      assert.equal(responses[index].ok, true);
      if (request.op === "act") {
        const outcome = JSON.parse(world.apply_ui_command_json(JSON.stringify(request.command)));
        assert.deepEqual(outcome, responses[index].outcome);
        assert.equal(outcome.accepted, true);
        assert.equal(outcome.reason_code, "OK");
      } else if (request.op === "step_until") {
        assert.equal(JSON.parse(world.advance_to(request.until_ms)).state_hash, responses[index].report.state_hash);
      } else {
        const view = JSON.parse(world.view_json());
        assert.equal(view.state_hash, responses[index].view.state_hash);
        assert.equal(view.workers[0].assignment_id, null);
        assert.equal(view.workers[0].motion, null, "old arrival event must not resurrect an interrupted job");
        assert.equal(view.materials[0].issued_unconsumed, 0);
        assert.equal(view.materials[0].shelf_reserved, 0);
        assert.equal(view.materials[0].shelf_available_total, scenario.materials[0].initial_stock);
        assert.equal(view.reservations.length, 0);
      }
    }
  } finally {
    world.free();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("Explicit room speeds and sub-second manual stages retain native/WASM timing parity", () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "pd-room-timing-"));
  try {
    for (const [speed, expectedDuration] of [[1000, 100], [50, 2000], [3333, 31]]) {
      const scenario = JSON.parse(readScenario("single_order"));
      scenario.day_cycle = { ms_per_game_hour: 60_000, start_hour: 8, apply_room_speed_effects: true };
      scenario.room_tuning = { dedicated_speed_permille: speed };
      scenario.recipes[0].stages[0].manual_ms = 100;
      scenario.recipes[0].stages[0].auto_ms = null;
      const scenarioJson = JSON.stringify(scenario);
      const scenarioPath = path.join(tmpDir, `speed-${speed}.json`);
      fs.writeFileSync(scenarioPath, scenarioJson);
      const native = execFileSync(resolveCliPath(), ["agent-session", scenarioPath], {
        cwd: repoDir, encoding: "utf8", maxBuffer: 4 * 1024 * 1024,
        input: JSON.stringify({ op: "step_until", until_ms: 4000 }) + "\n"
          + JSON.stringify({ op: "observe" }) + "\n"
      }).trim().split("\n").map((line) => JSON.parse(line));
      assert.ok(native.every((response) => response.ok));
      const world = new WasmWorld(scenarioJson);
      try {
        world.advance_to(4000);
        const view = JSON.parse(world.view_json());
        const station = view.stations.find((station) => station.id === "prep-1");
        assert.equal(station.work_speed_permille, speed);
        assert.equal(station.operation_total_ms, expectedDuration);
        assert.equal(view.state_hash, native[1].view.state_hash);
        assert.equal(native[1].view.stations.find((station) => station.id === "prep-1").operation_total_ms, expectedDuration);
      } finally {
        world.free();
      }
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test("T13/T17 in WASM: chunked advance parity, unsafe time bounds, and transactional corrupt snapshot rejection", () => {
  const scen = readScenario("single_order");
  const wDirect = new WasmWorld(scen);
  wDirect.advance_to(38_000);
  const directHash = wDirect.state_hash();

  const wChunked = new WasmWorld(scen);
  for (let t = 500; t <= 38_000; t += 500) {
    wChunked.advance_to(t);
    JSON.parse(wChunked.view_json());
  }
  assert.equal(wChunked.state_hash(), directHash);

  // Reject invalid JS numbers
  assert.throws(() => wChunked.advance_to(-1));
  assert.throws(() => wChunked.advance_to(Number.NaN));
  assert.throws(() => wChunked.advance_to(12.5));
  assert.throws(() => wChunked.advance_to(9_007_199_254_740_992));

  // Transactional corrupt snapshot import leaves wChunked intact
  const wMid = new WasmWorld(scen);
  wMid.advance_to(10_000);
  const midSnap = JSON.parse(wMid.snapshot_json());
  midSnap.expected_state_hash = "sha256:v1:0000000000000000000000000000000000000000000000000000000000000000";
  assert.throws(() => wMid.import_snapshot_json(JSON.stringify(midSnap)));

  // Original wMid continues cleanly to 38_000 and matches directHash
  wMid.advance_to(38_000);
  assert.equal(wMid.state_hash(), directHash);

  wDirect.free();
  wChunked.free();
  wMid.free();
});

test("T16/T19 in WASM: replay_scenario_json and compare_branches_json match native CLI", () => {
  const faultFixtures = path.join(repoDir, "fixtures", "commands", "fault_recovery.json");
  const branchA = path.join(repoDir, "fixtures", "commands", "branch_a.json");
  const branchB = path.join(repoDir, "fixtures", "commands", "branch_b.json");
  if (!fs.existsSync(faultFixtures) || !fs.existsSync(branchA) || !fs.existsSync(branchB)) {
    return;
  }

  const cliReplay = runCli([
    "replay",
    "scenarios/pd_baseline.json",
    "fixtures/commands/fault_recovery.json",
    "--until-ms",
    "86400000"
  ]);
  const wasmReplay = JSON.parse(
    replay_scenario_json(
      readScenario("pd_baseline"),
      fs.readFileSync(faultFixtures, "utf8"),
      86_400_000
    )
  );
  assert.equal(wasmReplay.final_state_hash, cliReplay.final_state_hash);
  assert.equal(wasmReplay.completed_orders, cliReplay.completed_orders);

  // Build blocked_analysis checkpoint at 7_200_000 in WASM
  const blockedWorld = new WasmWorld(readScenario("blocked_analysis"));
  blockedWorld.advance_to(7_200_000);
  const snapJson = blockedWorld.snapshot_json();
  blockedWorld.free();

  const cmp = JSON.parse(
    compare_branches_json(
      snapJson,
      "branch_a",
      fs.readFileSync(branchA, "utf8"),
      "branch_b",
      fs.readFileSync(branchB, "utf8"),
      86_400_000
    )
  );
  assert.notEqual(cmp.branch_a.final_state_hash, cmp.branch_b.final_state_hash);
  assert.ok(cmp.branch_b.completed_orders >= cmp.branch_a.completed_orders);
});

test("T27: pd_campus_v3 agent_campus_v3_demo.json replay matches native CLI in WASM", () => {
  const agentLogPath = path.join(repoDir, "fixtures", "commands", "agent_campus_v3_demo.json");
  if (!fs.existsSync(agentLogPath)) return;

  const cliReplay = runCli([
    "replay",
    "scenarios/pd_campus_v3.json",
    "fixtures/commands/agent_campus_v3_demo.json",
    "--until-ms",
    "2280000"
  ]);
  const wasmReplay = JSON.parse(
    replay_scenario_json(
      readScenario("pd_campus_v3"),
      fs.readFileSync(agentLogPath, "utf8"),
      2_280_000
    )
  );
  assert.equal(wasmReplay.completed_orders, 8);
  assert.equal(wasmReplay.final_state_hash, cliReplay.final_state_hash);
});
