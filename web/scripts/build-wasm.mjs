import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const repoDir = path.resolve(webDir, "..");
const pkgDir = path.join(webDir, "pkg");

function resolveToolEnv() {
  const env = { ...process.env };
  const portableTools = path.resolve(repoDir, "..", "..", "tools", "pd-world");
  if (fs.existsSync(path.join(portableTools, "cargo", "bin"))) {
    env.CARGO_HOME = env.CARGO_HOME || path.join(portableTools, "cargo");
    env.RUSTUP_HOME = env.RUSTUP_HOME || path.join(portableTools, "rustup");
    const extraPath = [
      path.join(portableTools, "cargo", "bin"),
      path.join(portableTools, "bin"),
      path.join(portableTools, "node"),
      path.join(portableTools, "ts", "node_modules", ".bin"),
    ].join(path.delimiter);
    env.PATH = `${extraPath}${path.delimiter}${env.PATH ?? ""}`;
  }
  return env;
}

const env = resolveToolEnv();
const exeSuffix = process.platform === "win32" ? ".exe" : "";

console.log("[build:wasm] Building sim-wasm (wasm32-unknown-unknown --release --locked)...");
execFileSync(
  "cargo",
  ["build", "-p", "sim-wasm", "--target", "wasm32-unknown-unknown", "--release", "--locked"],
  { cwd: repoDir, env, stdio: "inherit" }
);

fs.mkdirSync(pkgDir, { recursive: true });
const wasmPath = path.join(
  repoDir,
  "target",
  "wasm32-unknown-unknown",
  "release",
  "sim_wasm.wasm"
);

console.log("[build:wasm] Running wasm-bindgen --target web...");
execFileSync(
  `wasm-bindgen${exeSuffix}`,
  ["--target", "web", "--out-dir", pkgDir, "--out-name", "sim_wasm", wasmPath],
  { cwd: repoDir, env, stdio: "inherit" }
);

console.log(`[build:wasm] Output ready in ${pkgDir}`);
