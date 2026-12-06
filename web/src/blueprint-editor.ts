import {
  isPlacementLocallyValid,
  nextOrientation,
  orientationLabelZh,
  stationBlueprintGeometry,
  type ArchitectTool
} from "./architect.js";
import { svgIcon } from "./icons.js";
import type { LabRenderer } from "./renderer.js";
import {
  availabilityLabelZh,
  buildPreviewWorldView,
  detectStationOrientation,
  stationKindLabelZh
} from "./scenario-preview.js";
import type {
  GridPos,
  Orientation,
  ScenarioData,
  ScenarioValidationReport,
  SelectedEntity,
  StationAvailability,
  StationKind,
  TileKind,
  WorldView
} from "./world-client.js";

type BlueprintGroupKey = "select" | "structure" | "process" | "logistics" | "colony" | "demolish";

export interface BlueprintCallbacks {
  validateFn: (json: string) => ScenarioValidationReport;
  tryValidView: (json: string) => WorldView | null;
  onSaveAndReturn: (updated: ScenarioData) => void;
  onLaunchDirect: (updated: ScenarioData) => void;
  onCancel: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const PALETTE_GROUPS: Array<{
  key: BlueprintGroupKey;
  label: string;
  tools: ArchitectTool[];
}> = [
  { key: "select", label: "选择与调整", tools: [] },
  {
    key: "structure",
    label: "墙体与地面",
    tools: [
      { mode: "tile", tile: "floor", label: "洁净地板", desc: "拖拽铺设室内可通行地板" },
      { mode: "tile", tile: "wall", label: "隔断墙体", desc: "拖拽围合封闭房间" },
      { mode: "tile", tile: "door", label: "自动感应门", desc: "打通走廊与功能室通道" },
      { mode: "tile", tile: "outdoor", label: "室外扩建区", desc: "恢复为待规划室外空地" }
    ]
  },
  {
    key: "process",
    label: "核心工艺台",
    tools: [
      { mode: "station", stationKind: "buffer_prep", label: "配液安全柜", desc: "3×2 · 配液缓冲" },
      { mode: "station", stationKind: "prep", label: "样品制备台", desc: "3×2 · 制样前处理" },
      { mode: "station", stationKind: "centrifuge", label: "高速离心机", desc: "3×2 · 离心收获" },
      { mode: "station", stationKind: "chromatography", label: "层析纯化", desc: "3×2 · 蛋白捕获精纯" },
      { mode: "station", stationKind: "tff", label: "超滤系统", desc: "3×2 · 浓缩换液" },
      { mode: "station", stationKind: "analytics", label: "UPLC 分析仪", desc: "3×2 · 质控放行检测" }
    ]
  },
  {
    key: "logistics",
    label: "仓储与洗消",
    tools: [
      { mode: "station", stationKind: "storage", label: "冷链物料库", desc: "4×2 · 试剂与原样货架" },
      { mode: "station", stationKind: "archive", label: "超低温留样柜", desc: "4×2 · 成品归档入库" },
      { mode: "station", stationKind: "tool_dock", label: "CIP 洗消站", desc: "4×2 · 自动配套洗消套件" }
    ]
  },
  {
    key: "colony",
    label: "考勤与生活",
    tools: [
      { mode: "station", stationKind: "campus_gate", label: "园区门禁", desc: "2×1 · 人员上下班通道" },
      { mode: "station", stationKind: "timeclock", label: "考勤打卡机", desc: "1×1 · 打卡交接终端" },
      { mode: "station", stationKind: "cafeteria", label: "员工餐厅", desc: "3×2 · 用餐恢复" },
      { mode: "station", stationKind: "lounge", label: "咖啡休息角", desc: "3×2 · 放松与精力恢复" },
      { mode: "station", stationKind: "restroom", label: "独立卫生间", desc: "2×2 · 生理需求设施" }
    ]
  },
  {
    key: "demolish",
    label: "拆除设备",
    tools: [{ mode: "demolish", label: "点击拆除设备", desc: "移除点击的已放置设备" }]
  }
];

function defaultCleanMs(kind: StationKind): number {
  switch (kind) {
    case "buffer_prep":
    case "prep":
      return 15_000;
    case "centrifuge":
      return 20_000;
    case "chromatography":
    case "tff":
      return 25_000;
    case "analytics":
      return 22_000;
    default:
      return 0;
  }
}

export class BlueprintEditorController {
  public active = false;
  public draft: ScenarioData | null = null;
  public previewView: WorldView | null = null;
  public selected: SelectedEntity | null = null;

  private activeGroup: BlueprintGroupKey = "select";
  private activeTool: ArchitectTool | null = null;
  private orientation: Orientation = "south";
  private report: ScenarioValidationReport = { valid: true, diagnostics: [] };
  private movingWorkerId: string | null = null;

  constructor(
    private readonly hudRoot: HTMLElement,
    private readonly renderer: LabRenderer,
    private readonly cb: BlueprintCallbacks
  ) {}

  public open(source: ScenarioData, initialFocusWorkerIdx?: number): void {
    this.draft = JSON.parse(JSON.stringify(source)) as ScenarioData;
    this.active = true;
    this.activeGroup = "select";
    this.activeTool = null;
    this.orientation = "south";
    this.movingWorkerId = null;

    if (initialFocusWorkerIdx !== undefined && this.draft.workers[initialFocusWorkerIdx]) {
      const w = this.draft.workers[initialFocusWorkerIdx]!;
      this.selected = { kind: "worker", id: w.id };
      this.movingWorkerId = w.id;
    } else {
      this.selected = null;
    }

    this.recompute(true);
    if (this.previewView) {
      this.renderer.centerMap(this.previewView);
    }
    this.renderHud();
  }

  public close(): void {
    this.active = false;
    this.activeTool = null;
    this.movingWorkerId = null;
    this.renderer.architectTool = null;
    this.renderer.dragStartTile = null;
    this.renderer.blueprintDiagnostics = [];
    this.hudRoot.classList.add("hidden");
    this.hudRoot.innerHTML = "";
  }

  public rotateOrientation(): void {
    if (!this.active) return;
    this.orientation = nextOrientation(this.orientation);
    this.renderer.architectOrientation = this.orientation;
    this.renderHud();
  }

  public handleEscape(): boolean {
    if (!this.active) return false;
    if (this.movingWorkerId) {
      this.movingWorkerId = null;
      this.renderHud();
      return true;
    }
    if (this.activeTool) {
      this.activeTool = null;
      this.activeGroup = "select";
      this.renderer.architectTool = null;
      this.renderer.dragStartTile = null;
      this.renderHud();
      return true;
    }
    if (this.selected) {
      this.selected = null;
      this.renderHud();
      return true;
    }
    this.cb.onCancel();
    return true;
  }

  public cancelActiveTool(): boolean {
    if (!this.active) return false;
    if (this.movingWorkerId || this.activeTool) {
      this.movingWorkerId = null;
      this.activeTool = null;
      this.activeGroup = "select";
      this.renderer.architectTool = null;
      this.renderer.dragStartTile = null;
      this.renderHud();
      return true;
    }
    return false;
  }

  public isPaintingMode(): boolean {
    return Boolean(this.activeTool || this.movingWorkerId);
  }

  public handleCanvasMouseDown(tile: GridPos | null): boolean {
    if (!this.active || !this.activeTool || this.activeTool.mode !== "tile" || !tile) {
      return false;
    }
    this.renderer.dragStartTile = tile;
    return true;
  }

  public handleCanvasClickOrDrop(tile: GridPos | null, hit: SelectedEntity | null): void {
    if (!this.active || !this.draft) return;

    if (this.movingWorkerId && tile) {
      const idx = this.draft.map.width * tile.y + tile.x;
      const t = this.draft.map.tiles[idx];
      if (t !== "floor" && t !== "door") {
        this.cb.onNotify("研究人员出生位必须放置在地板或门格位上。", true);
        return;
      }
      const w = this.draft.workers.find((x) => x.id === this.movingWorkerId);
      if (w) {
        w.start_pos = { ...tile };
        this.selected = { kind: "worker", id: w.id };
        this.cb.onNotify(`已将「${w.name_zh}」初始站位调整至 (${tile.x}, ${tile.y})`);
      }
      this.movingWorkerId = null;
      this.recompute(true);
      this.renderHud();
      return;
    }

    if (this.activeTool && tile) {
      if (this.activeTool.mode === "tile") {
        const start = this.renderer.dragStartTile ?? tile;
        this.renderer.dragStartTile = null;
        this.applyTileBrush(start, tile, this.activeTool.tile);
        this.recompute(true);
        this.renderHud();
        return;
      }
      if (this.activeTool.mode === "station") {
        if (
          !this.previewView ||
          !isPlacementLocallyValid(this.previewView, this.activeTool.stationKind, tile, this.orientation)
        ) {
          this.cb.onNotify("此处空间不足或与现有设备/墙体冲突，请移动或按 R 旋转朝向。", true);
          return;
        }
        const kind = this.activeTool.stationKind;
        const geom = stationBlueprintGeometry(kind, tile, this.orientation);
        const seq = this.draft.stations.length + 1;
        const id = `${kind.replace("_", "-")}-${seq}`;
        this.draft.stations.push({
          id,
          name_zh: `${stationKindLabelZh(kind)} ${seq}`,
          kind,
          footprint: geom.footprint,
          entry_pos: geom.entryPos,
          initial_availability: "active",
          clean_ms: defaultCleanMs(kind),
          archive_capacity: kind === "archive" ? 64 : null,
          facility_capacity:
            kind === "cafeteria" || kind === "lounge" || kind === "timeclock"
              ? 4
              : kind === "restroom"
                ? 2
                : kind === "campus_gate"
                  ? 16
                  : null
        });
        if (kind === "tool_dock") {
          this.draft.tools.push({
            id: `tool-${this.draft.tools.length + 1}`,
            name_zh: `CIP 清洁套件 ${this.draft.tools.length + 1}`,
            dock_station_id: id,
            initially_accepting: true
          });
        }
        this.selected = { kind: "station", id };
        this.recompute(true);
        this.renderHud();
        return;
      }
      if (this.activeTool.mode === "demolish") {
        const stIdx = this.draft.stations.findIndex((s) =>
          s.footprint.some((p) => p.x === tile.x && p.y === tile.y)
        );
        if (stIdx < 0) {
          this.cb.onNotify("请点击需要拆除的设备占地格位。", true);
          return;
        }
        const removed = this.draft.stations.splice(stIdx, 1)[0]!;
        if (removed.kind === "tool_dock") {
          this.draft.tools = this.draft.tools.filter((t) => t.dock_station_id !== removed.id);
        }
        this.draft.scheduled_incidents = (this.draft.scheduled_incidents ?? []).filter(
          (inc) => inc.kind !== "inject_station_fault" || inc.station_id !== removed.id
        );
        if (this.selected?.kind === "station" && this.selected.id === removed.id) {
          this.selected = null;
        }
        this.cb.onNotify(`已拆除「${removed.name_zh}」`);
        this.recompute(true);
        this.renderHud();
        return;
      }
    }

    // Select mode hit-testing
    this.selected = hit;
    this.renderHud();
  }

  private applyTileBrush(start: GridPos, end: GridPos, tile: TileKind): void {
    if (!this.draft) return;
    const { width, height, tiles } = this.draft.map;
    if (tile === "wall" || tile === "door") {
      const dx = Math.abs(end.x - start.x);
      const dy = Math.abs(end.y - start.y);
      if (dx >= dy) {
        const minX = Math.max(0, Math.min(start.x, end.x));
        const maxX = Math.min(width - 1, Math.max(start.x, end.x));
        if (start.y >= 0 && start.y < height) {
          for (let x = minX; x <= maxX; x++) tiles[start.y * width + x] = tile;
        }
      } else {
        const minY = Math.max(0, Math.min(start.y, end.y));
        const maxY = Math.min(height - 1, Math.max(start.y, end.y));
        if (start.x >= 0 && start.x < width) {
          for (let y = minY; y <= maxY; y++) tiles[y * width + start.x] = tile;
        }
      }
    } else {
      const minX = Math.max(0, Math.min(start.x, end.x));
      const maxX = Math.min(width - 1, Math.max(start.x, end.x));
      const minY = Math.max(0, Math.min(start.y, end.y));
      const maxY = Math.min(height - 1, Math.max(start.y, end.y));
      for (let y = minY; y <= maxY; y++) {
        for (let x = minX; x <= maxX; x++) {
          tiles[y * width + x] = tile;
        }
      }
    }
  }

  private resizeMap(newW: number, newH: number): void {
    if (!this.draft) return;
    const w = Math.max(16, Math.min(56, Math.round(newW)));
    const h = Math.max(12, Math.min(36, Math.round(newH)));
    const oldW = this.draft.map.width;
    const oldH = this.draft.map.height;
    const oldTiles = this.draft.map.tiles;
    const nextTiles = new Array<TileKind>(w * h).fill("outdoor");
    for (let y = 0; y < Math.min(oldH, h); y++) {
      for (let x = 0; x < Math.min(oldW, w); x++) {
        nextTiles[y * w + x] = oldTiles[y * oldW + x] ?? "outdoor";
      }
    }
    this.draft.map.width = w;
    this.draft.map.height = h;
    this.draft.map.tiles = nextTiles;
    this.draft.stations = this.draft.stations.filter((st) =>
      st.footprint.every((p) => p.x < w && p.y < h)
    );
    this.recompute(true);
    if (this.previewView) this.renderer.centerMap(this.previewView);
    this.renderHud();
  }

  private recompute(useLiveValid: boolean): void {
    if (!this.draft) return;
    const raw = JSON.stringify(this.draft);
    this.report = this.cb.validateFn(raw);
    this.previewView = buildPreviewWorldView(
      this.draft,
      useLiveValid && this.report.valid ? this.cb.tryValidView : undefined
    );
    this.renderer.architectTool = this.activeTool;
    this.renderer.architectOrientation = this.orientation;
    this.renderer.blueprintDiagnostics = this.report.diagnostics;
  }

  private renderHud(): void {
    if (!this.active || !this.draft) return;
    this.hudRoot.classList.remove("hidden");
    const d = this.draft;
    const selStation =
      this.selected?.kind === "station"
        ? d.stations.find((s) => s.id === this.selected!.id) ?? null
        : null;
    const selWorker =
      this.selected?.kind === "worker"
        ? d.workers.find((w) => w.id === this.selected!.id) ?? null
        : null;

    const firstErr = this.report.diagnostics.find((x) => x.severity === "error");
    const activePaletteTools =
      PALETTE_GROUPS.find((g) => g.key === this.activeGroup)?.tools ?? [];

    this.hudRoot.innerHTML = `
      <div class="bp-top-bar rw-frame">
        <div class="bp-top-left">
          <span class="rw-chip rw-chip-warn">蓝图测绘模式</span>
          <strong>${d.name_zh}</strong>
          <span class="muted mono">${d.map.width}×${d.map.height}</span>
          <button id="bp-btn-expand-east" class="rw-mini-btn" type="button" title="向东拓展 6 列建造空间">+6列扩建</button>
          <button id="bp-btn-room-stats" class="rw-mini-btn ${this.renderer.showRoomStats ? "active-toggle" : ""}" type="button">洁净</button>
          <button id="bp-btn-center" class="rw-mini-btn" type="button">居中</button>
        </div>

        <div class="bp-top-diag">
          ${
            this.report.valid
              ? `<span class="rw-chip rw-chip-ok">结构与工艺校验通过</span>`
              : `<button id="bp-btn-focus-err" class="rw-chip rw-chip-danger bp-err-jump" type="button" title="${firstErr?.hint_zh ?? ""}">校验发现 ${this.report.diagnostics.length} 处问题：${firstErr?.message_zh ?? "请调整布局"}</button>`
          }
        </div>

        <div class="bp-top-actions">
          <button id="bp-btn-cancel" class="rw-btn" type="button">放弃修改</button>
          <button id="bp-btn-save-back" class="rw-btn" type="button">保存并返回立项</button>
          <button id="bp-btn-launch" class="rw-btn rw-btn-primary" type="button" ${this.report.valid ? "" : "disabled"}>直接开局</button>
        </div>
      </div>

      ${
        this.movingWorkerId
          ? `<div class="bp-mode-hint rw-frame">正在重设人员初始站位：请在地图上点击任意洁净地板格（Esc 取消）</div>`
          : ""
      }

      ${
        selStation
          ? `<div class="bp-inspector rw-frame">
              <div class="rw-win-titlebar">
                <span>设备配置 · ${stationKindLabelZh(selStation.kind)}</span>
                <button id="bp-ins-close" class="rw-close-btn" type="button">×</button>
              </div>
              <div class="bp-inspector-body">
                <div class="kv-grid">
                  <span class="k">显示名称</span>
                  <span><input id="bp-st-name" class="rw-input" value="${selStation.name_zh.replaceAll('"', "&quot;")}" style="width:100%;"/></span>
                  <span class="k">初始状态</span>
                  <span class="rw-seg-group">
                    ${(["active", "standby", "draining"] as StationAvailability[])
                      .map(
                        (av) =>
                          `<button type="button" class="rw-seg-btn bp-st-av ${selStation.initial_availability === av ? "active" : ""}" data-av="${av}">${availabilityLabelZh(av)}</button>`
                      )
                      .join("")}
                  </span>
                  <span class="k">洗消时长</span>
                  <span class="rw-seg-group">
                    ${[0, 15, 20, 25]
                      .map(
                        (sec) =>
                          `<button type="button" class="rw-seg-btn bp-st-clean ${Math.round(selStation.clean_ms / 1000) === sec ? "active" : ""}" data-sec="${sec}">${sec === 0 ? "免洗" : `${sec}秒`}</button>`
                      )
                      .join("")}
                  </span>
                </div>
                <div class="action-row" style="justify-content:space-between;margin-top:8px;">
                  <button id="bp-st-rot-placed" class="rw-btn" type="button">${svgIcon("rotate", 12)} 顺时针旋转</button>
                  <button id="bp-st-del-placed" class="rw-btn rw-btn-danger" type="button">拆除该设备</button>
                </div>
              </div>
            </div>`
          : selWorker
            ? `<div class="bp-inspector rw-frame">
                <div class="rw-win-titlebar">
                  <span>科研人员 · ${selWorker.name_zh}</span>
                  <button id="bp-ins-close" class="rw-close-btn" type="button">×</button>
                </div>
                <div class="bp-inspector-body">
                  <div class="kv-grid">
                    <span class="k">姓名</span>
                    <span><input id="bp-w-name" class="rw-input" value="${selWorker.name_zh.replaceAll('"', "&quot;")}" style="width:100%;"/></span>
                    <span class="k">初始位置</span>
                    <span class="mono">(${selWorker.start_pos.x}, ${selWorker.start_pos.y})</span>
                    <span class="k">所属班次</span>
                    <span>${selWorker.shift_label_zh ?? "常规班"}</span>
                  </div>
                  <div class="action-row" style="margin-top:8px;">
                    <button id="bp-w-reposition" class="rw-btn rw-btn-primary" type="button">点击地图重设出生位置</button>
                  </div>
                </div>
              </div>`
            : ""
      }

      <div class="bp-bottom-dock">
        ${
          activePaletteTools.length > 0
            ? `<div class="bp-tool-strip rw-frame">
                ${activePaletteTools
                  .map((t) => {
                    const key = t.mode === "tile" ? `tile:${t.tile}` : t.mode === "station" ? `st:${t.stationKind}` : "demolish";
                    const curKey =
                      this.activeTool?.mode === "tile"
                        ? `tile:${this.activeTool.tile}`
                        : this.activeTool?.mode === "station"
                          ? `st:${this.activeTool.stationKind}`
                          : this.activeTool?.mode === "demolish"
                            ? "demolish"
                            : "";
                    return `<button type="button" class="bp-tool-btn ${key === curKey ? "active" : ""}" data-bp-tool="${key}" title="${t.desc}">
                      <span>${t.label}</span>
                    </button>`;
                  })
                  .join("")}
                ${
                  this.activeGroup === "process" || this.activeGroup === "logistics" || this.activeGroup === "colony"
                    ? `<button id="bp-btn-rot" class="rw-btn" type="button">${svgIcon("rotate", 12)} ${orientationLabelZh(this.orientation)}</button>`
                    : ""
                }
              </div>`
            : ""
        }
        <div class="bp-group-tabs rw-frame">
          ${PALETTE_GROUPS.map(
            (g) =>
              `<button type="button" class="rw-main-tab ${this.activeGroup === g.key ? "active-toggle" : ""}" data-bp-group="${g.key}">${g.label}</button>`
          ).join("")}
          <span class="muted bp-hotkey-hint">左键拖拽施工 · R 旋转设备 · 右键恢复选择</span>
        </div>
      </div>
    `;

    this.bindHudEvents(selStation, selWorker, firstErr?.pos ?? null);
  }

  private bindHudEvents(
    selStation: ScenarioData["stations"][number] | null,
    selWorker: ScenarioData["workers"][number] | null,
    firstErrPos: GridPos | null
  ): void {
    this.hudRoot.querySelector("#bp-btn-expand-east")?.addEventListener("click", () => {
      if (this.draft) this.resizeMap(this.draft.map.width + 6, this.draft.map.height);
    });
    this.hudRoot.querySelector("#bp-btn-room-stats")?.addEventListener("click", () => {
      this.renderer.showRoomStats = !this.renderer.showRoomStats;
      this.renderHud();
    });
    this.hudRoot.querySelector("#bp-btn-center")?.addEventListener("click", () => {
      if (this.previewView) this.renderer.centerMap(this.previewView);
    });
    this.hudRoot.querySelector("#bp-btn-focus-err")?.addEventListener("click", () => {
      if (firstErrPos) this.renderer.focusTile(firstErrPos);
    });
    this.hudRoot.querySelector("#bp-btn-cancel")?.addEventListener("click", () => {
      this.cb.onCancel();
    });
    this.hudRoot.querySelector("#bp-btn-save-back")?.addEventListener("click", () => {
      if (this.draft) this.cb.onSaveAndReturn(this.draft);
    });
    this.hudRoot.querySelector("#bp-btn-launch")?.addEventListener("click", () => {
      if (this.draft && this.report.valid) this.cb.onLaunchDirect(this.draft);
    });

    this.hudRoot.querySelector("#bp-ins-close")?.addEventListener("click", () => {
      this.selected = null;
      this.renderHud();
    });

    if (selStation && this.draft) {
      this.hudRoot.querySelector<HTMLInputElement>("#bp-st-name")?.addEventListener("change", (ev) => {
        selStation.name_zh = (ev.currentTarget as HTMLInputElement).value.trim() || selStation.name_zh;
        this.recompute(true);
        this.renderHud();
      });
      this.hudRoot.querySelectorAll<HTMLButtonElement>(".bp-st-av").forEach((btn) => {
        btn.addEventListener("click", () => {
          selStation.initial_availability = btn.dataset.av as StationAvailability;
          this.recompute(true);
          this.renderHud();
        });
      });
      this.hudRoot.querySelectorAll<HTMLButtonElement>(".bp-st-clean").forEach((btn) => {
        btn.addEventListener("click", () => {
          selStation.clean_ms = Number(btn.dataset.sec) * 1000;
          this.recompute(true);
          this.renderHud();
        });
      });
      this.hudRoot.querySelector("#bp-st-rot-placed")?.addEventListener("click", () => {
        const curOri = detectStationOrientation(selStation);
        const nextOri = nextOrientation(curOri);
        let minX = selStation.footprint[0]?.x ?? 0;
        let minY = selStation.footprint[0]?.y ?? 0;
        for (const p of selStation.footprint) {
          if (p.x < minX) minX = p.x;
          if (p.y < minY) minY = p.y;
        }
        const geom = stationBlueprintGeometry(selStation.kind, { x: minX, y: minY }, nextOri);
        const { width, height, tiles } = this.draft!.map;
        const ok =
          geom.footprint.every((p) => p.x >= 0 && p.y >= 0 && p.x < width && p.y < height && tiles[p.y * width + p.x] === "floor") &&
          geom.entryPos.x >= 0 &&
          geom.entryPos.y >= 0 &&
          geom.entryPos.x < width &&
          geom.entryPos.y < height &&
          tiles[geom.entryPos.y * width + geom.entryPos.x] !== "wall";
        if (!ok) {
          this.cb.onNotify("周围空间不足或存在墙体，无法原地旋转该设备。", true);
          return;
        }
        selStation.footprint = geom.footprint;
        selStation.entry_pos = geom.entryPos;
        this.recompute(true);
        this.renderHud();
      });
      this.hudRoot.querySelector("#bp-st-del-placed")?.addEventListener("click", () => {
        const idx = this.draft!.stations.findIndex((s) => s.id === selStation.id);
        if (idx >= 0) this.draft!.stations.splice(idx, 1);
        this.selected = null;
        this.recompute(true);
        this.renderHud();
      });
    }

    if (selWorker && this.draft) {
      this.hudRoot.querySelector<HTMLInputElement>("#bp-w-name")?.addEventListener("change", (ev) => {
        selWorker.name_zh = (ev.currentTarget as HTMLInputElement).value.trim() || selWorker.name_zh;
        this.recompute(true);
        this.renderHud();
      });
      this.hudRoot.querySelector("#bp-w-reposition")?.addEventListener("click", () => {
        this.movingWorkerId = selWorker.id;
        this.activeTool = null;
        this.activeGroup = "select";
        this.renderer.architectTool = null;
        this.renderHud();
      });
    }

    this.hudRoot.querySelectorAll<HTMLButtonElement>("[data-bp-group]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const gKey = btn.dataset.bpGroup as BlueprintGroupKey;
        this.activeGroup = gKey;
        this.movingWorkerId = null;
        const grp = PALETTE_GROUPS.find((g) => g.key === gKey);
        if (!grp || grp.tools.length === 0) {
          this.activeTool = null;
        } else {
          this.activeTool = grp.tools[0]!;
        }
        this.renderer.architectTool = this.activeTool;
        this.renderer.dragStartTile = null;
        this.renderHud();
      });
    });

    this.hudRoot.querySelectorAll<HTMLButtonElement>("[data-bp-tool]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const key = btn.dataset.bpTool!;
        const allTools = PALETTE_GROUPS.flatMap((g) => g.tools);
        const found =
          allTools.find((t) => {
            const k = t.mode === "tile" ? `tile:${t.tile}` : t.mode === "station" ? `st:${t.stationKind}` : "demolish";
            return k === key;
          }) ?? null;
        this.activeTool = found;
        this.movingWorkerId = null;
        this.renderer.architectTool = found;
        this.renderer.dragStartTile = null;
        this.renderHud();
      });
    });

    this.hudRoot.querySelector("#bp-btn-rot")?.addEventListener("click", () => {
      this.rotateOrientation();
    });
  }
}
