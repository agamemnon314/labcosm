import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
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

test("T16: native CLI and WASM produce identical canonical hashes on single_order, pd_baseline, blocked_analysis, and pd_campus_v3", () => {
  const cases = [
    { name: "single_order", untilMs: 38_000 },
    { name: "pd_baseline", untilMs: 86_400_000 },
    { name: "blocked_analysis", untilMs: 7_200_000 },
    { name: "pd_campus_v3", untilMs: 2_880_000 }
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
