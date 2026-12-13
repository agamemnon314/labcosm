import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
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
  ".mjs": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
  ".ttf": "font/ttf",
};

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  if (urlPath === "/favicon.ico") return res.writeHead(204).end();
  const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
  const fullPath = path.resolve(distDir, rel);
  if (!fullPath.startsWith(distDir + path.sep) || !fs.statSync(fullPath, { throwIfNoEntry: false })?.isFile()) {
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
  // Static scenario fixtures and the separate headless API are part of this bundle.
  const checks = [
    ["/", "text/html"],
    ["/pkg/sim_wasm.js", "application/javascript"],
    ["/pkg/sim_wasm_bg.wasm", "application/wasm"],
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

  // Also cover deferred code that the short browser journey never executes.
  // Check URL literals in the shipped sources, including chunks with hashed names.
  for (const rel of fs.readdirSync(distDir, { recursive: true })) {
    if (!/\.(?:html|m?js|css)$/i.test(rel)) continue;
    const source = fs.readFileSync(path.join(distDir, rel), "utf8");
    assert.ok(!/["'`(=][ \t]*(?:https?:)?\/\//i.test(source), `External URL in ${rel}`);
  }

  // Resolve the GUI through the real HTML entry point, including dynamic imports.
  await checkBrowserClient(baseUrl);

  // Exercise the current headless adapter separately from the browser client.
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

  console.log("[test:e2e] Static MIME checks and headless WASM workflows passed.");
} finally {
  server.close();
}

// Sample a screenshot of the composited canvas. WebGL can discard its framebuffer
// before a readPixels call, so read the PNG in an independent 2D canvas.
async function menuFrame(page, canvas) {
  const png = await canvas.screenshot();
  const pixels = await page.evaluate(async base64 => {
    const bytes = Uint8Array.from(atob(base64), c => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const ctx = new OffscreenCanvas(160, 90).getContext("2d");
    ctx.drawImage(bitmap, 0, 0, 160, 90);
    bitmap.close();
    const data = ctx.getImageData(0, 0, 160, 90).data;
    const luma = [];
    for (let i = 0; i < data.length; i += 4) {
      luma.push((data[i] + 2 * data[i + 1] + data[i + 2]) / 4);
    }
    return luma;
  }, png.toString("base64"));
  const mean = pixels.reduce((a, b) => a + b, 0) / pixels.length;
  assert.ok(pixels.filter(v => Math.abs(v - mean) > 12).length > pixels.length / 100,
    "menu frame is blank or almost uniform");
  return pixels;
}

function frameDistance(a, b) {
  return a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;
}

async function waitForMenu(page, canvas, matches, reason) {
  // A storage request may precede its first painted frame on slower runners.
  const deadline = Date.now() + 5000;
  do {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => resolve())));
    const frame = await menuFrame(page, canvas);
    if (matches(frame)) return frame;
  } while (Date.now() < deadline);
  assert.fail(reason);
}

// Current WebGL2 client smoke test. The storage probe and menu gesture below are
// specific to this host. Neither the GUI file layout nor its HTML controls are a contract.
async function checkBrowserClient(origin) {
  const { chromium } = createRequire(import.meta.url)(process.env.PD_MAP_PLAYWRIGHT || "playwright-core");
  const browser = await chromium.launch({
    channel: "chrome", headless: true, args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
  });
  const errors = [];
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, serviceWorkers: "block" });
    page.setDefaultTimeout(15000);
    page.on("pageerror", e => errors.push(e.message));
    await page.context().route("**/*", route => {
      const url = new URL(route.request().url());
      if (url.origin === origin) return route.continue();
      errors.push(`External dependency: ${url}`);
      return route.abort();
    });
    const loaded = new Set();
    page.on("response", response => {
      const pathname = new URL(response.url()).pathname;
      // Builds without a local CJK font explicitly support the embedded fallback.
      if (pathname === "/fonts/cjk-ui.ttf" && response.status() === 404
          && !fs.existsSync(path.join(distDir, "fonts/cjk-ui.ttf"))) return;
      const mime = response.headers()["content-type"]?.split(";")[0];
      const type = response.request().resourceType();
      const expected = type === "script" ? "application/javascript"
        : type === "stylesheet" ? "text/css" : MIME[path.extname(pathname)]?.split(";")[0];
      const actual = mime === "text/javascript" ? "application/javascript" : mime;
      if (!response.ok() || (expected && actual !== expected)) {
        errors.push(`${pathname} returned ${response.status()} ${mime}`);
      }
      loaded.add(actual);
    });
    page.on("requestfailed", request => errors.push(`Request failed: ${request.url()}`));
    await page.addInitScript(() => {
      // Observe the real IndexedDB calls without substituting fake responses.
      window.listReads = 0;
      const getAll = IDBObjectStore.prototype.getAll;
      IDBObjectStore.prototype.getAll = function (...args) {
        if (this.name === "index") window.listReads++;
        return getAll.apply(this, args);
      };
    });
    await page.goto(origin, { waitUntil: "networkidle" });
    assert.deepEqual(errors, []);
    for (const mime of ["application/javascript", "application/wasm"]) {
      assert.ok(loaded.has(mime), `The client never loaded ${mime}`);
    }
    await page.waitForFunction(() => window.listReads > 0);
    const canvas = page.locator("#pd-canvas");
    await canvas.waitFor({ state: "visible" });
    assert.ok(await canvas.evaluate(c => c.width > 0 && c.height > 0 && !!c.getContext("webgl2")));
    const before = await menuFrame(page, canvas);
    assert.equal(await page.evaluate(() => window.listReads), 1, "expected one startup list read");
    // Open the save list in an empty profile, then check the actual request and visible result.
    await page.mouse.click(1000, 392, { delay: 90 });
    await page.waitForFunction(() => window.listReads > 1);
    const after = await waitForMenu(page, canvas, f => frameDistance(before, f) > 1,
      "save menu did not materially change the rendered canvas");
    const transition = frameDistance(before, after);
    assert.equal(await page.evaluate(() => window.listReads), 2, "one click must load once");
    await page.keyboard.press("Escape");
    await waitForMenu(page, canvas, f => frameDistance(before, f) < transition / 2,
      "Escape did not return to the main menu");
    await page.mouse.click(1000, 392, { delay: 90 });
    await page.waitForFunction(() => window.listReads > 2);
    await waitForMenu(page, canvas, f => frameDistance(after, f) < transition / 2,
      "reopening did not reproduce the save list");
    assert.equal(await page.evaluate(() => window.listReads), 3, "reopening must load exactly once");
    assert.equal(await page.locator("#wasm-fatal-overlay").isVisible(), false);
    assert.deepEqual(errors, []);
    console.log("[test:e2e] Chrome opened, closed and reopened the WebGL2 save list, one read per click.");
  } catch (err) {
    if (errors.length) throw new Error(errors.join("\n"), { cause: err });
    throw err;
  } finally {
    await browser.close();
  }
}
