import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");

test("T20: loadWasmKernel throws explicit WasmLoadError when WASM module or binary fails to load", async () => {
  // Verify compiled client when built, or import source TS directly in Node 24.
  const distClient = path.join(webDir, "dist", "src", "world-client.js");
  const modPath = fs.existsSync(distClient)
    ? "../dist/src/world-client.js"
    : "../src/world-client.ts";
  const { loadWasmKernel, WasmLoadError } = await import(modPath);

  await assert.rejects(
    async () => {
      await loadWasmKernel("../pkg/nonexistent_module.js");
    },
    (err) => err instanceof WasmLoadError && err.message.includes("无法加载真实 Rust/WASM 仿真内核")
  );
});
