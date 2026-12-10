import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const repoDir = path.resolve(webDir, "..");

test("S1 WasmLoadError: loadWasmKernel throws explicit WasmLoadError when WASM module fails", async () => {
  const { loadWasmKernel, WasmLoadError } = await import("../src/world-client.ts");

  await assert.rejects(
    async () => {
      await loadWasmKernel("../pkg/nonexistent_module.js");
    },
    (err) => err instanceof WasmLoadError && err.message.includes("无法加载真实 Rust/WASM 仿真内核")
  );
});

test("S1 WorldClient: completes 5-tick check once and frees worker/station", async () => {
  const { loadWasmKernel, WorldClient } = await import("../src/world-client.ts");

  const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
  const bindings = await loadWasmKernel("../pkg/sim_wasm.js", wasmBytes);
  const scenarioJson = fs.readFileSync(
    path.join(repoDir, "scenarios", "s1_manual_check.json"),
    "utf8"
  );

  const client = new WorldClient(bindings, scenarioJson);
  assert.equal(client.view.now_tick, 0);
  assert.equal(client.view.completed_count, 0);

  const started = client.startManualCheck(1, 1);
  assert.equal(started.status, "accepted");
  assert.equal(client.view.worker.busy, true);
  assert.notEqual(client.view.station.occupied_by, null);

  client.advanceTo(4);
  assert.equal(client.view.completed_count, 0);
  assert.equal(client.view.worker.ticks_remaining, 1);

  client.advanceTo(5);
  assert.equal(client.view.completed_count, 1);
  assert.equal(client.view.worker.busy, false);
  assert.equal(client.view.station.occupied_by, null);

  client.advanceTo(20);
  assert.equal(client.view.completed_count, 1);

  client.dispose();
});

test("S2 WorldClient: walks 3 steps to t=3, checks to t=8, and rejects unreachable with zero occupancy", async () => {
  const { loadWasmKernel, WorldClient } = await import("../src/world-client.ts");

  const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
  const bindings = await loadWasmKernel("../pkg/sim_wasm.js", wasmBytes);
  const s2Json = fs.readFileSync(
    path.join(repoDir, "scenarios", "s2_walk_to_station.json"),
    "utf8"
  );

  const client = new WorldClient(bindings, s2Json);
  const start = client.startManualCheck(1, 1);
  assert.equal(start.status, "accepted");
  assert.equal(start.expected_end_tick, 8);
  assert.equal(client.view.worker.moving, true);

  client.advanceTo(3);
  assert.deepEqual(client.view.worker.pos, { x: 4, y: 1 });
  assert.equal(client.view.worker.moving, false);
  assert.equal(client.view.worker.ticks_remaining, 5);
  assert.equal(client.view.completed_count, 0);

  client.advanceTo(7);
  assert.equal(client.view.completed_count, 0);

  client.advanceTo(8);
  assert.equal(client.view.completed_count, 1);
  assert.equal(client.view.completions[0].walk_ticks, 3);
  assert.equal(client.view.station.occupied_by, null);
  client.dispose();

  const unreachJson = fs.readFileSync(
    path.join(repoDir, "scenarios", "s2_unreachable.json"),
    "utf8"
  );
  const uClient = new WorldClient(bindings, unreachJson);
  const uRes = uClient.startManualCheck(1, 1);
  assert.equal(uRes.status, "rejected");
  assert.equal(uRes.reason.code, "unreachable_interaction_pos");
  assert.equal(uClient.view.station.occupied_by, null);
  uClient.dispose();
});

test("S6 WorldClient: releases worker at t=2, rejects cancel in [2,8), and completes autonomous run at t=8", async () => {
  const { loadWasmKernel, WorldClient } = await import("../src/world-client.ts");

  const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
  const bindings = await loadWasmKernel("../pkg/sim_wasm.js", wasmBytes);
  const s6Json = fs.readFileSync(
    path.join(repoDir, "scenarios", "s6_autonomous_check.json"),
    "utf8"
  );

  const client = new WorldClient(bindings, s6Json);
  client.advanceTo(2);
  assert.equal(client.view.worker.busy, false);
  assert.equal(client.view.station.is_busy, true);
  assert.equal(client.view.station.autonomous?.ticks_remaining, 6);

  client.advanceTo(3);
  const rej = client.applyCommand({ kind: "cancel_task", task_id: 1 });
  assert.equal(rej.status, "rejected");
  if (rej.status === "rejected") {
    assert.equal(rej.reason.code, "autonomous_run_not_interruptible");
  }

  client.advanceTo(8);
  assert.equal(client.view.completed_count, 1);
  assert.equal(client.view.station.is_busy, false);
  assert.equal(client.view.completions[0].auto_ticks, 6);
  client.dispose();
});

test("UI4 WorldClient: default_s17/default_s20 physical-only constructors, submitAction, applyIntervention, and physical_events", async () => {
  const { loadWasmKernel, WorldClient } = await import("../src/world-client.ts");

  const wasmBytes = fs.readFileSync(path.join(webDir, "pkg", "sim_wasm_bg.wasm"));
  const bindings = await loadWasmKernel("../pkg/sim_wasm.js", wasmBytes);

  const s17 = WorldClient.fromDefaultS17(bindings);
  assert.equal(s17.view.has_workflow, false);
  const moved = s17.submitAction({
    kind: "move_worker",
    worker_id: s17.view.worker.id,
    destination: s17.view.station.interaction_pos,
  });
  assert.equal(moved.status, "accepted");
  s17.dispose();

  const s20 = WorldClient.fromDefaultS20(bindings);
  assert.equal(s20.view.has_workflow, false);
  assert.equal(s20.view.storage_slots?.[0]?.room_supplied ?? false, false);
  assert.equal(s20.view.storage_slots?.[1]?.room_supplied, true);
  const out = s20.applyIntervention({
    kind: "set_station_supply",
    station_id: 4,
    available: false,
  });
  assert.notEqual(out.status, "rejected");
  assert.ok((s20.view.physical_events?.length ?? 0) >= 1);
  s20.dispose();
});
