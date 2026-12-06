import { renderDrawer, type DrawerKind } from "./controls.js";
import { renderColonistPortraitSvg, svgIcon, type GameIconName } from "./icons.js";
import { renderInspector, type InspectorTab } from "./inspector.js";
import { LabRenderer } from "./renderer.js";
import {
  formatSimTime,
  loadWasmKernel,
  WasmLoadError,
  WorldClient,
  type BranchComparisonReport,
  type SelectedEntity,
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
      const isSel = selectedId === w.id;
      const carryIcons: string[] = [];
      if (w.carried_sample) carryIcons.push(svgIcon("vial", 10));
      if (Object.values(w.carried_materials).reduce((a, b) => a + b, 0) > 0) {
        carryIcons.push(svgIcon("kit", 10));
      }
      if (w.carried_tool) carryIcons.push(svgIcon("sponge", 10));

      const barColor = !w.active ? "#ef4444" : w.step_zh ? "#38bdf8" : "#4ade80";

      return `<div class="colonist-tile ${isSel ? "selected" : ""} ${w.active ? "" : "paused"}" data-col-worker="${esc(w.id)}" title="${esc(w.name_zh)}：单击选中，双击镜头定位">
        <div class="colonist-portrait-frame">
          ${renderColonistPortraitSvg(w)}
          ${!w.active ? `<span class="colonist-pause-badge">停</span>` : ""}
          ${carryIcons.length > 0 ? `<div class="colonist-carry-strip">${carryIcons.join("")}</div>` : ""}
          <div class="colonist-activity-bar"><div class="colonist-activity-fill" style="width:100%;background:${barColor};"></div></div>
        </div>
        <div class="colonist-name-ribbon">${esc(w.name_zh)}</div>
        <div class="colonist-toil-strip">${esc(w.step_zh ?? "空闲")}</div>
      </div>`;
    })
    .join("");

  container.querySelectorAll<HTMLElement>("[data-col-worker]").forEach((tile) => {
    const wid = tile.dataset.colWorker!;
    tile.addEventListener("click", () => onSelectWorker(wid));
    tile.addEventListener("dblclick", () => onFocusWorker(wid));
  });
}

function decorateStaticButtons(): void {
  const drawerIcons: Record<string, GameIconName> = {
    workers: "work",
    orders: "bills",
    flow: "flow",
    ops: "save",
    log: "log"
  };
  document.querySelectorAll<HTMLButtonElement>(".drawer-tab").forEach((btn) => {
    const kind = btn.dataset.drawer;
    if (kind && drawerIcons[kind]) {
      btn.innerHTML = `${svgIcon(drawerIcons[kind], 13)}<span>${esc(btn.textContent?.trim() ?? "")}</span>`;
    }
  });

  getEl("btn-next-event").innerHTML = `${svgIcon("step", 12)}<span>单步</span>`;
  getEl("btn-alt-mode").innerHTML = `${svgIcon("alt", 12)}<span>Alt</span>`;
  getEl("btn-toggle-legend").innerHTML = `${svgIcon("legend", 12)}<span>图例</span>`;
  getEl("btn-zoom-in").innerHTML = svgIcon("zoom_in", 12);
  getEl("btn-zoom-out").innerHTML = svgIcon("zoom_out", 12);
  getEl("btn-center-map").innerHTML = `${svgIcon("center", 12)}<span>居中</span>`;
  getEl("btn-toggle-inspector").innerHTML = `${svgIcon("inspect", 12)}<span>面板</span>`;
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

  decorateStaticButtons();

  const canvas = getEl<HTMLCanvasElement>("lab-canvas");
  const renderer = new LabRenderer(canvas);

  const scenarioSelect = getEl<HTMLSelectElement>("scenario-select");
  if ([...scenarioSelect.options].some((o) => o.value === initialScenarioId)) {
    scenarioSelect.value = initialScenarioId;
  }
  const stockpilePill = getEl("stockpile-pill");
  const summaryOrders = getEl("summary-orders");
  const summaryBlocked = getEl("summary-blocked");
  const summaryReservations = getEl("summary-reservations");
  const summaryHash = getEl("summary-hash");
  const colonistBar = getEl("colonist-bar");
  const clockDisplay = getEl("clock-display");
  const clockRaw = getEl("clock-ms-raw");
  const clockStateLabel = getEl("clock-state-label");
  const btnPlayPause = getEl<HTMLButtonElement>("btn-play-pause");
  const btnNextEvent = getEl<HTMLButtonElement>("btn-next-event");
  const btnAltMode = getEl<HTMLButtonElement>("btn-alt-mode");
  const btnToggleLegend = getEl<HTMLButtonElement>("btn-toggle-legend");
  const legendPopover = getEl("legend-popover");
  const statusBanner = getEl("status-banner");
  const inspectorPane = getEl("inspector-pane");
  const inspectorTitle = getEl("inspector-title");
  const inspectorBody = getEl("inspector-body");
  const inspectorBadge = getEl("inspector-kind-badge");
  const gizmoBar = getEl("gizmo-bar");
  const btnToggleInspector = getEl("btn-toggle-inspector");
  const btnCloseInspector = getEl("btn-close-inspector");
  const drawerPanel = getEl("drawer-panel");

  let activeDrawer: DrawerKind = null;
  let activeInspectorTab: InspectorTab = "overview";
  let inspectorOpen = false;
  let legendOpen = false;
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

  const selectEntity = (sel: SelectedEntity | null): void => {
    client.selected = sel;
    if (sel) {
      inspectorOpen = true;
    } else {
      inspectorOpen = false;
    }
    syncDomPanels();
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

  const stepNextEvent = (): void => {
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
  };

  const syncDomPanels = (): void => {
    const v = client.view;
    displayTimeMs = v.now_ms;
    clockDisplay.textContent = formatSimTime(v.now_ms);
    clockRaw.textContent = `(${v.now_ms} ms)`;

    const paused = client.speedMultiplier === 0;
    clockStateLabel.textContent = paused ? "已暂停" : `运行中 ${client.speedMultiplier}×`;
    clockStateLabel.classList.toggle("paused", paused);

    summaryHash.textContent = `hash: ${v.state_hash.slice(0, 12)}…`;
    summaryHash.title = v.state_hash;

    const mat = v.materials[0];
    if (mat) {
      stockpilePill.innerHTML = `<span class="rw-readout-label">${svgIcon("kit", 12)}<span>${esc(mat.name_zh)}</span></span><span class="rw-readout-val">${mat.shelf_reservable}/${mat.shelf_available_total}${mat.issued_unconsumed > 0 ? ` +${mat.issued_unconsumed}` : ""}</span>`;
      stockpilePill.classList.toggle("warn", mat.shelf_reservable === 0);
    }

    summaryOrders.innerHTML = `<span class="rw-readout-label">${svgIcon("order", 12)}<span>实验委托</span></span><span class="rw-readout-val">${v.summary.completed_orders}/${v.summary.total_orders}</span>`;
    summaryBlocked.innerHTML = `<span class="rw-readout-label">${svgIcon("alert", 12)}<span>当前阻塞</span></span><span class="rw-readout-val">${v.summary.blocked_orders}</span>`;
    summaryBlocked.classList.toggle("danger", v.summary.blocked_orders > 0);
    summaryReservations.innerHTML = `<span class="rw-readout-label">${svgIcon("lock", 12)}<span>活跃预占锁</span></span><span class="rw-readout-val">${v.reservations.length}</span>`;

    renderColonistBar(
      colonistBar,
      v,
      client.selected?.kind === "worker" ? client.selected.id : null,
      (wid) => selectEntity({ kind: "worker", id: wid }),
      (wid) => {
        const w = client.view.workers.find((x) => x.id === wid);
        if (w) renderer.focusTile(w.pos);
        selectEntity({ kind: "worker", id: wid });
      }
    );

    btnPlayPause.innerHTML = paused
      ? `${svgIcon("play", 11)}<span>开始</span>`
      : `${svgIcon("pause", 11)}<span>暂停</span>`;
    btnPlayPause.classList.toggle("active-toggle", !paused);

    btnAltMode.classList.toggle("active-toggle", renderer.altOverlay);
    btnToggleLegend.classList.toggle("active-toggle", legendOpen);
    legendPopover.classList.toggle("hidden", !legendOpen);
    btnToggleInspector.classList.toggle("active-toggle", inspectorOpen);

    document.querySelectorAll<HTMLButtonElement>(".speed-btn").forEach((btn) => {
      const sp = Number(btn.dataset.speed);
      btn.classList.toggle("active-toggle", client.speedMultiplier === sp);
    });

    document.querySelectorAll<HTMLButtonElement>(".drawer-tab").forEach((btn) => {
      btn.classList.toggle("active-toggle", activeDrawer === btn.dataset.drawer);
    });

    document.querySelectorAll<HTMLButtonElement>("[data-ins-tab]").forEach((btn) => {
      btn.classList.toggle("active", activeInspectorTab === btn.dataset.insTab);
    });

    inspectorPane.classList.toggle("hidden", !inspectorOpen);
    if (inspectorOpen) {
      renderInspector(
        inspectorBody,
        inspectorTitle,
        inspectorBadge,
        gizmoBar,
        v,
        client.selected,
        activeInspectorTab,
        selectEntity,
        handleCommand
      );
    } else {
      gizmoBar.innerHTML = "";
    }

    renderDrawer(drawerPanel, activeDrawer, {
      view: v,
      recipeIds: scenarioMeta.recipes,
      snapshots: client.snapshots,
      lastComparison,
      onCloseDrawer: () => {
        activeDrawer = null;
        syncDomPanels();
      },
      onSelect: selectEntity,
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

  scenarioSelect.addEventListener("change", async () => {
    const id = scenarioSelect.value;
    try {
      const raw = await fetchScenarioJson(id);
      scenarioMeta = JSON.parse(raw) as LoadedScenarioMeta;
      const view = client.loadScenario(raw);
      lastComparison = null;
      inspectorOpen = false;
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

  btnNextEvent.addEventListener("click", stepNextEvent);

  btnAltMode.addEventListener("click", () => {
    renderer.altOverlay = !renderer.altOverlay;
    syncDomPanels();
  });

  btnToggleLegend.addEventListener("click", () => {
    legendOpen = !legendOpen;
    syncDomPanels();
  });

  btnToggleInspector.addEventListener("click", () => {
    inspectorOpen = !inspectorOpen;
    syncDomPanels();
  });

  btnCloseInspector.addEventListener("click", () => {
    selectEntity(null);
  });

  document.querySelectorAll<HTMLButtonElement>("[data-ins-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeInspectorTab = btn.dataset.insTab as InspectorTab;
      syncDomPanels();
    });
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

  // 原生桌面游戏快捷键 (RimWorld style)
  window.addEventListener("keydown", (ev) => {
    const tag = (ev.target as HTMLElement | null)?.tagName ?? "";
    const isInputFocused = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

    if (ev.key === "Alt") {
      ev.preventDefault();
      renderer.altOverlay = !renderer.altOverlay;
      syncDomPanels();
      return;
    }

    if (isInputFocused) return;

    if (ev.code === "Space") {
      ev.preventDefault();
      client.speedMultiplier = client.speedMultiplier === 0 ? 1 : 0;
      syncDomPanels();
    } else if (ev.key === "1") {
      client.speedMultiplier = 1;
      syncDomPanels();
    } else if (ev.key === "2") {
      client.speedMultiplier = 3;
      syncDomPanels();
    } else if (ev.key === "3") {
      client.speedMultiplier = 10;
      syncDomPanels();
    } else if (ev.key === ".") {
      stepNextEvent();
    } else if (ev.key === "Home") {
      renderer.centerMap(client.view);
    } else if (ev.key === "Escape") {
      if (activeDrawer) {
        activeDrawer = null;
        syncDomPanels();
      } else if (legendOpen) {
        legendOpen = false;
        syncDomPanels();
      } else if (inspectorOpen || client.selected) {
        selectEntity(null);
      }
    }
  });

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
      selectEntity(hit);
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
