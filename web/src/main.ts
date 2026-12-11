import "./save-store.js";
import initSimApp, { WebHandle } from "../pkg_app/sim_app.js";

function showFatalError(title: string, detail: unknown): void {
  const overlay = document.getElementById("wasm-fatal-overlay");
  const titleEl = document.getElementById("wasm-fatal-title");
  const detailEl = document.getElementById("wasm-fatal-detail");
  if (titleEl) {
    titleEl.textContent = title;
  }
  if (detailEl) {
    detailEl.textContent = detail instanceof Error ? detail.stack || detail.message : String(detail);
  }
  overlay?.classList.remove("hidden");
}

async function loadCjkFontBytes(): Promise<Uint8Array | undefined> {
  try {
    const resp = await fetch("./fonts/cjk-ui.ttf", { cache: "force-cache" });
    if (!resp.ok) {
      return undefined;
    }
    const buf = await resp.arrayBuffer();
    if (buf.byteLength === 0) {
      return undefined;
    }
    return new Uint8Array(buf);
  } catch {
    return undefined;
  }
}

async function boot(): Promise<void> {
  const canvas = document.getElementById("pd-canvas");
  if (!(canvas instanceof HTMLCanvasElement)) {
    showFatalError("未找到 WebGL2 画布元素", "Missing <canvas id=\"pd-canvas\">");
    return;
  }

  try {
    const [, fontBytes] = await Promise.all([initSimApp(), loadCjkFontBytes()]);
    const handle = new WebHandle();
    await handle.start(canvas, fontBytes);
    const visibilityChanged = () => handle.set_page_hidden(document.hidden);
    document.addEventListener("visibilitychange", visibilityChanged);
    visibilityChanged();
    if (handle.has_panicked()) {
      showFatalError("仿真前端运行时发生异常", handle.panic_message() ?? "Unknown panic");
    }
  } catch (err) {
    showFatalError("WebGL2 / WASM 启动失败", err);
  }
}

void boot();
