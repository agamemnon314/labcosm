import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, "..");
const repoDir = path.resolve(webDir, "..");
const distDir = path.join(webDir, "dist");

function resolveToolEnv() {
  const env = { ...process.env };
  const portableTools = path.resolve(repoDir, "..", "..", "tools", "pd-world");
  if (fs.existsSync(path.join(portableTools, "ts", "node_modules", ".bin"))) {
    const extraPath = [
      path.join(portableTools, "node"),
      path.join(portableTools, "ts", "node_modules", ".bin"),
    ].join(path.delimiter);
    env.PATH = `${extraPath}${path.delimiter}${env.PATH ?? ""}`;
  }
  return env;
}

function copyDirRecursive(src, dst) {
  if (!fs.existsSync(src)) return;
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const s = path.join(src, entry.name);
    const d = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDirRecursive(s, d);
    } else {
      fs.copyFileSync(s, d);
    }
  }
}

function findHostCjkFont() {
  const candidates = [
    process.env.PD_WORLD_FONT,
    "C:\\Windows\\Fonts\\simhei.ttf",
    "C:\\Windows\\Fonts\\Deng.ttf",
    "C:\\Windows\\Fonts\\simsun.ttc",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
  ];
  for (const candidate of candidates) {
    if (candidate && fs.existsSync(candidate)) {
      return candidate;
    }
  }
  return null;
}

const pkgWasm = path.join(webDir, "pkg", "sim_wasm_bg.wasm");
if (!fs.existsSync(pkgWasm)) {
  throw new Error(`Missing ${pkgWasm}. Run "npm run build:wasm" first.`);
}
const pkgAppWasm = path.join(webDir, "pkg_app", "sim_app_bg.wasm");
if (!fs.existsSync(pkgAppWasm)) {
  throw new Error(`Missing ${pkgAppWasm}. Run "npm run build:wasm" first.`);
}

fs.rmSync(distDir, { recursive: true, force: true });
fs.mkdirSync(distDir, { recursive: true });

const env = resolveToolEnv();
const tscJs = path.join(webDir, "node_modules", "typescript", "bin", "tsc");
if (fs.existsSync(tscJs)) {
  execFileSync(process.execPath, [tscJs, "-p", "tsconfig.json"], { cwd: webDir, env, stdio: "inherit" });
} else {
  execFileSync("tsc", ["-p", "tsconfig.json"], { cwd: webDir, env, stdio: "inherit" });
}

fs.copyFileSync(path.join(webDir, "index.html"), path.join(distDir, "index.html"));
fs.mkdirSync(path.join(distDir, "src"), { recursive: true });
fs.copyFileSync(path.join(webDir, "src", "styles.css"), path.join(distDir, "src", "styles.css"));
copyDirRecursive(path.join(webDir, "pkg"), path.join(distDir, "pkg"));
copyDirRecursive(path.join(webDir, "pkg_app"), path.join(distDir, "pkg_app"));
copyDirRecursive(path.join(repoDir, "scenarios"), path.join(distDir, "scenarios"));
copyDirRecursive(path.join(repoDir, "fixtures", "commands"), path.join(distDir, "fixtures", "commands"));

const cjkFontPath = findHostCjkFont();
if (cjkFontPath) {
  const fontsDir = path.join(distDir, "fonts");
  fs.mkdirSync(fontsDir, { recursive: true });
  fs.copyFileSync(cjkFontPath, path.join(fontsDir, "cjk-ui.ttf"));
  console.log(`[build] Bundled CJK font from ${cjkFontPath}`);
} else {
  console.warn("[build] Warning: no host CJK font found; WebGL2 client will fall back to embedded ASCII glyphs.");
}

console.log(`[build] Static Web bundle built at ${distDir}`);
