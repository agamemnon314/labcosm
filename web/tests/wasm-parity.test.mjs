import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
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
  const releaseBin = path.join(repoDir, "target", "release", exe);
  if (fs.existsSync(releaseBin)) return releaseBin;
  const debugBin = path.join(repoDir, "target", "debug", exe);
  if (fs.existsSync(debugBin)) return debugBin;
  throw new Error("sim-cli binary not found in target/release or target/debug");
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
