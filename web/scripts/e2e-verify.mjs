import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const distDir = path.join(webDir, "dist");

if (!fs.existsSync(path.join(distDir, "index.html"))) {
  throw new Error("Missing web/dist/index.html. Run `npm --prefix web run build` first.");
}

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
  ".ttf": "font/ttf"
};

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
  const fullPath = path.resolve(distDir, rel);
  if (!fullPath.startsWith(distDir) || !fs.existsSync(fullPath)) {
    res.writeHead(404);
    res.end("Not Found");
    return;
  }
  const ext = path.extname(fullPath);
  res.writeHead(200, { "Content-Type": MIME[ext] || "application/octet-stream" });
  fs.createReadStream(fullPath).pipe(res);
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const addr = server.address();
const baseUrl = `http://127.0.0.1:${addr.port}`;

try {
  // 1. Verify static bundle HTTP serving & MIME types (including application/wasm & WebGL2 host)
  const checks = [
    ["/", "text/html"],
    ["/src/main.js", "application/javascript"],
    ["/src/styles.css", "text/css"],
    ["/pkg/sim_wasm.js", "application/javascript"],
    ["/pkg/sim_wasm_bg.wasm", "application/wasm"],
    ["/pkg_app/sim_app.js", "application/javascript"],
    ["/pkg_app/sim_app_bg.wasm", "application/wasm"],
    ["/scenarios/pd_campus_v3.json", "application/json"],
    ["/scenarios/pd_campus_autonomous.json", "application/json"],
    ["/scenarios/pd_baseline.json", "application/json"],
    ["/scenarios/blocked_analysis.json", "application/json"]
  ];
  if (fs.existsSync(path.join(distDir, "fonts", "cjk-ui.ttf"))) {
    checks.push(["/fonts/cjk-ui.ttf", "font/ttf"]);
  }

  for (const [p, expectedMime] of checks) {
    const r = await fetch(`${baseUrl}${p}`);
    assert.equal(r.status, 200, `GET ${p} returned ${r.status}`);
    const ct = r.headers.get("content-type") || "";
    assert.ok(ct.includes(expectedMime), `GET ${p} content-type ${ct} missing ${expectedMime}`);
  }

  // 2. Verify offline self-containment & thin host invariant (no remote CDN URLs, no legacy <select> UI)
  const html = fs.readFileSync(path.join(distDir, "index.html"), "utf8");
  assert.ok(!/https?:\/\//i.test(html), "dist/index.html must not contain remote URLs");
  assert.ok(!/<select[\s>]/i.test(html), "dist/index.html must not contain duplicate HTML <select> controls");
  const mainJs = fs.readFileSync(path.join(distDir, "src", "main.js"), "utf8");
  assert.ok(!/https?:\/\//i.test(mainJs), "dist/src/main.js must not contain remote URLs");

  // 3. Execute Section 12.1 4-step workflow via compiled dist/src/world-client.js + dist/pkg/sim_wasm.js
  const initMod = await import(new URL("../dist/pkg/sim_wasm.js", import.meta.url).href);
  const wasmBytes = fs.readFileSync(path.join(distDir, "pkg", "sim_wasm_bg.wasm"));
  await initMod.default({ module_or_path: wasmBytes });
  const { WorldClient } = await import(
    new URL("../dist/src/world-client.js", import.meta.url).href
  );

  const bindings = {
    WasmWorld: initMod.WasmWorld,
    compare_branches_json: initMod.compare_branches_json,
    replay_scenario_json: initMod.replay_scenario_json
  };

  // Step 1: Load pd_baseline and advance
  const pdBaseline = fs.readFileSync(path.join(distDir, "scenarios", "pd_baseline.json"), "utf8");
  const client = new WorldClient(bindings, pdBaseline);
  assert.equal(client.view.summary.total_orders, 6);
  client.advanceTo(95_000);
  assert.ok(client.view.stations.some((s) => s.slot_kind === "auto_running" || s.slot_kind === "output_ready"));

  // Step 2: Load blocked_analysis and advance to upstream saturation
  const blocked = fs.readFileSync(path.join(distDir, "scenarios", "blocked_analysis.json"), "utf8");
  client.loadScenario(blocked);
  client.advanceTo(7_200_000);
  assert.equal(client.view.summary.completed_orders, 0);
  assert.ok(client.view.waiting_reasons.length > 0);
  assert.equal(client.advanceNextEvent(), null);

  // Step 3: Save snapshot, enable 1 analyzer, compare 1 vs 2 analyzers
  const snap = client.saveSnapshot("2h-blocked");
  const cmp = client.compareBranches(
    snap.snapshot_json,
    "1台分析仪",
    [{ sim_time_ms: snap.now_ms, command: { kind: "set_station_active", station_id: "ana-1", active: true } }],
    "2台分析仪",
    [
      { sim_time_ms: snap.now_ms, command: { kind: "set_station_active", station_id: "ana-1", active: true } },
      { sim_time_ms: snap.now_ms, command: { kind: "set_station_active", station_id: "ana-2", active: true } }
    ],
    snap.now_ms + 79_200_000
  );
  assert.equal(cmp.branch_a.completed_orders, 6);
  assert.equal(cmp.branch_b.completed_orders, 6);
  assert.notEqual(cmp.branch_a.final_state_hash, cmp.branch_b.final_state_hash);

  // Step 4: Fault countdown vs operation countdown separation + transactional bad snapshot rejection
  client.loadScenario(pdBaseline);
  client.advanceTo(40_000);
  const inj = client.applyCommand({
    kind: "inject_fault",
    station_id: "prep-1",
    auto_repair_after_ms: 20_000,
    reason: "E2E故障验证"
  });
  assert.equal(inj.accepted, true);
  const prepFaulted = client.view.stations.find((s) => s.id === "prep-1");
  assert.equal(prepFaulted.faulted, true);
  assert.equal(prepFaulted.fault_repair_remaining_ms, 20_000);
  assert.ok(prepFaulted.operation_remaining_ms > 0);

  const hashBeforeBadImport = client.stateHash();
  assert.throws(() => client.importSnapshotJson("{not-valid-snapshot"));
  assert.equal(client.stateHash(), hashBeforeBadImport);

  // Step 5: exercise the actual compiled client queue/interrupt/snapshot API.
  const queued = JSON.parse(fs.readFileSync(path.join(distDir, "scenarios", "single_order.json"), "utf8"));
  queued.work_selection_mode = "managed";
  queued.materials[0].initial_stock = 0;
  queued.initial_orders.push({ ...queued.initial_orders[0], order_code: "e2e-queued-order" });
  client.loadScenario(JSON.stringify(queued));
  for (const orderId of ["ord-1", "ord-2"]) {
    assert.equal(client.applyCommand({
      kind: "enqueue_task", worker_id: "w-1",
      task_id: { kind: "advance_order", order_id: orderId, stage_index: 0 },
      target_station_id: "prep-1"
    }).accepted, true);
  }
  assert.equal(client.view.work_queues["w-1"].length, 2);
  assert.equal(client.view.reservations.length, 0);
  const queueSnapshot = client.saveSnapshot("queued-work");
  const parsedQueueSnapshot = JSON.parse(queueSnapshot.snapshot_json);
  assert.equal(parsedQueueSnapshot.schema_version, "pd-world-snapshot-v2");
  assert.equal(parsedQueueSnapshot.engine_semantics_version, "0.3.0");
  const incompatible = { ...parsedQueueSnapshot, schema_version: "pd-world-snapshot-v1", engine_semantics_version: "0.2.0" };
  assert.throws(() => client.importSnapshotJson(JSON.stringify(incompatible)));
  assert.equal(client.stateHash(), queueSnapshot.state_hash);
  client.importSnapshotJson(queueSnapshot.snapshot_json);
  assert.equal(client.view.work_queues["w-1"].length, 2);
  assert.equal(client.applyCommand({
    kind: "restock_material", material_id: "prep_kit", quantity: 2
  }).accepted, true);
  const interrupt = client.applyCommand({ kind: "interrupt_worker_job", worker_id: "w-1" });
  assert.equal(interrupt.accepted, true);
  assert.equal(interrupt.reason_code, "DEFERRED");
  assert.equal(client.view.pending_job_interruptions["w-1"], "interrupt_forced");
  assert.notEqual(client.view.workers[0].carried_sample, null);
  assert.equal(client.applyCommand({ kind: "clear_worker_directive", worker_id: "w-1" }).accepted, true);
  assert.notEqual(client.view.workers[0].assignment_id, null, "clearing pending work must preserve the current physical job");
  assert.equal(client.applyCommand({ kind: "set_work_selection_mode", mode: "autonomous" }).accepted, true);
  client.advanceTo(160_000);
  assert.equal(client.view.summary.completed_orders, 2);
  assert.equal(client.view.summary.lab_settled_and_clean, true);
  assert.equal(client.view.reservations.length, 0);
  assert.deepEqual(client.view.pending_job_interruptions, {});

  client.dispose();
  console.log("[test:e2e] Static bundle HTTP/MIME/offline checks and 5 compiled-client WASM workflows PASSED (no graphical browser run).");
} finally {
  server.close();
}
