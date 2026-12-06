import { AgentReplayController } from "./agent-replay.js";
import { renderAlertsStack } from "./alerts.js";
import {
  isPlacementLocallyValid,
  nextOrientation,
  type ArchitectState
} from "./architect.js";
import { BlueprintEditorController } from "./blueprint-editor.js";
import { renderDrawer, type DrawerKind } from "./controls.js";
import { renderColonistPortraitSvg, svgIcon, type GameIconName } from "./icons.js";
import { renderInspector, type InspectorTab } from "./inspector.js";
import { LabRenderer } from "./renderer.js";
import { ScenarioStudio } from "./scenario-studio.js";
import {
  formatSimTime,
  loadWasmKernel,
  WasmLoadError,
  WorldClient,
  type BranchComparisonReport,
  type CommandLogFile,
  type GridPos,
  type ScenarioData,
  type SelectedEntity,
  type SimCommand,
  type TileKind,
  type TimeAssignment,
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

function phaseZh(phase: string): string {
  switch (phase) {
    case "dawn":
      return "清晨";
    case "day":
      return "白昼";
    case "dusk":
      return "傍晚";
    case "night":
      return "夜间";
    default:
      return phase;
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

      const offShift = w.attendance === "off_site";
      const barColor = !w.active
        ? "#ef4444"
        : w.is_slacking
          ? "#f59e0b"
          : offShift
            ? "#64748b"
            : w.step_zh
              ? "#38bdf8"
              : "#4ade80";

      const restPct = w.needs ? Math.max(0, Math.min(100, Math.round(w.needs.rest / 10))) : null;
      const joyPct = w.needs ? Math.max(0, Math.min(100, Math.round(w.needs.joy / 10))) : null;

      return `<div class="colonist-tile ${isSel ? "selected" : ""} ${!w.active || offShift ? "paused" : ""}" data-col-worker="${esc(w.id)}" title="${esc(w.name_zh)}：单击选中，双击镜头定位">
        <div class="colonist-portrait-frame">
          ${renderColonistPortraitSvg(w)}
          ${!w.active ? `<span class="colonist-pause-badge">停</span>` : w.is_slacking ? `<span class="colonist-pause-badge" style="border-color:#f59e0b;background:rgba(146,64,14,0.92);">摸</span>` : ""}
          ${carryIcons.length > 0 ? `<div class="colonist-carry-strip">${carryIcons.join("")}</div>` : ""}
          <div class="colonist-activity-bar"><div class="colonist-activity-fill" style="width:100%;background:${barColor};"></div></div>
        </div>
        ${
          restPct !== null && joyPct !== null
            ? `<div class="colonist-mini-needs" title="精力 ${restPct}% · 娱乐 ${joyPct}%">
                <div class="colonist-mini-track"><div class="colonist-mini-fill" style="width:${restPct}%;background:${restPct < 20 ? "#ef4444" : "#38bdf8"};"></div></div>
                <div class="colonist-mini-track"><div class="colonist-mini-fill" style="width:${joyPct}%;background:${joyPct < 20 ? "#f59e0b" : "#4ade80"};"></div></div>
              </div>`
            : ""
        }
        <div class="colonist-name-ribbon">${esc(w.name_zh)}</div>
        <div class="colonist-toil-strip">${esc(w.step_zh ?? (offShift ? "休班" : "空闲"))}</div>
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
    policies: "policy",
    architect: "architect",
    workers: "work",
    schedule: "schedule",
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
  getEl("btn-room-stats").innerHTML = `${svgIcon("room_stats", 12)}<span>洁净</span>`;
  getEl("btn-toggle-legend").innerHTML = `${svgIcon("legend", 12)}<span>图例</span>`;
  getEl("btn-zoom-in").innerHTML = svgIcon("zoom_in", 12);
  getEl("btn-zoom-out").innerHTML = svgIcon("zoom_out", 12);
  getEl("btn-center-map").innerHTML = `${svgIcon("center", 12)}<span>居中</span>`;
  getEl("btn-toggle-inspector").innerHTML = `${svgIcon("inspect", 12)}<span>面板</span>`;
  getEl("btn-game-menu").innerHTML = `${svgIcon("menu", 13)}<span>菜单 Menu</span>`;
}

function buildTileEdits(start: GridPos, end: GridPos, tile: TileKind): Array<{ pos: GridPos; tile: TileKind }> {
  const edits: Array<{ pos: GridPos; tile: TileKind }> = [];
  if (tile === "wall" || tile === "door") {
    const dx = Math.abs(end.x - start.x);
    const dy = Math.abs(end.y - start.y);
    if (dx >= dy) {
      const minX = Math.min(start.x, end.x);
      const maxX = Math.max(start.x, end.x);
      for (let x = minX; x <= maxX; x++) edits.push({ pos: { x, y: start.y }, tile });
    } else {
      const minY = Math.min(start.y, end.y);
      const maxY = Math.max(start.y, end.y);
      for (let y = minY; y <= maxY; y++) edits.push({ pos: { x: start.x, y }, tile });
    }
  } else {
    const minX = Math.min(start.x, end.x);
    const maxX = Math.max(start.x, end.x);
    const minY = Math.min(start.y, end.y);
    const maxY = Math.max(start.y, end.y);
    for (let y = minY; y <= maxY; y++) {
      for (let x = minX; x <= maxX; x++) {
        edits.push({ pos: { x, y }, tile });
      }
    }
  }
  return edits.slice(0, 128);
}

async function bootstrap(): Promise<void> {
  const fatalOverlay = getEl("wasm-fatal-overlay");
  const fatalMessage = getEl("wasm-fatal-message");
  getEl("btn-reload-page").addEventListener("click", () => window.location.reload());

  const params = new URLSearchParams(window.location.search);
  const wasmOverride = params.get("wasm_url") || undefined;
  const initialScenarioId = params.get("scenario") || "pd_campus_v3";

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
  let currentScenarioJson = scenarioJson;
  let scenarioMeta = JSON.parse(scenarioJson) as LoadedScenarioMeta;

  decorateStaticButtons();

  const canvas = getEl<HTMLCanvasElement>("lab-canvas");
  const renderer = new LabRenderer(canvas);
  const agentReplay = new AgentReplayController();

  const pauseVignette = getEl("pause-vignette");
  const stockpilePill = getEl("stockpile-pill");
  const summaryOrders = getEl("summary-orders");
  const summaryBlocked = getEl("summary-blocked");
  const summaryReservations = getEl("summary-reservations");
  const summaryHash = getEl("summary-hash");
  const menuScenarioHash = getEl("menu-scenario-hash");
  const gameMenuOverlay = getEl("game-menu-overlay");
  const btnGameMenu = getEl("btn-game-menu");
  const btnCloseGameMenu = getEl("btn-close-game-menu");
  const btnResumeGame = getEl("btn-resume-game");
  const btnOpenScenarioStudio = getEl("btn-open-scenario-studio");
  const btnOpenBlueprintEditor = getEl("btn-open-blueprint-editor");
  const btnToggleGodMode = getEl("btn-toggle-god-mode");
  const btnWatchAiDemo = getEl("btn-watch-ai-demo");
  const btnMenuOpenSaves = getEl("btn-menu-open-saves");
  const btnMenuCenterMap = getEl("btn-menu-center-map");
  const godModeBanner = getEl("god-mode-banner");
  const btnExportGodScenario = getEl("btn-export-god-scenario");
  const btnExitGodMode = getEl("btn-exit-god-mode");
  const agentReplayBanner = getEl("agent-replay-banner");
  const agentReplayStatus = getEl("agent-replay-status");
  const btnStopAgentReplay = getEl("btn-stop-agent-replay");
  const blueprintEditorHud = getEl("blueprint-editor-hud");
  const scenarioStudioOverlay = getEl("scenario-studio-overlay");
  const resourceReadout = getEl("resource-readout");
  const colonistBarWrap = getEl("colonist-bar-wrap");
  const hudBottomLeft = getEl("hud-bottom-left");
  const hudBottomRight = getEl("hud-bottom-right");
  const drawerBar = getEl("drawer-bar");
  const colonistBar = getEl("colonist-bar");
  const alertsStack = getEl("alerts-stack");
  const clockDisplay = getEl("clock-display");
  const clockRaw = getEl("clock-ms-raw");
  const clockStateLabel = getEl("clock-state-label");
  const btnPlayPause = getEl<HTMLButtonElement>("btn-play-pause");
  const btnNextEvent = getEl<HTMLButtonElement>("btn-next-event");
  const btnAltMode = getEl<HTMLButtonElement>("btn-alt-mode");
  const btnRoomStats = getEl<HTMLButtonElement>("btn-room-stats");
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
  const hoverReadout = getEl("hover-readout");

  let currentScenarioId = initialScenarioId;
  let gameMenuOpen = false;
  let activeDrawer: DrawerKind = null;
  let activeInspectorTab: InspectorTab = "overview";
  let inspectorOpen = false;
  let legendOpen = false;
  let lastComparison: BranchComparisonReport | null = null;
  let bannerTimer: number | null = null;
  let displayTimeMs = client.view.now_ms;

  const architectState: ArchitectState = {
    activeTool: null,
    orientation: "south",
    roomLabelInput: ""
  };
  let activeScheduleBrush: TimeAssignment = "work";
  let scheduleClipboard: TimeAssignment[] | null = null;

  const showBanner = (msg: string, isError = false): void => {
    statusBanner.textContent = msg;
    statusBanner.classList.remove("hidden", "error");
    if (isError) statusBanner.classList.add("error");
    if (bannerTimer !== null) window.clearTimeout(bannerTimer);
    bannerTimer = window.setTimeout(() => statusBanner.classList.add("hidden"), 4500);
  };

  const focusEntity = (sel: SelectedEntity): void => {
    const v = client.view;
    if (sel.kind === "worker") {
      const w = v.workers.find((x) => x.id === sel.id);
      if (w) renderer.focusTile(w.pos);
    } else if (sel.kind === "station") {
      const st = v.stations.find((x) => x.id === sel.id);
      if (st) renderer.focusTile(st.entry_pos);
    } else if (sel.kind === "sample") {
      const smp = v.samples.find((s) => s.id === sel.id);
      if (smp) {
        const st = v.stations.find((s) => s.id === smp.holder_id);
        const w = v.workers.find((x) => x.id === smp.holder_id);
        if (st) renderer.focusTile(st.entry_pos);
        else if (w) renderer.focusTile(w.pos);
      }
    }
  };

  const selectEntity = (sel: SelectedEntity | null): void => {
    client.selected = sel;
    inspectorOpen = sel !== null;
    syncDomPanels();
  };

  const handleCommand = (cmd: SimCommand): void => {
    try {
      const outcome = client.applyUiCommand(cmd);
      showBanner(outcome.message_zh, !outcome.accepted);
      syncDomPanels();
    } catch (err) {
      showBanner(`命令执行失败：${String(err)}`, true);
    }
  };

  const updateHoverReadout = (): void => {
    const tile = renderer.hoverTile;
    if (!tile) {
      hoverReadout.textContent = "";
      return;
    }
    const v = client.view;
    const room = v.map.rooms.find(
      (r) =>
        (r.cells && r.cells.some((c) => c.x === tile.x && c.y === tile.y)) ||
        (tile.x >= r.x && tile.x < r.x + r.width && tile.y >= r.y && tile.y < r.y + r.height)
    );
    const st = v.stations.find((s) =>
      s.footprint.some((p) => p.x === tile.x && p.y === tile.y)
    );
    const worker = v.workers.find((w) => w.pos.x === tile.x && w.pos.y === tile.y);
    const extra = worker
      ? `${worker.name_zh}`
      : st
        ? `${st.name_zh}`
        : room
          ? `${room.name_zh} (${((room.work_speed_permille ?? 1000) / 1000).toFixed(2)}×)`
          : "走廊/室外";
    hoverReadout.textContent = `(${tile.x},${tile.y}) ${extra}`;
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

    if (v.calendar) {
      const hh = String(v.calendar.hour_of_day).padStart(2, "0");
      const mm = String(v.calendar.minute_of_hour).padStart(2, "0");
      clockDisplay.textContent = `第 ${v.calendar.day_index} 天 · ${hh}:${mm}`;
    } else {
      clockDisplay.textContent = formatSimTime(v.now_ms);
    }
    clockRaw.textContent = `(${v.now_ms} ms)`;

    const paused = client.speedMultiplier === 0;
    pauseVignette.classList.toggle("hidden", !paused);
    clockStateLabel.textContent = paused
      ? v.calendar
        ? `已暂停 · ${phaseZh(v.calendar.phase_of_day)}`
        : "已暂停"
      : v.calendar
        ? `${phaseZh(v.calendar.phase_of_day)} · ${client.speedMultiplier}×`
        : `运行中 ${client.speedMultiplier}×`;
    clockStateLabel.classList.toggle("paused", paused);

    summaryHash.textContent = `state: ${v.state_hash.slice(0, 14)}…`;
    summaryHash.title = v.state_hash;
    menuScenarioHash.textContent = `scenario: ${v.scenario_hash.slice(0, 14)}…`;
    menuScenarioHash.title = v.scenario_hash;

    const bpActive = blueprintEditor.active;
    resourceReadout.classList.toggle("hidden", bpActive);
    colonistBarWrap.classList.toggle("hidden", bpActive);
    hudBottomLeft.classList.toggle("hidden", bpActive);
    alertsStack.classList.toggle("hidden", bpActive);
    hudBottomRight.classList.toggle("hidden", bpActive);
    drawerBar.classList.toggle("hidden", bpActive);
    if (bpActive) {
      drawerPanel.classList.add("hidden");
      gameMenuOverlay.classList.add("hidden");
      godModeBanner.classList.add("hidden");
      agentReplayBanner.classList.add("hidden");
      pauseVignette.classList.add("hidden");
      return;
    }

    gameMenuOverlay.classList.toggle("hidden", !gameMenuOpen);
    btnGameMenu.classList.toggle("active-toggle", gameMenuOpen);
    godModeBanner.classList.toggle("hidden", !v.god_mode);
    document.querySelector<HTMLElement>('[data-drawer="architect"]')?.classList.toggle("hidden", !v.god_mode);
    if (!v.god_mode && activeDrawer === "architect") {
      activeDrawer = null;
      architectState.activeTool = null;
      renderer.architectTool = null;
      renderer.dragStartTile = null;
    }
    btnToggleGodMode.textContent = v.god_mode
      ? "退出开发者模式 (开启中)"
      : "开启开发者模式";
    btnToggleGodMode.classList.toggle("rw-btn-danger", v.god_mode);

    agentReplayBanner.classList.toggle("hidden", !agentReplay.active);
    if (agentReplay.active) {
      agentReplayStatus.textContent = `${agentReplay.label} · ${agentReplay.cursor}/${agentReplay.records.length} · ${agentReplay.lastActionZh}`;
    }

    document.querySelectorAll<HTMLButtonElement>("[data-load-scenario]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.loadScenario === currentScenarioId);
    });

    const totalReservable = v.materials.reduce((s, m) => s + m.shelf_reservable, 0);
    const totalShelf = v.materials.reduce((s, m) => s + m.shelf_available_total, 0);
    const totalIssued = v.materials.reduce((s, m) => s + m.issued_unconsumed, 0);
    if (v.materials.length === 1) {
      const mat = v.materials[0]!;
      stockpilePill.innerHTML = `<span class="rw-readout-label">${svgIcon("kit", 12)}<span>${esc(mat.name_zh)}</span></span><span class="rw-readout-val">${mat.shelf_reservable}/${mat.shelf_available_total}${mat.issued_unconsumed > 0 ? ` +${mat.issued_unconsumed}` : ""}</span>`;
      stockpilePill.classList.toggle("warn", mat.shelf_reservable === 0);
    } else {
      stockpilePill.innerHTML = `<span class="rw-readout-label">${svgIcon("kit", 12)}<span>试剂耗材(${v.materials.length}类)</span></span><span class="rw-readout-val">${totalReservable}/${totalShelf}${totalIssued > 0 ? ` +${totalIssued}` : ""}</span>`;
      stockpilePill.classList.toggle("warn", v.materials.some((m) => m.shelf_reservable === 0));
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

    renderAlertsStack(alertsStack, v, (picked) => {
      focusEntity(picked);
      selectEntity(picked);
    });

    btnPlayPause.innerHTML = paused
      ? `${svgIcon("play", 11)}<span>开始</span>`
      : `${svgIcon("pause", 11)}<span>暂停</span>`;
    btnPlayPause.classList.toggle("active-toggle", !paused);

    btnAltMode.classList.toggle("active-toggle", renderer.altOverlay);
    btnRoomStats.classList.toggle("active-toggle", renderer.showRoomStats);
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

    renderer.architectTool = architectState.activeTool;
    renderer.architectOrientation = architectState.orientation;

    renderDrawer(drawerPanel, activeDrawer, {
      view: v,
      recipeIds: scenarioMeta.recipes,
      snapshots: client.snapshots,
      lastComparison,
      architect: architectState,
      activeScheduleBrush,
      scheduleClipboard,
      onCloseDrawer: () => {
        activeDrawer = null;
        architectState.activeTool = null;
        renderer.architectTool = null;
        renderer.dragStartTile = null;
        syncDomPanels();
      },
      onSelect: (sel) => {
        focusEntity(sel);
        selectEntity(sel);
      },
      onCommand: handleCommand,
      onPickArchitectTool: (tool) => {
        architectState.activeTool = tool;
        renderer.architectTool = tool;
        renderer.dragStartTile = null;
        syncDomPanels();
      },
      onRotateArchitect: () => {
        architectState.orientation = nextOrientation(architectState.orientation);
        renderer.architectOrientation = architectState.orientation;
        syncDomPanels();
      },
      onRoomLabelChange: (label) => {
        architectState.roomLabelInput = label;
      },
      onSetScheduleBrush: (a) => {
        activeScheduleBrush = a;
        syncDomPanels();
      },
      onCopySchedule: (hours) => {
        scheduleClipboard = hours;
        showBanner("已复制该研究员 24 小时排班模板，可点击其他行「粘贴」。");
        syncDomPanels();
      },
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
      },
      onStartAgentDemoReplay: () => {
        void startDemoAiReplay();
      },
      onImportAgentReplayJson: (jsonText) => {
        importAgentReplayJson(jsonText);
      }
    });
  };

  const applyLoadedScenarioRaw = (raw: string, idHint?: string): void => {
    scenarioMeta = JSON.parse(raw) as LoadedScenarioMeta;
    const view = client.loadScenario(raw);
    currentScenarioJson = raw;
    currentScenarioId = idHint ?? view.scenario_id;
    agentReplay.stop();
    lastComparison = null;
    inspectorOpen = false;
    gameMenuOpen = false;
    activeDrawer = null;
    architectState.activeTool = null;
    renderer.architectTool = null;
    renderer.blueprintDiagnostics = [];
    renderer.highlightedKind = null;
    renderer.centerMap(view);
    showBanner(`已加载场景「${view.scenario_name_zh}」`);
    syncDomPanels();
  };

  const tryValidView = (json: string): WorldView | null => {
    try {
      const tmp = new bindings.WasmWorld(json);
      const v = JSON.parse(tmp.view_json()) as WorldView;
      tmp.free();
      return v;
    } catch {
      return null;
    }
  };

  let openedBlueprintFromMenu = false;
  let returnToStudioPage: "scenario" | "pawns" = "scenario";

  const blueprintEditor = new BlueprintEditorController(blueprintEditorHud, renderer, {
    validateFn: (json) => client.validateScenarioJson(json),
    tryValidView,
    onSaveAndReturn: (updated) => {
      blueprintEditor.close();
      if (openedBlueprintFromMenu) {
        studio.open(JSON.stringify(updated, null, 2), returnToStudioPage);
      } else {
        studio.returnFromBlueprint(updated, returnToStudioPage);
      }
      syncDomPanels();
      showBanner("蓝图修改已保存至当前立项草稿。");
    },
    onLaunchDirect: (updated) => {
      blueprintEditor.close();
      applyLoadedScenarioRaw(JSON.stringify(updated, null, 2));
    },
    onCancel: () => {
      blueprintEditor.close();
      if (openedBlueprintFromMenu) {
        gameMenuOpen = true;
      } else {
        const draft = studio.getDraft() ?? (JSON.parse(currentScenarioJson) as ScenarioData);
        studio.returnFromBlueprint(draft, returnToStudioPage);
      }
      syncDomPanels();
    },
    onNotify: showBanner
  });

  const studio = new ScenarioStudio(
    scenarioStudioOverlay,
    (json) => client.validateScenarioJson(json),
    tryValidView,
    (launchedJson, startInGodMode) => {
      try {
        applyLoadedScenarioRaw(launchedJson);
        if (startInGodMode) {
          handleCommand({ kind: "set_god_mode", enabled: true });
        }
      } catch (err) {
        showBanner(`启动自定义剧本失败：${String(err)}`, true);
      }
    },
    (draft, focusWorkerIdx) => {
      openedBlueprintFromMenu = false;
      returnToStudioPage = focusWorkerIdx !== undefined ? "pawns" : "scenario";
      blueprintEditor.open(draft, focusWorkerIdx);
      syncDomPanels();
    },
    fetchScenarioJson,
    () => {
      syncDomPanels();
    },
    showBanner
  );

  const loadScenarioById = async (id: string): Promise<void> => {
    try {
      const raw = await fetchScenarioJson(id);
      applyLoadedScenarioRaw(raw, id);
    } catch (err) {
      showBanner(`切换场景失败：${String(err)}`, true);
    }
  };

  const importAgentReplayJson = (jsonText: string): void => {
    try {
      const parsed = JSON.parse(jsonText) as CommandLogFile;
      if (!Array.isArray(parsed.records)) {
        throw new Error("JSON 缺少 records 数组");
      }
      agentReplay.start(parsed, "自定义 AI 决策轨迹");
      client.speedMultiplier = 10;
      gameMenuOpen = false;
      syncDomPanels();
      showBanner(`已载入 ${parsed.records.length} 条 AI 决策轨迹，开始 10× 自动重放。`);
    } catch (err) {
      showBanner(`解析 AI 轨迹失败：${String(err)}`, true);
    }
  };

  const startDemoAiReplay = async (): Promise<void> => {
    try {
      const resp = await fetch("./fixtures/commands/agent_campus_v3_demo.json");
      if (!resp.ok) {
        throw new Error(`HTTP ${resp.status}`);
      }
      const log = (await resp.json()) as CommandLogFile;
      await loadScenarioById("pd_campus_v3");
      agentReplay.start(log, "v0.4 智能体 Demo (pd_campus_v3)");
      client.speedMultiplier = 10;
      syncDomPanels();
      showBanner("已启动 AI 智能体运营回放（10×），可在左上角与顶部观察决策节奏！");
    } catch (err) {
      showBanner(`加载 AI Demo 轨迹失败：${String(err)}`, true);
    }
  };

  btnGameMenu.addEventListener("click", () => {
    gameMenuOpen = !gameMenuOpen;
    syncDomPanels();
  });

  btnCloseGameMenu.addEventListener("click", () => {
    gameMenuOpen = false;
    syncDomPanels();
  });

  btnResumeGame.addEventListener("click", () => {
    gameMenuOpen = false;
    syncDomPanels();
  });

  gameMenuOverlay.addEventListener("click", (ev) => {
    if (ev.target === gameMenuOverlay) {
      gameMenuOpen = false;
      syncDomPanels();
    }
  });

  btnMenuOpenSaves.addEventListener("click", () => {
    gameMenuOpen = false;
    activeDrawer = "ops";
    syncDomPanels();
  });

  btnMenuCenterMap.addEventListener("click", () => {
    gameMenuOpen = false;
    renderer.centerMap(client.view);
    syncDomPanels();
  });

  btnOpenScenarioStudio.addEventListener("click", () => {
    gameMenuOpen = false;
    studio.open(currentScenarioJson);
    syncDomPanels();
  });

  btnOpenBlueprintEditor.addEventListener("click", () => {
    gameMenuOpen = false;
    openedBlueprintFromMenu = true;
    returnToStudioPage = "scenario";
    const parsed = JSON.parse(currentScenarioJson) as ScenarioData;
    blueprintEditor.open(parsed);
    syncDomPanels();
  });

  btnToggleGodMode.addEventListener("click", () => {
    gameMenuOpen = false;
    handleCommand({ kind: "set_god_mode", enabled: !client.view.god_mode });
  });

  btnExitGodMode.addEventListener("click", () => {
    handleCommand({ kind: "set_god_mode", enabled: false });
  });

  btnExportGodScenario.addEventListener("click", () => {
    const exported = client.exportCurrentScenarioJson(
      `${client.view.scenario_id}_edited`,
      `${client.view.scenario_name_zh}（自建改装）`
    );
    studio.open(exported);
    syncDomPanels();
    showBanner("已将当前布局与配置导入剧本立项草稿。");
  });

  btnWatchAiDemo.addEventListener("click", () => {
    void startDemoAiReplay();
  });

  btnStopAgentReplay.addEventListener("click", () => {
    agentReplay.stop();
    syncDomPanels();
    showBanner("已停止 AI 轨迹回放，接管控制权。");
  });

  document.querySelectorAll<HTMLButtonElement>("[data-load-scenario]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.loadScenario;
      if (id) void loadScenarioById(id);
    });
  });

  btnPlayPause.addEventListener("click", () => {
    client.speedMultiplier = client.speedMultiplier === 0 ? 1 : 0;
    syncDomPanels();
  });

  document.querySelectorAll<HTMLButtonElement>(".speed-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      client.speedMultiplier = Number(btn.dataset.speed) as 1 | 3 | 10 | 30;
      syncDomPanels();
    });
  });

  btnNextEvent.addEventListener("click", stepNextEvent);

  btnAltMode.addEventListener("click", () => {
    renderer.altOverlay = !renderer.altOverlay;
    syncDomPanels();
  });

  btnRoomStats.addEventListener("click", () => {
    renderer.showRoomStats = !renderer.showRoomStats;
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
      if (activeDrawer !== "architect") {
        architectState.activeTool = null;
        renderer.architectTool = null;
        renderer.dragStartTile = null;
      }
      syncDomPanels();
    });
  });

  getEl("btn-zoom-in").addEventListener("click", () => renderer.zoomBy(1.2));
  getEl("btn-zoom-out").addEventListener("click", () => renderer.zoomBy(0.84));
  getEl("btn-center-map").addEventListener("click", () => renderer.centerMap(client.view));

  const cycleWorker = (dir: number): void => {
    const ws = client.view.workers;
    if (ws.length === 0) return;
    const curIdx =
      client.selected?.kind === "worker"
        ? ws.findIndex((w) => w.id === client.selected!.id)
        : -1;
    const nextIdx = (curIdx + dir + ws.length) % ws.length;
    const picked = ws[nextIdx]!;
    renderer.focusTile(picked.pos);
    selectEntity({ kind: "worker", id: picked.id });
  };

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
    } else if (ev.key === "4") {
      client.speedMultiplier = 30;
      syncDomPanels();
    } else if (ev.key === ".") {
      stepNextEvent();
    } else if (ev.key === "[") {
      cycleWorker(-1);
    } else if (ev.key === "]" || ev.key === "Tab") {
      ev.preventDefault();
      cycleWorker(1);
    } else if ((ev.key === "r" || ev.key === "R") && (blueprintEditor.active || architectState.activeTool || activeDrawer === "architect")) {
      if (blueprintEditor.active) {
        blueprintEditor.rotateOrientation();
      } else {
        architectState.orientation = nextOrientation(architectState.orientation);
        renderer.architectOrientation = architectState.orientation;
        syncDomPanels();
      }
    } else if (ev.key === "Home") {
      renderer.centerMap(blueprintEditor.active && blueprintEditor.previewView ? blueprintEditor.previewView : client.view);
    } else if (ev.key === "Escape") {
      if (blueprintEditor.active) {
        blueprintEditor.handleEscape();
        syncDomPanels();
      } else if (studio.isOpen()) {
        studio.close();
        syncDomPanels();
      } else if (gameMenuOpen) {
        gameMenuOpen = false;
        syncDomPanels();
      } else if (architectState.activeTool) {
        architectState.activeTool = null;
        renderer.architectTool = null;
        renderer.dragStartTile = null;
        syncDomPanels();
      } else if (activeDrawer) {
        activeDrawer = null;
        syncDomPanels();
      } else if (legendOpen) {
        legendOpen = false;
        syncDomPanels();
      } else if (inspectorOpen || client.selected) {
        selectEntity(null);
      } else {
        gameMenuOpen = true;
        syncDomPanels();
      }
    }
  });

  // Canvas drag pan / Architect blueprint paint / click hit-testing / double-click highlight
  let dragging = false;
  let dragMoved = false;
  let lastClientX = 0;
  let lastClientY = 0;

  canvas.addEventListener("contextmenu", (ev) => {
    if (blueprintEditor.active && blueprintEditor.cancelActiveTool()) {
      ev.preventDefault();
      return;
    }
    if (architectState.activeTool) {
      ev.preventDefault();
      architectState.activeTool = null;
      renderer.architectTool = null;
      renderer.dragStartTile = null;
      syncDomPanels();
    }
  });

  canvas.addEventListener("mousedown", (ev) => {
    const activeView = blueprintEditor.active && blueprintEditor.previewView ? blueprintEditor.previewView : client.view;
    if (ev.button === 0 && blueprintEditor.active && blueprintEditor.isPaintingMode()) {
      const rect = canvas.getBoundingClientRect();
      const tile = renderer.screenToTile(ev.clientX - rect.left, ev.clientY - rect.top, activeView);
      if (blueprintEditor.handleCanvasMouseDown(tile)) return;
      return;
    }
    if (ev.button === 0 && architectState.activeTool) {
      const rect = canvas.getBoundingClientRect();
      const tile = renderer.screenToTile(ev.clientX - rect.left, ev.clientY - rect.top, client.view);
      if (tile && architectState.activeTool.mode === "tile") {
        renderer.dragStartTile = tile;
      }
      return;
    }
    dragging = true;
    dragMoved = false;
    lastClientX = ev.clientX;
    lastClientY = ev.clientY;
  });

  canvas.addEventListener("mouseleave", () => {
    renderer.hoverTile = null;
    renderer.hoverEntity = null;
    updateHoverReadout();
  });

  window.addEventListener("mousemove", (ev) => {
    const activeView = blueprintEditor.active && blueprintEditor.previewView ? blueprintEditor.previewView : client.view;
    const rect = canvas.getBoundingClientRect();
    if (ev.target === canvas) {
      const cx = ev.clientX - rect.left;
      const cy = ev.clientY - rect.top;
      renderer.hoverTile = renderer.screenToTile(cx, cy, activeView);
      renderer.hoverEntity =
        (blueprintEditor.active && blueprintEditor.isPaintingMode()) || architectState.activeTool
          ? null
          : renderer.hitTest(cx, cy);
      if (!blueprintEditor.active) updateHoverReadout();
    }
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
    if (ev.button === 0 && blueprintEditor.active && blueprintEditor.isPaintingMode() && ev.target === canvas) {
      const activeView = blueprintEditor.previewView ?? client.view;
      const rect = canvas.getBoundingClientRect();
      const tile = renderer.screenToTile(ev.clientX - rect.left, ev.clientY - rect.top, activeView);
      blueprintEditor.handleCanvasClickOrDrop(tile, null);
      return;
    }
    if (ev.button === 0 && architectState.activeTool && ev.target === canvas) {
      const rect = canvas.getBoundingClientRect();
      const tile = renderer.screenToTile(ev.clientX - rect.left, ev.clientY - rect.top, client.view);
      const tool = architectState.activeTool;
      if (tile) {
        if (tool.mode === "tile") {
          const start = renderer.dragStartTile ?? tile;
          renderer.dragStartTile = null;
          const edits = buildTileEdits(start, tile, tool.tile);
          const lbl = architectState.roomLabelInput.trim();
          handleCommand({
            kind: "paint_tiles",
            edits,
            room_label_zh: lbl.length > 0 ? lbl : null
          });
        } else if (tool.mode === "station") {
          const ok = isPlacementLocallyValid(
            client.view,
            tool.stationKind,
            tile,
            architectState.orientation
          );
          if (!ok) {
            showBanner("该坐标空间不足或与既有设备/墙体冲突，请换位或按 R 旋转。", true);
          } else {
            handleCommand({
              kind: "place_station",
              station_kind: tool.stationKind,
              top_left: tile,
              orientation: architectState.orientation
            });
          }
        } else if (tool.mode === "demolish") {
          const st = client.view.stations.find((s) =>
            s.footprint.some((p) => p.x === tile.x && p.y === tile.y)
          );
          if (st) {
            handleCommand({ kind: "demolish_station", station_id: st.id });
          } else {
            showBanner("请点击需要拆除的设备格位。", true);
          }
        }
      }
      return;
    }

    if (!dragging) return;
    dragging = false;
    if (!dragMoved && ev.target === canvas) {
      const rect = canvas.getBoundingClientRect();
      const cx = ev.clientX - rect.left;
      const cy = ev.clientY - rect.top;
      const hit = renderer.hitTest(cx, cy);
      if (blueprintEditor.active) {
        const activeView = blueprintEditor.previewView ?? client.view;
        const tile = renderer.screenToTile(cx, cy, activeView);
        blueprintEditor.handleCanvasClickOrDrop(tile, hit);
        return;
      }
      if (!hit) renderer.highlightedKind = null;
      selectEntity(hit);
    }
  });

  canvas.addEventListener("dblclick", (ev) => {
    if (architectState.activeTool) return;
    const rect = canvas.getBoundingClientRect();
    const hit = renderer.hitTest(ev.clientX - rect.left, ev.clientY - rect.top);
    if (hit?.kind === "station") {
      const st = client.view.stations.find((s) => s.id === hit.id);
      if (st) {
        renderer.highlightedKind = renderer.highlightedKind === st.kind ? null : st.kind;
        showBanner(
          renderer.highlightedKind
            ? `已高亮所有「${st.kind_zh}」同类设备（点击空白处取消）`
            : "已取消同类设备高亮"
        );
      }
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

    if (blueprintEditor.active && blueprintEditor.previewView) {
      renderer.render(blueprintEditor.previewView, blueprintEditor.selected, 0);
      requestAnimationFrame(frame);
      return;
    }

    if (!studio.isOpen() && client.speedMultiplier > 0) {
      const simDelta = dtWall * client.speedMultiplier * 4;
      pendingSimAdvanceMs += simDelta;
      if (pendingSimAdvanceMs >= 40) {
        const step = Math.min(50_000, Math.floor(pendingSimAdvanceMs));
        pendingSimAdvanceMs -= step;
        if (agentReplay.active) {
          agentReplay.advanceWithReplay(client, client.view.now_ms + step, (msg) => {
            showBanner(msg);
          });
        } else {
          client.advanceBy(step);
        }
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
