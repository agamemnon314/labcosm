import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoDir = path.resolve(__dirname, "..");

function resolveCliPath() {
  const exe = process.platform === "win32" ? "sim-cli.exe" : "sim-cli";
  const rel = path.join(repoDir, "target", "release", exe);
  if (fs.existsSync(rel)) return rel;
  const dbg = path.join(repoDir, "target", "debug", exe);
  if (fs.existsSync(dbg)) return dbg;
  throw new Error("sim-cli binary not found in target/release or target/debug");
}

async function runAgent() {
  const cli = resolveCliPath();
  const outFixture = path.join(repoDir, "fixtures", "commands", "agent_campus_v3_demo.json");

  const child = spawn(
    cli,
    ["agent-session", "scenarios/pd_campus_v3.json", "--record-out", outFixture],
    { cwd: repoDir, stdio: ["pipe", "pipe", "pipe"] }
  );

  const rl = readline.createInterface({ input: child.stdout });
  const lineQueue = [];
  const waiters = [];
  let stderrText = "";

  child.stderr.on("data", (chunk) => {
    stderrText += chunk.toString("utf8");
  });

  rl.on("line", (line) => {
    if (waiters.length > 0) {
      const resolve = waiters.shift();
      resolve(JSON.parse(line));
    } else {
      lineQueue.push(JSON.parse(line));
    }
  });

  const nextLine = () =>
    lineQueue.length > 0
      ? Promise.resolve(lineQueue.shift())
      : new Promise((resolve) => waiters.push(resolve));

  const call = async (req) => {
    child.stdin.write(`${JSON.stringify(req)}\n`);
    const resp = await nextLine();
    assert.equal(resp.ok, true, `agent-session error for ${req.op}: ${resp.error || ""}`);
    return resp;
  };

  // 1. Observe initial state and verify AgentPolicy authority restrictions
  const initObs = await call({ op: "observe" });
  assert.equal(initObs.legal_actions.authority, "agent_policy");
  assert.equal(initObs.scorecard.god_mode_tainted, false);

  const cheatFault = await call({
    op: "act",
    command: { kind: "inject_fault", station_id: "ana-1", auto_repair_after_ms: null, reason: "cheat" }
  });
  assert.equal(cheatFault.outcome.accepted, false);
  assert.equal(cheatFault.outcome.reason_code, "DIRECTOR_MODE_REQUIRED");

  const cheatGod = await call({
    op: "act",
    command: { kind: "set_god_mode", enabled: true }
  });
  assert.equal(cheatGod.outcome.accepted, false);
  assert.equal(cheatGod.outcome.reason_code, "DIRECTOR_MODE_REQUIRED");

  // 2. Use fork_rollout to evaluate standby analyzer + restock policy ahead of time
  const rolloutBase = await call({ op: "fork_rollout", commands: [], horizon_delta_ms: 900_000 });
  const matRules = initObs.legal_actions.available_material_ids.map((material_id) => ({
    material_id,
    enabled: true,
    trigger_at_or_below: 2,
    order_qty: 4,
    lead_time_ms: 15_000,
    max_pending: 2
  }));
  const policyCmd = {
    kind: "set_standing_policies",
    policies: {
      auto_restock: matRules,
      backlog_standby: [
        { station_kind: "analytics", enabled: true, activate_at_backlog: 1, drain_at_or_below: 0 }
      ],
      dirty_cleaning_boost: { enabled: true, trigger_dirty_count: 1 }
    }
  };
  const rolloutPolicy = await call({
    op: "fork_rollout",
    commands: [policyCmd],
    horizon_delta_ms: 900_000
  });
  assert.ok(
    rolloutPolicy.scorecard.completed_orders >= rolloutBase.scorecard.completed_orders,
    "fork_rollout policy should match or beat baseline"
  );

  // 3. Apply verified standing policy to live agent session
  const polRes = await call({ op: "act", command: policyCmd });
  assert.equal(polRes.outcome.accepted, true);

  // 4. Closed-loop control over up to 72 game hours (4_320_000 ms), requesting
  // return from recreation only when the kernel exposes that action as allowed.
  let latestObs = await call({ op: "observe" });
  const maxMs = 4_320_000;
  while (
    latestObs.scorecard.now_ms < maxMs &&
    (latestObs.scorecard.completed_orders < latestObs.scorecard.total_orders ||
      latestObs.scorecard.pending_dirty_stations > 0)
  ) {
    const stepMs = Math.min(maxMs, latestObs.scorecard.now_ms + 60_000);
    await call({ op: "step_until", until_ms: stepMs });
    latestObs = await call({ op: "observe" });

    for (const [eid, affs] of Object.entries(latestObs.legal_actions.entity_affordances)) {
      const returnAffordance = affs.find((a) => a.action_key === "request_worker_return" && a.allowed);
      if (returnAffordance) {
        const returnOutcome = await call({
          op: "act",
          command: { kind: "request_worker_return", worker_id: eid }
        });
        assert.equal(returnOutcome.outcome.accepted, true);
      }
    }
  }

  latestObs = await call({ op: "observe" });

  assert.equal(
    latestObs.scorecard.completed_orders,
    latestObs.scorecard.total_orders,
    `Agent should complete all 8 orders in pd_campus_v3 (got ${latestObs.scorecard.completed_orders}/${latestObs.scorecard.total_orders})`
  );
  assert.equal(latestObs.scorecard.god_mode_tainted, false);
  assert.equal(latestObs.scorecard.pending_dirty_stations, 0, "Agent must return tools and finish cleanup");
  assert.equal(latestObs.view.summary.lab_settled_and_clean, true);

  const finalTime = latestObs.scorecard.now_ms;
  const finalHash = latestObs.view.state_hash;
  await call({ op: "export_log" });
  await call({ op: "quit" });

  await new Promise((resolve, reject) => {
    child.on("exit", (code) => {
      if (code === 0) resolve();
      else reject(new Error(`agent-session exited ${code}: ${stderrText}`));
    });
  });

  // 5. Verify exact deterministic replay matches finalHash
  const replayStdout = execFileSync(
    cli,
    ["replay", "scenarios/pd_campus_v3.json", outFixture, "--until-ms", String(finalTime)],
    { cwd: repoDir, encoding: "utf8" }
  );
  const replayReport = JSON.parse(replayStdout);
  assert.equal(replayReport.final_state_hash, finalHash);
  assert.equal(replayReport.completed_orders, 8);
  assert.equal(replayReport.lab_settled_and_clean, true);

  console.log(
    `[demo-heuristic-agent] Completed 8/8 orders cleanly (tainted=false) at t=${finalTime}ms, hash=${finalHash}, replay parity VERIFIED.`
  );
}

runAgent().catch((err) => {
  console.error(err);
  process.exit(1);
});
