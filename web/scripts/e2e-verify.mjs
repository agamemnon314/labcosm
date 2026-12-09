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
  ".ttf": "font/ttf",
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
  // 1. Verify static bundle HTTP serving & MIME types (S1..S6 scenarios + WebGL2 + WASM)
  const checks = [
    ["/", "text/html"],
    ["/src/main.js", "application/javascript"],
    ["/src/styles.css", "text/css"],
    ["/pkg/sim_wasm.js", "application/javascript"],
    ["/pkg/sim_wasm_bg.wasm", "application/wasm"],
    ["/pkg_app/sim_app.js", "application/javascript"],
    ["/pkg_app/sim_app_bg.wasm", "application/wasm"],
    ["/scenarios/s1_manual_check.json", "application/json"],
    ["/scenarios/s2_walk_to_station.json", "application/json"],
    ["/scenarios/s2_detour_obstacle.json", "application/json"],
    ["/scenarios/s2_unreachable.json", "application/json"],
    ["/scenarios/s3_sequential_queue.json", "application/json"],
    ["/scenarios/s4_cancel_and_replace.json", "application/json"],
    ["/scenarios/s5_two_workers_contention.json", "application/json"],
    ["/scenarios/s5_two_workers_walk_contention.json", "application/json"],
    ["/scenarios/s6_autonomous_check.json", "application/json"],
    ["/scenarios/s7_save_restore.json", "application/json"],
    ["/scenarios/s8_sample_lifecycle.json", "application/json"],
    ["/scenarios/s9_reagent_consumables.json", "application/json"],
    ["/scenarios/s10_two_station_pipeline.json", "application/json"],
    ["/scenarios/s10_downstream_backpressure.json", "application/json"],
    ["/scenarios/s10_complex_detour_lab.json", "application/json"],
    ["/scenarios/s11_1_task_graph_gpr.json", "application/json"],
    ["/scenarios/s11_2_batch_and_cip.json", "application/json"],
    ["/scenarios/s11_3_bioprocess_flagship.json", "application/json"],
    ["/scenarios/s12_coop_shift_lab.json", "application/json"],
    ["/scenarios/s17_physical.json", "application/json"],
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

  // 2. Verify offline self-containment & thin host invariant
  const html = fs.readFileSync(path.join(distDir, "index.html"), "utf8");
  assert.ok(!/https?:\/\//i.test(html), "dist/index.html must not contain remote URLs");
  assert.ok(!/<select[\s>]/i.test(html), "dist/index.html must not contain duplicate HTML <select> controls");
  const mainJs = fs.readFileSync(path.join(distDir, "src", "main.js"), "utf8");
  assert.ok(!/https?:\/\//i.test(mainJs), "dist/src/main.js must not contain remote URLs");

  // 3. Execute S1 + S6 + S5 workflows via compiled dist/src/world-client.js + dist/pkg/sim_wasm.js
  const initMod = await import(new URL("../dist/pkg/sim_wasm.js", import.meta.url).href);
  const wasmBytes = fs.readFileSync(path.join(distDir, "pkg", "sim_wasm_bg.wasm"));
  await initMod.default({ module_or_path: wasmBytes });
  const { WorldClient } = await import(
    new URL("../dist/src/world-client.js", import.meta.url).href
  );

  // Five-suite map: service every equipment port through the shared corridor.
  const facilityJson = fs.readFileSync(path.join(distDir, "scenarios", "maps", "five_suite_lab.json"), "utf8");
  const facility = new WorldClient({ WasmWorld: initMod.WasmWorld }, facilityJson);
  assert.equal(facility.view.scenario_id, "nibrt_pilot_plant_study");
  assert.equal(facility.view.stations.length, 30);
  assert.equal(facility.view.stations.filter(s => s.archetype === "analytical_bench").length, 3);
  assert.equal(facility.view.rooms.flatMap(room => room.furnishings ?? []).length, 97);
  assert.equal(facility.view.rooms.flatMap(room => room.floor_markings ?? [])
    .filter(mark => mark.kind === "blue_floor").length, 2);
  assert.equal(facility.view.stations.filter(s => s.archetype === "chromatography_column").length, 3);
  for (const station of facility.view.stations) {
    facility.applyCommand({ kind: "enqueue_manual_check", station_id: station.id, duration_ticks: 1 });
  }
  facility.advanceTo(2400);
  assert.equal(facility.view.completed_count, 30);
  facility.dispose();

  // S6 autonomous walkthrough
  const s6Json = fs.readFileSync(
    path.join(distDir, "scenarios", "s6_autonomous_check.json"),
    "utf8"
  );
  const s6Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s6Json);
  s6Client.advanceTo(2);
  assert.equal(s6Client.view.worker.busy, false);
  assert.equal(s6Client.view.station.is_busy, true);
  assert.equal(s6Client.view.station.autonomous.ticks_remaining, 6);

  s6Client.advanceTo(4);
  const cancelRej = s6Client.applyCommand({ kind: "cancel_task", task_id: 1 });
  assert.equal(cancelRej.status, "rejected");
  assert.equal(cancelRej.reason.code, "autonomous_run_not_interruptible");

  s6Client.advanceTo(8);
  assert.equal(s6Client.view.completed_count, 1);
  assert.equal(s6Client.view.station.is_busy, false);
  s6Client.dispose();

  // S5 contention walkthrough
  const s5Json = fs.readFileSync(
    path.join(distDir, "scenarios", "s5_two_workers_contention.json"),
    "utf8"
  );
  const s5Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s5Json);
  assert.equal(s5Client.view.workers.length, 2);
  s5Client.advanceTo(4);
  assert.equal(s5Client.view.completed_count, 1);
  assert.equal(s5Client.view.station.occupied_by.worker_id, 2);
  s5Client.advanceTo(8);
  assert.equal(s5Client.view.completed_count, 2);
  assert.equal(s5Client.view.station.occupied_by, null);
  s5Client.dispose();

  // S9 + S7 + S10 end-to-end walkthrough via WorldClient
  const s9Json = fs.readFileSync(
    path.join(distDir, "scenarios", "s9_reagent_consumables.json"),
    "utf8"
  );
  const s9Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s9Json);
  s9Client.advanceTo(40);
  assert.equal(s9Client.view.completed_count, 2);
  assert.ok((s9Client.view.task_blocks || []).some((b) => b.reason.code === "missing_reagent"));
  const snap = s9Client.saveSnapshotJson();
  s9Client.applyCommand({ kind: "restock_reagent", amount: 1 });
  s9Client.advanceTo(75);
  assert.equal(s9Client.view.completed_count, 3);
  s9Client.loadSnapshotJson(snap);
  assert.equal(s9Client.view.completed_count, 2);
  s9Client.dispose();

  const s10Json = fs.readFileSync(
    path.join(distDir, "scenarios", "s10_downstream_backpressure.json"),
    "utf8"
  );
  const s10Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s10Json);
  s10Client.advanceTo(9);
  assert.equal(s10Client.view.stations.length, 2);
  assert.ok((s10Client.view.task_blocks || []).some((b) => b.reason.code === "downstream_station_busy"));
  s10Client.advanceTo(45);
  assert.equal(s10Client.view.completed_count, 5);
  s10Client.dispose();

  const s11_3Json = fs.readFileSync(
    path.join(distDir, "scenarios", "s11_3_bioprocess_flagship.json"),
    "utf8"
  );
  const s11Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s11_3Json);
  s11Client.advanceTo(150);
  assert.equal(s11Client.view.completed_count, 11);
  assert.equal(s11Client.view.cancelled_count, 0);
  s11Client.dispose();

  console.log("[test:e2e] Static bundle MIME/offline check and S1–S11.3 WASM E2E walkthrough PASSED.");
} finally {
  server.close();
}
