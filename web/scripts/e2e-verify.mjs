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
  // 1. Verify static bundle HTTP serving & MIME types (including S1+S2 scenarios)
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

  // 3. Execute S1 & S2 workflows via compiled dist/src/world-client.js + dist/pkg/sim_wasm.js
  const initMod = await import(new URL("../dist/pkg/sim_wasm.js", import.meta.url).href);
  const wasmBytes = fs.readFileSync(path.join(distDir, "pkg", "sim_wasm_bg.wasm"));
  await initMod.default({ module_or_path: wasmBytes });
  const { WorldClient } = await import(
    new URL("../dist/src/world-client.js", import.meta.url).href
  );

  // S1 regression
  const s1Json = fs.readFileSync(path.join(distDir, "scenarios", "s1_manual_check.json"), "utf8");
  const s1Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s1Json);
  assert.equal(s1Client.startManualCheck(1, 1).status, "accepted");
  s1Client.advanceTo(4);
  assert.equal(s1Client.view.completed_count, 0);
  s1Client.advanceTo(5);
  assert.equal(s1Client.view.completed_count, 1);
  s1Client.dispose();

  // S2 detour walkthrough (5 steps + 5 ticks check => t=10)
  const s2DetourJson = fs.readFileSync(
    path.join(distDir, "scenarios", "s2_detour_obstacle.json"),
    "utf8"
  );
  const s2Client = new WorldClient({ WasmWorld: initMod.WasmWorld }, s2DetourJson);
  const s2Start = s2Client.startManualCheck(1, 1);
  assert.equal(s2Start.status, "accepted");
  assert.equal(s2Start.expected_end_tick, 10);
  assert.equal(s2Client.view.worker.moving, true);

  s2Client.advanceTo(5);
  assert.deepEqual(s2Client.view.worker.pos, { x: 4, y: 1 });
  assert.equal(s2Client.view.worker.moving, false);
  assert.equal(s2Client.view.worker.ticks_remaining, 5);
  assert.equal(s2Client.view.completed_count, 0);

  s2Client.advanceTo(9);
  assert.equal(s2Client.view.completed_count, 0);

  s2Client.advanceTo(10);
  assert.equal(s2Client.view.completed_count, 1);
  assert.equal(s2Client.view.completions[0].walk_ticks, 5);
  assert.equal(s2Client.view.station.occupied_by, null);
  s2Client.dispose();

  // S2 unreachable rejection
  const s2UnreachJson = fs.readFileSync(
    path.join(distDir, "scenarios", "s2_unreachable.json"),
    "utf8"
  );
  const unreachClient = new WorldClient({ WasmWorld: initMod.WasmWorld }, s2UnreachJson);
  const unreachRes = unreachClient.startManualCheck(1, 1);
  assert.equal(unreachRes.status, "rejected");
  assert.equal(unreachRes.reason.code, "unreachable_interaction_pos");
  assert.equal(unreachClient.view.station.occupied_by, null);
  unreachClient.dispose();

  console.log("[test:e2e] Static bundle MIME/offline check and S1+S2 WASM E2E walkthrough PASSED.");
} finally {
  server.close();
}
