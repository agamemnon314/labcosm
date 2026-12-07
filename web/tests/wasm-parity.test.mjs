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
  // 1. Straight 3-step walk -> arrives t=3, completes t=8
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

  // 2. Detour 5-step walk -> arrives t=5, completes t=10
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

  // 3. Unreachable interaction cell -> Rejected with zero leaked occupancy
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
