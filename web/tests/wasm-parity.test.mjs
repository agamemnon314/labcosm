import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import init, { WasmWorld } from "../pkg/sim_wasm.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const repoDir = path.resolve(webDir, "..");
const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
await init({ module_or_path: wasmBytes });

function resolveCliPath() {
  const exe = process.platform === "win32" ? "sim-cli.exe" : "sim-cli";
  const targetDir = process.env.CARGO_TARGET_DIR || path.join(repoDir, "target");
  const releaseBin = path.join(targetDir, "release", exe);
  if (fs.existsSync(releaseBin)) return releaseBin;
  const debugBin = path.join(targetDir, "debug", exe);
  if (fs.existsSync(debugBin)) return debugBin;
  throw new Error(`sim-cli binary not found in ${targetDir}/release or ${targetDir}/debug`);
}

function runCli(args) {
  const cli = resolveCliPath();
  const stdout = execFileSync(cli, args, { cwd: repoDir, encoding: "utf8" });
  return JSON.parse(stdout);
}

test("S1 parity: native sim-cli and sim-wasm match across t=4, t=5, t=20, and duration=7", () => {
  const scenarioJson = fs.readFileSync(
    path.join(repoDir, "scenarios", "s1_manual_check.json"),
    "utf8"
  );

  for (const untilTick of [4, 5, 20]) {
    const cliOut = runCli([
      "run",
      "scenarios/s1_manual_check.json",
      "--start",
      "--until-tick",
      String(untilTick),
    ]);

    const world = new WasmWorld(scenarioJson);
    world.start_manual_check(1, 1, null);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();

    assert.equal(wasmView.now_tick, cliOut.now_tick);
    assert.equal(wasmView.completed_count, cliOut.completed_count);
    assert.deepEqual(wasmView.completions, cliOut.view.completions);
    assert.deepEqual(wasmView.station, cliOut.view.station);
    assert.equal(wasmDigest, cliOut.state_digest);
  }

  for (const untilTick of [6, 7]) {
    const cliOut = runCli([
      "run",
      "scenarios/s1_manual_check.json",
      "--start",
      "--duration-ticks",
      "7",
      "--until-tick",
      String(untilTick),
    ]);

    const world = new WasmWorld(scenarioJson);
    world.start_manual_check(1, 1, 7);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();

    assert.equal(wasmView.completed_count, untilTick === 7 ? 1 : 0);
    assert.equal(wasmView.completed_count, cliOut.completed_count);
    assert.equal(wasmDigest, cliOut.state_digest);
  }
});

test("S2 parity: straight walk (t=8), detour (t=10), and unreachable rejection match between sim-cli and sim-wasm", () => {
  const walkPath = "scenarios/s2_walk_to_station.json";
  const walkJson = fs.readFileSync(path.join(repoDir, walkPath), "utf8");
  for (const untilTick of [2, 3, 7, 8]) {
    const cliOut = runCli(["run", walkPath, "--start", "--until-tick", String(untilTick)]);
    const world = new WasmWorld(walkJson);
    world.start_manual_check(1, 1, null);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();

    assert.equal(wasmView.now_tick, cliOut.now_tick);
    assert.deepEqual(wasmView.worker.pos, cliOut.view.worker.pos);
    assert.equal(wasmView.completed_count, untilTick === 8 ? 1 : 0);
    assert.equal(wasmDigest, cliOut.state_digest);
  }

  const detourPath = "scenarios/s2_detour_obstacle.json";
  const detourJson = fs.readFileSync(path.join(repoDir, detourPath), "utf8");
  for (const untilTick of [3, 5, 9, 10]) {
    const cliOut = runCli(["run", detourPath, "--start", "--until-tick", String(untilTick)]);
    const world = new WasmWorld(detourJson);
    world.start_manual_check(1, 1, null);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();

    assert.equal(wasmView.now_tick, cliOut.now_tick);
    assert.deepEqual(wasmView.worker.pos, cliOut.view.worker.pos);
    assert.equal(wasmView.completed_count, untilTick === 10 ? 1 : 0);
    assert.equal(wasmDigest, cliOut.state_digest);
  }

  const unreachablePath = "scenarios/s2_unreachable.json";
  const unreachableJson = fs.readFileSync(path.join(repoDir, unreachablePath), "utf8");
  const cliUnreach = runCli(["run", unreachablePath, "--start", "--until-tick", "10"]);
  const wasmWorld = new WasmWorld(unreachableJson);
  const wasmOutcome = JSON.parse(wasmWorld.start_manual_check(1, 1, null));
  wasmWorld.advance_to(10);
  const wasmUnreachView = JSON.parse(wasmWorld.view_json());
  const wasmUnreachDigest = wasmWorld.state_digest();
  wasmWorld.free();

  assert.equal(wasmOutcome.status, "rejected");
  assert.equal(wasmOutcome.reason.code, "unreachable_interaction_pos");
  assert.deepEqual(wasmOutcome, cliUnreach.start_outcome);
  assert.equal(wasmUnreachView.station.occupied_by, null);
  assert.equal(wasmUnreachView.completed_count, 0);
  assert.equal(wasmUnreachDigest, cliUnreach.state_digest);
});

test("S3–S6 parity: queue (t=3/8), cancel+replace (t=2/5/7), two-worker contention (t=4/8), and autonomous run (t=2/3/8)", () => {
  // S3 sequential FIFO queue
  const s3Path = "scenarios/s3_sequential_queue.json";
  const s3Json = fs.readFileSync(path.join(repoDir, s3Path), "utf8");
  for (const untilTick of [3, 7, 8]) {
    const cliOut = runCli(["run", s3Path, "--until-tick", String(untilTick)]);
    const world = new WasmWorld(s3Json);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();
    assert.equal(wasmView.completed_count, cliOut.completed_count);
    assert.equal(wasmDigest, cliOut.state_digest);
  }

  // S4 cancel at t=2 + replace + stale cancel at t=3
  const s4Path = "scenarios/s4_cancel_and_replace.json";
  const s4Json = fs.readFileSync(path.join(repoDir, s4Path), "utf8");
  const s4Cmds = [
    { at_tick: 2, cmd: { kind: "cancel_task", task_id: 1 } },
    { at_tick: 2, cmd: { kind: "enqueue_manual_check", station_id: 1, duration_ticks: 5 } },
    { at_tick: 3, cmd: { kind: "cancel_task", task_id: 1 } },
  ];
  const cliS4 = runCli([
    "run",
    s4Path,
    "--commands-json",
    JSON.stringify(s4Cmds),
    "--until-tick",
    "7",
  ]);
  const wasmS4 = new WasmWorld(s4Json);
  const wasmS4Outcomes = [];
  for (const tc of s4Cmds) {
    wasmS4.advance_to(tc.at_tick);
    wasmS4Outcomes.push(JSON.parse(wasmS4.apply_command_json(JSON.stringify(tc.cmd))));
  }
  wasmS4.advance_to(7);
  const wasmS4View = JSON.parse(wasmS4.view_json());
  const wasmS4Digest = wasmS4.state_digest();
  wasmS4.free();
  assert.deepEqual(wasmS4Outcomes, cliS4.command_outcomes);
  assert.equal(wasmS4View.cancelled_count, 1);
  assert.equal(wasmS4View.completed_count, 0); // walks 1 step from (3,1) to (4,1) [2,3) + 5 work [3,8)
  assert.equal(wasmS4Digest, cliS4.state_digest);

  // S5 two workers contention
  const s5Path = "scenarios/s5_two_workers_contention.json";
  const s5Json = fs.readFileSync(path.join(repoDir, s5Path), "utf8");
  for (const untilTick of [2, 4, 8]) {
    const cliOut = runCli(["run", s5Path, "--until-tick", String(untilTick)]);
    const world = new WasmWorld(s5Json);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();
    assert.equal(wasmView.completed_count, cliOut.completed_count);
    assert.equal(wasmDigest, cliOut.state_digest);
  }

  // S6 autonomous run + mid-auto cancel rejection parity
  const s6Path = "scenarios/s6_autonomous_check.json";
  const s6Json = fs.readFileSync(path.join(repoDir, s6Path), "utf8");
  const s6Cmds = [{ at_tick: 3, cmd: { kind: "cancel_task", task_id: 1 } }];
  for (const untilTick of [2, 5, 8]) {
    const cliOut = runCli([
      "run",
      s6Path,
      "--commands-json",
      untilTick >= 3 ? JSON.stringify(s6Cmds) : "[]",
      "--until-tick",
      String(untilTick),
    ]);
    const world = new WasmWorld(s6Json);
    if (untilTick >= 3) {
      world.advance_to(3);
      const cancelOutcome = JSON.parse(
        world.apply_command_json(JSON.stringify(s6Cmds[0].cmd))
      );
      assert.equal(cancelOutcome.status, "rejected");
      assert.equal(cancelOutcome.reason.code, "autonomous_run_not_interruptible");
      assert.deepEqual(cancelOutcome, cliOut.command_outcomes[0]);
    }
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    const wasmDigest = world.state_digest();
    world.free();
    assert.equal(wasmView.completed_count, untilTick === 8 ? 1 : 0);
    assert.equal(wasmDigest, cliOut.state_digest);
  }
});

test("S7–S16 parity: snapshots, workflows, material flow, airlocks and gowning match the native CLI", () => {
  // S7 mid-run save & load parity
  const s7Path = "scenarios/s7_save_restore.json";
  const s7Json = fs.readFileSync(path.join(repoDir, s7Path), "utf8");
  const snapFile = path.join(webDir, ".tmp_s7_snap.json");
  try {
    runCli(["run", s7Path, "--until-tick", "4", "--save-snapshot", snapFile]);
    const cliS7Restored = runCli(["run", "--load-snapshot", snapFile, "--until-tick", "20"]);
    const wasmCont = new WasmWorld(s7Json);
    wasmCont.advance_to(4);
    const wasmSnap = wasmCont.save_snapshot_json();
    const wasmRestored = WasmWorld.load_snapshot_json(wasmSnap);
    wasmRestored.advance_to(20);
    assert.equal(wasmRestored.state_digest(), cliS7Restored.state_digest);
    wasmCont.advance_to(20);
    assert.equal(wasmRestored.state_digest(), wasmCont.state_digest());
    wasmCont.free();
    wasmRestored.free();
  } finally {
    fs.rmSync(snapFile, { force: true });
  }

  // S8 physical sample lifecycle parity
  const s8Path = "scenarios/s8_sample_lifecycle.json";
  const s8Json = fs.readFileSync(path.join(repoDir, s8Path), "utf8");
  for (const untilTick of [4, 9, 13]) {
    const cliOut = runCli(["run", s8Path, "--until-tick", String(untilTick)]);
    const world = new WasmWorld(s8Json);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    assert.deepEqual(wasmView.samples[0].location, cliOut.view.samples[0].location);
    assert.equal(world.state_digest(), cliOut.state_digest);
    world.free();
  }

  // S9 reagent consumables + restock parity
  const s9Path = "scenarios/s9_reagent_consumables.json";
  const s9Json = fs.readFileSync(path.join(repoDir, s9Path), "utf8");
  const s9Cmds = [{ at_tick: 40, cmd: { kind: "restock_reagent", amount: 1 } }];
  const cliS9 = runCli([
    "run",
    s9Path,
    "--commands-json",
    JSON.stringify(s9Cmds),
    "--until-tick",
    "75",
  ]);
  const wasmS9 = new WasmWorld(s9Json);
  wasmS9.advance_to(40);
  const blockedView = JSON.parse(wasmS9.view_json());
  assert.equal(blockedView.completed_count, 2);
  assert.equal(blockedView.reagent.total_consumed, 2);
  wasmS9.apply_command_json(JSON.stringify(s9Cmds[0].cmd));
  wasmS9.advance_to(75);
  const endS9View = JSON.parse(wasmS9.view_json());
  assert.equal(endS9View.completed_count, 3);
  assert.equal(endS9View.reagent.total_consumed, 3);
  assert.equal(wasmS9.state_digest(), cliS9.state_digest);
  wasmS9.free();

  // S10 two-station backpressure & cascade unblock parity
  const s10Path = "scenarios/s10_downstream_backpressure.json";
  const s10Json = fs.readFileSync(path.join(repoDir, s10Path), "utf8");
  for (const untilTick of [9, 45]) {
    const cliOut = runCli(["run", s10Path, "--until-tick", String(untilTick)]);
    const world = new WasmWorld(s10Json);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    assert.equal(wasmView.stations.length, 2);
    if (untilTick === 9) {
      assert.ok(wasmView.task_blocks.length >= 2);
    } else {
      assert.equal(wasmView.completed_count, 5);
    }
    assert.equal(world.state_digest(), cliOut.state_digest);
    world.free();
  }

  // S10.2 complex detour lab parity (midpoint t=18 + full 12-task completion)
  const s10LabPath = "scenarios/s10_complex_detour_lab.json";
  const s10LabJson = fs.readFileSync(path.join(repoDir, s10LabPath), "utf8");
  for (const untilTick of [18, 800]) {
    const cliOut = runCli(["run", s10LabPath, "--until-tick", String(untilTick)]);
    const world = new WasmWorld(s10LabJson);
    world.advance_to(untilTick);
    const wasmView = JSON.parse(world.view_json());
    assert.equal(wasmView.workers.length, 4);
    assert.equal(wasmView.stations.length, 4);
    if (untilTick === 800) {
      assert.equal(wasmView.completed_count, 12);
    }
    assert.equal(world.state_digest(), cliOut.state_digest);
    world.free();
  }

  // S13 5M1E catalog + multi-cell station + multi-spot coop parity (incl. WasmWorld.default_s13())
  const s13Path = "scenarios/s13_multicell_bioreactor_lab.json";
  const s13Json = fs.readFileSync(path.join(repoDir, s13Path), "utf8");
  for (const untilTick of [7, 15, 80]) {
    const cliOut = runCli(["run", s13Path, "--until-tick", String(untilTick)]);
    const fromJson = new WasmWorld(s13Json);
    const fromDefault = WasmWorld.default_s13();
    for (const world of [fromJson, fromDefault]) {
      world.advance_to(untilTick);
      const wasmView = JSON.parse(world.view_json());
      assert.equal(wasmView.stations[0].archetype, "bioreactor");
      assert.deepEqual(wasmView.stations[0].footprint_size, { width: 2, height: 2 });
      assert.deepEqual(wasmView.stations[0].extra_interaction_pos, [{ x: 4, y: 4 }]);
      assert.equal(wasmView.workers[0].role, "process_engineer");
      assert.equal(wasmView.samples[0].container, "well_plate96");
      assert.equal(world.state_digest(), cliOut.state_digest);
      world.free();
    }
  }

  // S14 multi-room partition, airlock dwell, and cleanliness sanitization parity (incl. WasmWorld.default_s14())
  const s14Path = "scenarios/s14_cleanroom_airlock_lab.json";
  const s14Json = fs.readFileSync(path.join(repoDir, s14Path), "utf8");
  for (const untilTick of [8, 12, 55]) {
    const cliOut = runCli(["run", s14Path, "--until-tick", String(untilTick)]);
    const fromJson = new WasmWorld(s14Json);
    const fromDefault = WasmWorld.default_s14();
    for (const world of [fromJson, fromDefault]) {
      world.advance_to(untilTick);
      const wasmView = JSON.parse(world.view_json());
      assert.equal(wasmView.rooms.length, 4);
      assert.equal(wasmView.doors.length, 3);
      if (untilTick === 8) {
        assert.equal(wasmView.rooms[0].cleanliness_permille, 750);
        assert.equal(wasmView.workers[1].airlock_ticks_left, 2);
      } else if (untilTick === 55) {
        assert.equal(wasmView.completed_count, 7);
        assert.ok(wasmView.rooms[0].cleanliness_permille >= 800);
      }
      assert.equal(world.state_digest(), cliOut.state_digest);
      world.free();
    }
  }

  // S15 cold-chain thermal exposure + SopDef/BatchOrderDef instantiation parity (incl. WasmWorld.default_s15())
  const s15Path = "scenarios/s15_cold_chain_and_sop_lab.json";
  const s15Json = fs.readFileSync(path.join(repoDir, s15Path), "utf8");
  for (const untilTick of [32, 75, 115, 116]) {
    const cliOut = runCli(["run", s15Path, "--until-tick", String(untilTick)]);
    const fromJson = new WasmWorld(s15Json);
    const fromDefault = WasmWorld.default_s15();
    for (const world of [fromJson, fromDefault]) {
      world.advance_to(untilTick);
      const wasmView = JSON.parse(world.view_json());
      assert.equal(wasmView.sops.length, 1);
      assert.equal(wasmView.batch_orders.length, 2);
      if (untilTick === 75) {
        assert.ok(wasmView.samples[1].ambient_exposure_ticks > 0);
      } else if (untilTick === 115) {
        // The second arrival queues at the shared airlock. Completion is one tick later.
        assert.equal(wasmView.completed_count, 9);
      } else if (untilTick === 116) {
        assert.equal(wasmView.completed_count, 10);
        assert.equal(wasmView.completions.at(-1).completed_tick, 116);
        assert.ok(wasmView.samples.every((s) => !s.thermally_compromised));
      }
      assert.equal(world.state_digest(), cliOut.state_digest);
      world.free();
    }
  }

  // S16 cleanroom gowning dwell & piecewise fatigue / rest-room hysteresis parity (incl. WasmWorld.default_s16())
  const s16Path = "scenarios/s16_gowning_and_fatigue_lab.json";
  const s16Json = fs.readFileSync(path.join(repoDir, s16Path), "utf8");
  for (const untilTick of [7, 10, 11, 30, 180]) {
    const cliOut = runCli(["run", s16Path, "--until-tick", String(untilTick)]);
    const fromJson = new WasmWorld(s16Json);
    const fromDefault = WasmWorld.default_s16();
    for (const world of [fromJson, fromDefault]) {
      world.advance_to(untilTick);
      const wasmView = JSON.parse(world.view_json());
      assert.equal(wasmView.workers[0].has_ergonomics, true);
      if (untilTick === 7 || untilTick === 10) {
        const worker = wasmView.workers[0];
        assert.equal(worker.gown ?? "lab_coat", "lab_coat");
        assert.equal(worker.gown_transition.target, "sterile_suit_b");
        assert.equal(worker.gowning_ticks_left, 11 - untilTick);
      } else if (untilTick === 11) {
        assert.equal(wasmView.workers[0].gown, "sterile_suit_b");
        assert.equal(wasmView.workers[0].gowning_ticks_left ?? 0, 0);
      } else if (untilTick === 30) {
        assert.equal(wasmView.workers[0].recovering_fatigue, true);
        assert.equal(wasmView.workers[0].fatigue_permille, 835);
      } else if (untilTick === 180) {
        assert.equal(wasmView.completed_count, 10);
        assert.ok(wasmView.samples.every((s) => !s.thermally_compromised));
      }
      assert.equal(world.state_digest(), cliOut.state_digest);
      world.free();
    }
  }
});

test("S17 native CLI, physical-only WASM and attached world agree for 12 ticks, including t=6 restore", () => {
  const scene = fs.readFileSync(path.join(repoDir, "scenarios", "s17_physical.json"), "utf8");
  let physical = WasmWorld.physical_only(scene);
  const attached = new WasmWorld(scene);
  const operator = { worker_id: 1 };
  const sample = { ...operator, sample_id: 1 };
  const actions = new Map([
    [0, { kind: "pickup_sample", ...sample, slot_id: 1 }],
    [1, { kind: "move_worker", ...operator, destination: { x: 3, y: 3 } }],
    [3, { kind: "load_chamber", ...sample, station_id: 1 }],
    [5, { kind: "start_process", station_id: 1, process_id: 1 }],
    [8, { kind: "unload_chamber", ...sample, station_id: 1 }],
    [9, { kind: "move_worker", ...operator, destination: { x: 1, y: 3 } }],
    [11, { kind: "place_sample", ...sample, slot_id: 1 }],
  ]);
  const commands = [];
  const checkNative = (tick) => {
    const native = runCli(["run", "scenarios/s17_physical.json", "--physical-only",
      "--commands-json", JSON.stringify(commands), "--until-tick", String(tick)]);
    assert.equal(physical.state_digest(), native.state_digest, "native digest t=" + tick);
    assert.deepEqual(JSON.parse(physical.view_json()), native.view, "native view t=" + tick);
  };
  try {
    checkNative(0);
    for (let tick = 0; tick < 12; tick++) {
      const action = actions.get(tick);
      if (action) {
        const cmd = JSON.stringify({ kind: "submit_action", action });
        commands.push({ at_tick: tick, cmd: JSON.parse(cmd) });
        const result = physical.apply_command_json(cmd);
        assert.notEqual(JSON.parse(result).status, "rejected", result);
        assert.equal(result, attached.apply_command_json(cmd));
      }
      physical.step_tick();
      attached.step_tick();
      if (tick === 5) {
        const snapshot = physical.save_snapshot_json();
        const { world } = JSON.parse(snapshot);
        for (const key of ["tasks", "dispatch_policy", "workflow", "workflow_runtime"]) assert.ok(!(key in world));
        const restored = WasmWorld.load_snapshot_json(snapshot);
        physical.free();
        physical = restored;
      }
      checkNative(tick + 1);
      const pv = JSON.parse(physical.view_json());
      const av = JSON.parse(attached.view_json());
      assert.equal(pv.has_workflow, false);
      assert.notEqual(av.has_workflow, false);
      delete pv.has_workflow;
      delete av.has_workflow;
      assert.deepEqual(pv, av);
    }
    const view = JSON.parse(physical.view_json());
    assert.equal(view.storage_slots[0].occupant, 1);
    assert.deepEqual(view.samples[0].completed_stations, [1]);
  } finally {
    physical.free();
    attached.free();
  }
});


test("S17.8 delayed settlement releases the operator and the station on native and WASM", () => {
  const scenario = JSON.parse(fs.readFileSync(path.join(repoDir, "scenarios/s17_physical.json"), "utf8"));
  scenario.task_graph = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures/s178-order.json"), "utf8"));
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "pd-s178-"));
  const filename = path.join(directory, "scenario.json");
  const json = JSON.stringify(scenario);
  const world = new WasmWorld(json);
  try {
    fs.writeFileSync(filename, json);
    for (const tick of [8, 9, 12, 15, 16]) {
      const native = runCli(["run", filename, "--until-tick", String(tick)]);
      world.advance_to(tick);
      const view = JSON.parse(world.view_json());
      assert.equal(world.state_digest(), native.state_digest);
      assert.deepEqual(view.tasks, native.view.tasks);
      const status = view.tasks.find(t => t.id === 1).status;
      if (tick === 12 || tick === 15) {
        assert.equal(status.state, "holding_for_end_gate");
        assert.equal(view.storage_slots[0].occupant, 1);
        assert.equal(view.worker.busy, false);
        assert.equal(view.station.is_busy, false);
        assert.equal(view.reservations.length, 0);
      }
      if (tick === 16) assert.equal(status.completed_tick, 16);
    }
  } finally {
    world.free();
    fs.rmSync(filename, { force: true });
    fs.rmdirSync(directory);
  }
});

test("S20 checked operations, interlocked passage and passive exposure survive native/WASM restore", () => {
  const scenePath = "scenarios/demos/s20_facilities.json";
  const scene = fs.readFileSync(path.join(repoDir, scenePath), "utf8");
  const script = JSON.parse(fs.readFileSync(path.join(repoDir, "scenarios/demos/s20_commands.json"), "utf8"));
  let world = WasmWorld.physical_only(scene);
  try {
    for (let tick = 0; tick <= 10; tick++) {
      for (const entry of script.filter(e => e.at_tick === tick)) {
        const outcome = JSON.parse(world.apply_command_json(JSON.stringify(entry.cmd)));
        assert.ok(typeof outcome.status === "string" && outcome.status !== "rejected", JSON.stringify(outcome));
      }
      const before = script.filter(e => e.at_tick <= tick);
      const cli = runCli(["run", scenePath, "--physical-only", "--commands-json", JSON.stringify(before), "--until-tick", String(tick)]);
      assert.deepEqual(JSON.parse(world.view_json()), cli.view);
      assert.equal(world.state_digest(), cli.state_digest);
      if (tick === 4 || tick === 6) {
        const restored = WasmWorld.load_snapshot_json(world.save_snapshot_json());
        world.free(); world = restored;
      }
      if (tick < 10) world.step_tick();
    }
  } finally { world.free(); }
});

test("S21.1 physical production and administrative confirmation match the native runner", () => {
  const file = "scenarios/demos/s21_1_effect_boundary.json";
  const w = new WasmWorld(fs.readFileSync(path.join(repoDir, file), "utf8"));
  try {
    for (const tick of [3, 4, 5, 8]) {
      w.advance_to(tick);
      const v = JSON.parse(w.view_json());
      const native = runCli(["run", file, "--until-tick", String(tick)]);
      assert.deepEqual(v, native.view);
      assert.equal(w.state_digest(), native.state_digest);
      assert.equal(v.reagent_catalog[0].total_produced, tick < 4 ? 0 : 1);
    }
  } finally { w.free(); }
});

// The CLI replays exactly the inputs given to WASM, including same-tick operations.
function comparePhysicalReplay(file, script, checkpoints) {
  let world = WasmWorld.physical_only(fs.readFileSync(path.join(repoDir, file), "utf8"));
  try {
    for (let tick = 0; tick <= checkpoints.at(-1); tick++) {
      for (const entry of script.filter(e => e.at_tick === tick)) {
        const outcome = JSON.parse(world.apply_command_json(JSON.stringify(entry.cmd)));
        assert.notEqual(outcome.status, "rejected", JSON.stringify(outcome));
      }
      if (checkpoints.includes(tick)) {
        const applied = script.filter(e => e.at_tick <= tick);
        const cli = runCli(["run", file, "--physical-only", "--commands-json",
          JSON.stringify(applied), "--until-tick", String(tick)]);
        assert.deepEqual(JSON.parse(world.view_json()), cli.view);
        assert.equal(world.state_digest(), cli.state_digest);
        const restored = WasmWorld.load_snapshot_json(world.save_snapshot_json());
        world.free();
        world = restored;
      }
      if (tick < checkpoints.at(-1)) world.step_tick();
    }
    return JSON.parse(world.view_json());
  } finally { world.free(); }
}
const submit = (at_tick, action) => ({at_tick, cmd: {kind: "submit_action", action}});
const disturb = (at_tick, intervention) => ({at_tick, cmd: {kind: "apply_intervention", intervention}});
const pickup = (tick, id) => submit(tick, {kind: "pickup_sample", worker_id: 1, sample_id: id, slot_id: id});
const supply = (tick, available) => disturb(tick, {kind: "set_station_supply", station_id: 1, available});
test("S21.2 local movement, interruption and equipment fault survive cross-runtime restore", () => {
  const script = [pickup(0,1), disturb(1,{kind:"fault_station",station_id:1}),
    submit(1,{kind:"move_worker",worker_id:1,destination:{x:4,y:3}}),
    {at_tick:2,cmd:{kind:"worker_control",worker_id:1,request:{kind:"stop",job_id:2}}}];
  comparePhysicalReplay("scenarios/demos/s21_2_local_recovery.json",script,[0,1,2,3]);
});
test("S22 destructive readings agree through withdrawal, interrupted protection and publication", () => {
  const bench = (tick, station_id, operation) => submit(tick,{kind:"bench",worker_id:1,station_id,operation});
  const split = (tick,destination) => bench(tick,1,{kind:"aliquot",source:1,portion:1,destination,units:4});
  const measure = (tick,carrier) => bench(tick,2,{kind:"measure",carrier,portion:carrier});
  const script = [pickup(0,1),pickup(1,2),pickup(2,3),split(3,2),split(5,3),
    supply(7,false),measure(10,2),measure(12,3)];
  const v = comparePhysicalReplay("scenarios/demos/s22_quantities.json",script,[4,7,11,12,14]);
  assert.deepEqual(v.quantities.readings.map(r => r.value),[97,100]);
});
test("S23 thermal progress and restored chamber custody agree across runtimes", () => {
  const script = [pickup(0,1),submit(1,{kind:"load_chamber",worker_id:1,sample_id:1,station_id:1}),
    submit(2,{kind:"start_process",station_id:1,process_id:1}),supply(6,false),supply(7,true),
    submit(12,{kind:"unload_chamber",worker_id:1,sample_id:1,station_id:1})];
  comparePhysicalReplay("scenarios/demos/s23_thermal.json",script,[2,6,7,10,12,13]);
});
