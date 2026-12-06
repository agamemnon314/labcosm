import { renderDrawer, type DrawerKind } from "./controls.js";
import { renderInspector } from "./inspector.js";
import { LabRenderer } from "./renderer.js";
import {
  formatSimTime,
  loadWasmKernel,
  WasmLoadError,
  WorldClient,
  type BranchComparisonReport,
  type SimCommand,
  type WorldView
} from "./world-client.js";

interface LoadedScenarioMeta {
  recipes: Array<{ id: string; name_zh: string }>;
}

function getEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Missing DOM element #${id}`);
  return el as T;
}

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function presetToCommands(preset: string): SimCommand[] {
  switch (preset) {
    case "enable_ana1":
      return [{ kind: "set_station_active", station_id: "ana-1", active: true }];
    case "enable_both_ana":
      return [
        { kind: "set_station_active", station_id: "ana-1", active: true },
        { kind: "set_station_active", station_id: "ana-2", active: true }
      ];
    case "enable_standby_ana2":
      return [{ kind: "enable_standby_station", station_id: "ana-2" }];
    case "restock_2":
      return [{ kind: "restock_material", material_id: "prep_kit", quantity: 2 }];
    case "restock_4":
      return [{ kind: "restock_material", material_id: "prep_kit", quantity: 4 }];
    case "keep":
    default:
      return [];
  }
}

async function fetchScenarioJson(scenarioId: string): Promise<string> {
  const resp = await fetch(`./scenarios/${encodeURIComponent(scenarioId)}.json`);
  if (!resp.ok) {
    throw new Error(`加载场景 ${scenarioId} 失败 (HTTP ${resp.status})`);
  }
  return await resp.text();
}

function renderColonistBar(
  container: HTMLElement,
  view: WorldView,
  selectedId: string | null,
  onSelectWorker: (workerId: string) => void,
  onFocusWorker: (workerId: string) => void
): void {
  container.innerHTML = view.workers
    .map((w) => {
      const bg =
        w.id.includes("lin") || w.id.endsWith("-1")
          ? "#0284c7"
          : w.id.includes("zhou") || w.id.endsWith("-2")
            ? "#d97706"
            : "#059669";
      const isSel = selectedId === w.id;
      const carryIcons = [
        w.carried_sample ? "🧪" : "",
        Object.values(w.carried_materials).reduce((a, b) => a + b, 0) > 0 ? "📦" : "",
        w.carried_tool ? "🧽" : ""
      ]
        .filter(Boolean)
        .join("");

      return `<div class="colonist-card ${isSel ? "selected" : ""} ${w.active ? "" : "paused"}" data-col-worker="${esc(w.id)}" title="单击查看检查器，双击镜头跟随">
        <div class="colonist-avatar" style="background:${bg};">${esc(w.name_zh.slice(0, 1))}</div>
        <div class="colonist-meta">
          <div class="colonist-name">
            <span>${esc(w.name_zh)}</span>
            <span>${carryIcons}</span>
            ${!w.active ? `<span style="color:#fca5a5;font-size:9px;">停</span>` : ""}
          </div>
          <div class="colonist-toil">${esc(w.step_zh ?? "空闲待命")}</div>
        </div>
      </div>`;
    })
    .join("");

  container.querySelectorAll<HTMLElement>("[data-col-worker]").forEach((card) => {
    const wid = card.dataset.colWorker!;
    card.addEventListener("click", () => onSelectWorker(wid));
    card.addEventListener("dblclick", () => onFocusWorker(wid));
  });
}

async function bootstrap(): Promise<void> {
  const fatalOverlay = getEl("wasm-fatal-overlay");
  const fatalMessage = getEl("wasm-fatal-message");
  getEl("btn-reload-page").addEventListener("click", () => window.location.reload());

  const params = new URLSearchParams(window.location.search);
  const wasmOverride = params.get("wasm_url") || undefined;
  const initialScenarioId = params.get("scenario") || "pd_baseline";

  let bindings;
  try {
    bindings = await loadWasmKernel("../pkg/sim_wasm.js", wasmOverride);
  } catch (err) {
    fatalMessage.textContent =
      err instanceof WasmLoadError ? err.message : `WASM 初始化失败: ${String(err)}`;
    fatalOverlay.classList.remove("hidden");
    return;
  }

  let scenarioJson: string;
  try {
    scenarioJson = await fetchScenarioJson(initialScenarioId);
  } catch (err) {
    fatalMessage.textContent = `初始场景加载失败: ${String(err)}`;
    fatalOverlay.classList.remove("hidden");
    return;
  }

  const client = new WorldClient(bindings, scenarioJson);
  let scenarioMeta = JSON.parse(scenarioJson) as LoadedScenarioMeta;

  const canvas = getEl<HTMLCanvasElement>("lab-canvas");
  const renderer = new LabRenderer(canvas);

  const scenarioSelect = getEl<HTMLSelectElement>("scenario-select");
  if ([...scenarioSelect.options].some((o) => o.value === initialScenarioId)) {
    scenarioSelect.value = initialScenarioId;
  }
  const stockpilePill = getEl("stockpile-pill");
  const colonistBar = getEl("colonist-bar");
  const clockDisplay = getEl("clock-display");
  const clockRaw = getEl("clock-ms-raw");
  const btnPlayPause = getEl<HTMLButtonElement>("btn-play-pause");
  const btnNextEvent = getEl<HTMLButtonElement>("btn-next-event");
  const btnAltMode = getEl<HTMLButtonElement>("btn-alt-mode");
  const summaryOrders = getEl("summary-orders");
  const summaryBlocked = getEl("summary-blocked");
  const summaryHash = getEl("summary-hash");
  const statusBanner = getEl("status-banner");
  const inspectorPane = getEl("inspector-pane");
  const inspectorBody = getEl("inspector-body");
  const inspectorBadge = getEl("inspector-kind-badge");
  const btnToggleInspector = getEl("btn-toggle-inspector");
  const drawerPanel = getEl("drawer-panel");

  let activeDrawer: DrawerKind = null;
  let lastComparison: BranchComparisonReport | null = null;
  let bannerTimer: number | null = null;
  let displayTimeMs = client.view.now_ms;

  const showBanner = (msg: string, isError = false): void => {
    statusBanner.textContent = msg;
    statusBanner.classList.remove("hidden", "error");
    if (isError) statusBanner.classList.add("error");
    if (bannerTimer !== null) window.clearTimeout(bannerTimer);
    bannerTimer = window.setTimeout(() => statusBanner.classList.add("hidden"), 4500);
  };

  const syncDomPanels = (): void => {
    const v = client.view;
    displayTimeMs = v.now_ms;
    clockDisplay.textContent = formatSimTime(v.now_ms);
    clockRaw.textContent = `(${v.now_ms} ms)`;
    summaryOrders.textContent = `订单 ${v.summary.completed_orders}/${v.summary.total_orders}`;
    summaryBlocked.textContent = `阻塞 ${v.summary.blocked_orders}`;
    summaryHash.textContent = `hash: ${v.state_hash.slice(0, 18)}…`;
    summaryHash.title = v.state_hash;

    const mat = v.materials[0];
    if (mat) {
      stockpilePill.textContent = `📦 ${mat.name_zh}: 可约 ${mat.shelf_reservable}/${mat.shelf_available_total} · 在途 ${mat.issued_unconsumed} · 已耗 ${mat.consumed}`;
    }

    renderColonistBar(
      colonistBar,
      v,
      client.selected?.kind === "worker" ? client.selected.id : null,
      (wid) => {
        client.selected = { kind: "worker", id: wid };
        syncDomPanels();
      },
      (wid) => {
        client.selected = { kind: "worker", id: wid };
        const w = client.view.workers.find((x) => x.id === wid);
        if (w) renderer.focusTile(w.pos);
        syncDomPanels();
      }
    );

    btnPlayPause.textContent = client.speedMultiplier === 0 ? "开始" : "暂停";
    btnAltMode.classList.toggle("active-toggle", renderer.altOverlay);
    document.querySelectorAll<HTMLButtonElement>(".speed-btn").forEach((btn) => {
      const sp = Number(btn.dataset.speed);
      btn.classList.toggle("active-toggle", client.speedMultiplier === sp);
    });

    document.querySelectorAll<HTMLButtonElement>(".drawer-tab").forEach((btn) => {
      btn.classList.toggle("active-toggle", activeDrawer === btn.dataset.drawer);
    });

    renderInspector(
      inspectorBody,
      inspectorBadge,
      v,
      client.selected,
      (sel) => {
        client.selected = sel;
        syncDomPanels();
      },
      handleCommand
    );

    renderDrawer(drawerPanel, activeDrawer, {
      view: v,
      recipeIds: scenarioMeta.recipes,
      snapshots: client.snapshots,
      lastComparison,
      onSelect: (sel) => {
        client.selected = sel;
        syncDomPanels();
      },
      onCommand: handleCommand,
      onSaveSnapshot: (label) => {
        const entry = client.saveSnapshot(label);
        showBanner(`已保存快照「${entry.label}」(${entry.state_hash.slice(0, 18)}...)`);
        syncDomPanels();
      },
      onRestoreSnapshotEntry: (snapId) => {
        const entry = client.snapshots.find((s) => s.id === snapId);
        if (!entry) return;
        try {
          client.importSnapshotJson(entry.snapshot_json);
          showBanner(`已恢复至快照「${entry.label}」`);
          syncDomPanels();
        } catch (err) {
          showBanner(`快照还原失败（原世界未受影响）：${String(err)}`, true);
        }
      },
      onImportSnapshotJson: (jsonText) => {
        try {
          client.importSnapshotJson(jsonText);
          showBanner("成功从 JSON 导入并还原世界快照");
          syncDomPanels();
        } catch (err) {
          showBanner(`快照校验失败，已保留原世界继续运行：${String(err)}`, true);
        }
      },
      onExportSnapshotJson: () => client.exportSnapshotJson(),
      onExportCommandLogJson: () => client.exportCommandLogJson(),
      onRunCompare: (snapId, horizonDeltaMs, presetA, presetB) => {
        const entry = client.snapshots.find((s) => s.id === snapId);
        if (!entry) return;
        try {
          const untilMs = entry.now_ms + horizonDeltaMs;
          const cmdsA = presetToCommands(presetA).map((c) => ({
            sim_time_ms: entry.now_ms,
            command: c
          }));
          const cmdsB = presetToCommands(presetB).map((c) => ({
            sim_time_ms: entry.now_ms,
            command: c
          }));
          lastComparison = client.compareBranches(
            entry.snapshot_json,
            `分支A(${presetA})`,
            cmdsA,
            `分支B(${presetB})`,
            cmdsB,
            untilMs
          );
          showBanner(`已完成双分支比较 (终点 ${formatSimTime(untilMs)})`);
          syncDomPanels();
        } catch (err) {
          showBanner(`分支比较失败：${String(err)}`, true);
        }
      }
    });
  };

  const handleCommand = (cmd: SimCommand): void => {
    try {
      const outcome = client.applyCommand(cmd);
      showBanner(outcome.message_zh, !outcome.accepted);
      syncDomPanels();
    } catch (err) {
      showBanner(`命令执行失败：${String(err)}`, true);
    }
  };

  scenarioSelect.addEventListener("change", async () => {
    const id = scenarioSelect.value;
    try {
      const raw = await fetchScenarioJson(id);
      scenarioMeta = JSON.parse(raw) as LoadedScenarioMeta;
      const view = client.loadScenario(raw);
      lastComparison = null;
      renderer.centerMap(view);
      showBanner(`已加载场景「${view.scenario_name_zh}」`);
      syncDomPanels();
    } catch (err) {
      showBanner(`切换场景失败：${String(err)}`, true);
    }
  });

  btnPlayPause.addEventListener("click", () => {
    client.speedMultiplier = client.speedMultiplier === 0 ? 1 : 0;
    syncDomPanels();
  });

  document.querySelectorAll<HTMLButtonElement>(".speed-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      client.speedMultiplier = Number(btn.dataset.speed) as 1 | 3 | 10;
      syncDomPanels();
    });
  });

  btnNextEvent.addEventListener("click", () => {
    client.speedMultiplier = 0;
    const report = client.advanceNextEvent();
    if (!report) {
      const hasWaiting = client.view.waiting_reasons.length > 0;
      showBanner(
        hasWaiting
          ? "当前无可推进的未来事件，世界正在等待玩家外部干预（如补料、启用设备或修复故障）。"
          : "当前无可推进的未来事件，所有活动均已完成。"
      );
    } else {
      showBanner(`推进至 ${formatSimTime(report.to_ms)} (处理 ${report.events_processed} 个事件)`);
    }
    syncDomPanels();
  });

  btnAltMode.addEventListener("click", () => {
    renderer.altOverlay = !renderer.altOverlay;
    syncDomPanels();
  });

  window.addEventListener("keydown", (ev) => {
    if (ev.key === "Alt") {
      ev.preventDefault();
      renderer.altOverlay = !renderer.altOverlay;
      syncDomPanels();
    }
  });

  btnToggleInspector.addEventListener("click", () => {
    const collapsed = inspectorPane.classList.toggle("collapsed");
    btnToggleInspector.textContent = collapsed ? "展开检查器" : "收起检查器";
  });

  document.querySelectorAll<HTMLButtonElement>(".drawer-tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      const target = btn.dataset.drawer as Exclude<DrawerKind, null>;
      activeDrawer = activeDrawer === target ? null : target;
      syncDomPanels();
    });
  });

  getEl("btn-zoom-in").addEventListener("click", () => renderer.zoomBy(1.2));
  getEl("btn-zoom-out").addEventListener("click", () => renderer.zoomBy(0.84));
  getEl("btn-center-map").addEventListener("click", () => renderer.centerMap(client.view));

  // Canvas drag pan + click hit-testing
  let dragging = false;
  let dragMoved = false;
  let lastClientX = 0;
  let lastClientY = 0;

  canvas.addEventListener("mousedown", (ev) => {
    dragging = true;
    dragMoved = false;
    lastClientX = ev.clientX;
    lastClientY = ev.clientY;
  });

  window.addEventListener("mousemove", (ev) => {
    if (!dragging) return;
    const dx = ev.clientX - lastClientX;
    const dy = ev.clientY - lastClientY;
    if (Math.abs(dx) + Math.abs(dy) > 3) dragMoved = true;
    renderer.camera.panX += dx;
    renderer.camera.panY += dy;
    lastClientX = ev.clientX;
    lastClientY = ev.clientY;
  });

  window.addEventListener("mouseup", (ev) => {
    if (!dragging) return;
    dragging = false;
    if (!dragMoved && ev.target === canvas) {
      const rect = canvas.getBoundingClientRect();
      const hit = renderer.hitTest(ev.clientX - rect.left, ev.clientY - rect.top);
      client.selected = hit;
      syncDomPanels();
    }
  });

  canvas.addEventListener(
    "wheel",
    (ev) => {
      ev.preventDefault();
      const rect = canvas.getBoundingClientRect();
      renderer.zoomBy(
        ev.deltaY < 0 ? 1.12 : 0.89,
        ev.clientX - rect.left,
        ev.clientY - rect.top
      );
    },
    { passive: false }
  );

  let lastWallTime = performance.now();
  let lastDomSyncWall = 0;
  let pendingSimAdvanceMs = 0;

  const frame = (wallNow: number): void => {
    const dtWall = Math.min(100, Math.max(0, wallNow - lastWallTime));
    lastWallTime = wallNow;

    if (client.speedMultiplier > 0) {
      const simDelta = dtWall * client.speedMultiplier * 4;
      pendingSimAdvanceMs += simDelta;
      if (pendingSimAdvanceMs >= 40) {
        const step = Math.min(50_000, Math.floor(pendingSimAdvanceMs));
        pendingSimAdvanceMs -= step;
        client.advanceBy(step);
        if (wallNow - lastDomSyncWall > 140) {
          lastDomSyncWall = wallNow;
          syncDomPanels();
        }
      }
      displayTimeMs = client.view.now_ms + pendingSimAdvanceMs;
    } else {
      pendingSimAdvanceMs = 0;
      displayTimeMs = client.view.now_ms;
    }

    renderer.render(client.view, client.selected, displayTimeMs);
    requestAnimationFrame(frame);
  };

  syncDomPanels();
  requestAnimationFrame(frame);
}

bootstrap();
