import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import init, { WasmWorld } from "../web/pkg/sim_wasm.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoDir = path.resolve(__dirname, "..");

const wasmBytes = fs.readFileSync(path.join(repoDir, "web", "pkg", "sim_wasm_bg.wasm"));
await init({ module_or_path: wasmBytes });

const fixturesDir = path.join(repoDir, "fixtures", "commands");
fs.mkdirSync(fixturesDir, { recursive: true });

// 1. Generate fixtures/commands/fault_recovery.json against scenarios/pd_baseline.json
{
  const pdBaseline = fs.readFileSync(path.join(repoDir, "scenarios", "pd_baseline.json"), "utf8");
  const w = new WasmWorld(pdBaseline);

  w.advance_to(35_000);
  w.apply_command_json(
    JSON.stringify({
      kind: "inject_fault",
      station_id: "prep-1",
      auto_repair_after_ms: null,
      reason: "柱压异常停机"
    })
  );

  w.advance_to(45_000);
  w.apply_command_json(
    JSON.stringify({
      kind: "repair_station",
      station_id: "prep-1"
    })
  );

  w.advance_to(60_000);
  w.apply_command_json(
    JSON.stringify({
      kind: "restock_material",
      material_id: "prep_kit",
      quantity: 2
    })
  );

  w.advance_to(120_000);
  w.apply_command_json(
    JSON.stringify({
      kind: "inject_fault",
      station_id: "chrom-1",
      auto_repair_after_ms: 30_000,
      reason: "泵压波动自动恢复"
    })
  );
  w.apply_command_json(
    JSON.stringify({
      kind: "set_order_priority",
      order_id: "ord-6",
      priority: "urgent"
    })
  );
  // Intentionally include an unsupported command to verify rejected command replay (T15)
  w.apply_command_json(
    JSON.stringify({
      kind: "cancel_order",
      order_id: "ord-1"
    })
  );

  const log = JSON.parse(w.command_log_json());
  fs.writeFileSync(
    path.join(fixturesDir, "fault_recovery.json"),
    JSON.stringify(log, null, 2)
  );
  w.free();
}

// 2. Generate fixtures/commands/branch_a.json & branch_b.json from blocked_analysis @ 7_200_000ms
{
  const blocked = fs.readFileSync(path.join(repoDir, "scenarios", "blocked_analysis.json"), "utf8");
  const w = new WasmWorld(blocked);
  w.advance_to(7_200_000);
  const snapJson = w.snapshot_json();
  w.free();

  const branchA = WasmWorld.from_snapshot_json(snapJson);
  branchA.apply_command_json(
    JSON.stringify({ kind: "set_station_active", station_id: "ana-1", active: true })
  );
  fs.writeFileSync(
    path.join(fixturesDir, "branch_a.json"),
    JSON.stringify(JSON.parse(branchA.command_log_json()), null, 2)
  );
  branchA.free();

  const branchB = WasmWorld.from_snapshot_json(snapJson);
  branchB.apply_command_json(
    JSON.stringify({ kind: "set_station_active", station_id: "ana-1", active: true })
  );
  branchB.apply_command_json(
    JSON.stringify({ kind: "set_station_active", station_id: "ana-2", active: true })
  );
  fs.writeFileSync(
    path.join(fixturesDir, "branch_b.json"),
    JSON.stringify(JSON.parse(branchB.command_log_json()), null, 2)
  );
  branchB.free();
}

console.log("Generated fixtures/commands/{fault_recovery,branch_a,branch_b}.json");
