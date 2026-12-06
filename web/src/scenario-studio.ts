import { nextOrientation, orientationLabelZh, stationBlueprintGeometry } from "./architect.js";
import { svgIcon } from "./icons.js";
import type {
  GridPos,
  OrderPriority,
  Orientation,
  ScenarioData,
  ScenarioValidationReport,
  ScheduledIncidentDef,
  StationAvailability,
  StationKind,
  TileKind,
  WorkCategory,
  WorkerDef
} from "./world-client.js";

export type StudioTab = "meta" | "map" | "workers" | "materials" | "recipes" | "orders";

type StudioBrush =
  | { mode: "select" }
  | { mode: "tile"; tile: TileKind }
  | { mode: "station"; kind: StationKind }
  | { mode: "erase_station" }
  | { mode: "pick_worker_pos"; workerIdx: number };

const STATION_KINDS: Array<{ k: StationKind; l: string }> = [
  { k: "storage", l: "库房" },
  { k: "buffer_prep", l: "配液柜" },
  { k: "prep", l: "准备台" },
  { k: "centrifuge", l: "离心机" },
  { k: "chromatography", l: "层析系统" },
  { k: "tff", l: "超滤系统" },
  { k: "analytics", l: "分析仪" },
  { k: "archive", l: "归档冷柜" },
  { k: "tool_dock", l: "洗消站" },
  { k: "campus_gate", l: "门禁大门" },
  { k: "timeclock", l: "打卡机" },
  { k: "cafeteria", l: "员工餐厅" },
  { k: "lounge", l: "休息角" },
  { k: "restroom", l: "卫生间" }
];

const ALL_WORK_CATS: Array<{ k: WorkCategory; l: string }> = [
  { k: "buffer_prep", l: "配液" },
  { k: "prep", l: "制备" },
  { k: "centrifuge", l: "离心" },
  { k: "chromatography", l: "层析" },
  { k: "tff", l: "超滤" },
  { k: "analytics", l: "分析" },
  { k: "archive", l: "归档" },
  { k: "cleaning", l: "清洁" }
];

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function stationCategory(kind: StationKind): WorkCategory {
  switch (kind) {
    case "buffer_prep":
      return "buffer_prep";
    case "prep":
      return "prep";
    case "centrifuge":
      return "centrifuge";
    case "chromatography":
      return "chromatography";
    case "tff":
      return "tff";
    case "analytics":
      return "analytics";
    default:
      return "archive";
  }
}

function defaultCleanMs(kind: StationKind): number {
  if (kind === "buffer_prep" || kind === "prep") return 18_000;
  if (kind === "centrifuge") return 20_000;
  if (kind === "chromatography" || kind === "tff") return 25_000;
  if (kind === "analytics") return 22_000;
  return 0;
}

export class ScenarioStudio {
  private readonly root: HTMLElement;
  private draft: ScenarioData | null = null;
  private activeTab: StudioTab = "meta";
  private brush: StudioBrush = { mode: "select" };
  private orientation: Orientation = "south";
  private selectedStationIdx = 0;
  private selectedWorkerIdx = 0;
  private selectedRecipeIdx = 0;
  private jsonIoText = "";
  private report: ScenarioValidationReport = { valid: false, diagnostics: [] };

  private readonly validateFn: (json: string) => ScenarioValidationReport;
  private readonly onLaunch: (scenarioJson: string) => void;
  private readonly onClose: () => void;

  constructor(
    root: HTMLElement,
    validateFn: (json: string) => ScenarioValidationReport,
    onLaunch: (scenarioJson: string) => void,
    onClose: () => void
  ) {
    this.root = root;
    this.validateFn = validateFn;
    this.onLaunch = onLaunch;
    this.onClose = onClose;
  }

  public isOpen(): boolean {
    return !this.root.classList.contains("hidden");
  }

  public open(initialScenarioJson: string): void {
    this.draft = JSON.parse(initialScenarioJson) as ScenarioData;
    if (!this.draft.standing_policies) {
      this.draft.standing_policies = {
        auto_restock: [],
        backlog_standby: [],
        dirty_cleaning_boost: { enabled: false, trigger_dirty_count: 2 }
      };
    }
    if (!this.draft.scheduled_incidents) {
      this.draft.scheduled_incidents = [];
    }
    this.activeTab = "meta";
    this.brush = { mode: "select" };
    this.selectedStationIdx = 0;
    this.selectedWorkerIdx = 0;
    this.selectedRecipeIdx = 0;
    this.jsonIoText = "";
    this.root.classList.remove("hidden");
    this.revalidateAndRender();
  }

  public close(): void {
    this.root.classList.add("hidden");
    this.root.innerHTML = "";
    this.onClose();
  }

  private revalidate(): void {
    if (!this.draft) return;
    this.report = this.validateFn(JSON.stringify(this.draft));
  }

  private revalidateAndRender(): void {
    this.revalidate();
    this.render();
  }

  private resizeMap(newW: number, newH: number): void {
    if (!this.draft) return;
    const w = Math.max(12, Math.min(60, Math.floor(newW)));
    const h = Math.max(10, Math.min(40, Math.floor(newH)));
    const oldW = this.draft.map.width;
    const oldH = this.draft.map.height;
    const nextTiles: TileKind[] = [];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        if (x < oldW && y < oldH) {
          nextTiles.push(this.draft.map.tiles[y * oldW + x] ?? "floor");
        } else {
          nextTiles.push(x === 0 || y === 0 || x === w - 1 || y === h - 1 ? "wall" : "outdoor");
        }
      }
    }
    this.draft.map.width = w;
    this.draft.map.height = h;
    this.draft.map.tiles = nextTiles;
    this.revalidateAndRender();
  }

  private handleCanvasTileClick(pos: GridPos): void {
    if (!this.draft) return;
    const { width, height, tiles } = this.draft.map;
    if (pos.x < 0 || pos.y < 0 || pos.x >= width || pos.y >= height) return;

    if (this.brush.mode === "tile") {
      tiles[pos.y * width + pos.x] = this.brush.tile;
      this.revalidateAndRender();
      return;
    }

    if (this.brush.mode === "pick_worker_pos") {
      const w = this.draft.workers[this.brush.workerIdx];
      if (w) {
        w.start_pos = { x: pos.x, y: pos.y };
        this.brush = { mode: "select" };
        this.revalidateAndRender();
      }
      return;
    }

    const hitIdx = this.draft.stations.findIndex((st) =>
      st.footprint.some((p) => p.x === pos.x && p.y === pos.y)
    );

    if (this.brush.mode === "erase_station") {
      if (hitIdx >= 0) {
        this.draft.stations.splice(hitIdx, 1);
        this.selectedStationIdx = Math.max(0, Math.min(this.selectedStationIdx, this.draft.stations.length - 1));
        this.revalidateAndRender();
      }
      return;
    }

    if (this.brush.mode === "station") {
      const kind = this.brush.kind;
      const geom = stationBlueprintGeometry(kind, pos, this.orientation);
      const id = `${kind.replace("_", "-")}-${this.draft.stations.length + 1}`;
      const label = STATION_KINDS.find((s) => s.k === kind)?.l ?? kind;
      this.draft.stations.push({
        id,
        name_zh: `${label} #${this.draft.stations.length + 1}`,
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
      this.selectedStationIdx = this.draft.stations.length - 1;
      this.revalidateAndRender();
      return;
    }

    if (hitIdx >= 0) {
      this.selectedStationIdx = hitIdx;
      this.activeTab = "map";
      this.render();
    }
  }

  private drawStudioCanvas(canvas: HTMLCanvasElement): void {
    if (!this.draft) return;
    const { width, height, tiles } = this.draft.map;
    const maxW = Math.max(360, canvas.parentElement?.clientWidth ?? 640);
    const maxH = Math.max(280, canvas.parentElement?.clientHeight ?? 480);
    const tilePx = Math.max(10, Math.min(24, Math.floor(Math.min(maxW / width, maxH / height))));
    canvas.width = width * tilePx;
    canvas.height = height * tilePx;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.fillStyle = "#0e1318";
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const t = tiles[y * width + x];
        if (t === "wall") ctx.fillStyle = "#5c6874";
        else if (t === "door") ctx.fillStyle = "#0ea5e9";
        else if (t === "outdoor") ctx.fillStyle = "#16261d";
        else ctx.fillStyle = (x + y) % 2 === 0 ? "#242c34" : "#212930";
        ctx.fillRect(x * tilePx, y * tilePx, tilePx - 0.5, tilePx - 0.5);
      }
    }

    this.draft.stations.forEach((st, idx) => {
      const sel = idx === this.selectedStationIdx;
      ctx.fillStyle = st.kind === "storage" || st.kind === "archive" ? "#3b5978" : "#2d6a4f";
      for (const p of st.footprint) {
        ctx.fillRect(p.x * tilePx + 1, p.y * tilePx + 1, tilePx - 2, tilePx - 2);
      }
      if (sel && st.footprint.length > 0) {
        const xs = st.footprint.map((p) => p.x);
        const ys = st.footprint.map((p) => p.y);
        const minX = Math.min(...xs);
        const minY = Math.min(...ys);
        const wSpan = Math.max(...xs) - minX + 1;
        const hSpan = Math.max(...ys) - minY + 1;
        ctx.strokeStyle = "#f4c869";
        ctx.lineWidth = 2;
        ctx.strokeRect(minX * tilePx + 1, minY * tilePx + 1, wSpan * tilePx - 2, hSpan * tilePx - 2);
      }
      // Entry marker
      ctx.fillStyle = "#fde047";
      ctx.beginPath();
      ctx.arc(
        (st.entry_pos.x + 0.5) * tilePx,
        (st.entry_pos.y + 0.5) * tilePx,
        Math.max(2, tilePx * 0.18),
        0,
        Math.PI * 2
      );
      ctx.fill();

      if (st.footprint[0] && tilePx >= 12) {
        ctx.fillStyle = "#e2e8f0";
        ctx.font = `bold ${Math.max(8, Math.floor(tilePx * 0.45))}px sans-serif`;
        ctx.fillText(st.name_zh.slice(0, 5), st.footprint[0].x * tilePx + 2, (st.footprint[0].y + 0.72) * tilePx);
      }
    });

    // Workers start pos
    this.draft.workers.forEach((w, idx) => {
      ctx.fillStyle = idx === this.selectedWorkerIdx ? "#f4c869" : "#38bdf8";
      ctx.beginPath();
      ctx.arc((w.start_pos.x + 0.5) * tilePx, (w.start_pos.y + 0.5) * tilePx, tilePx * 0.34, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = "#0f172a";
      ctx.lineWidth = 1.4;
      ctx.stroke();
    });

    // Diagnostic error markers
    for (const d of this.report.diagnostics) {
      if (!d.pos) continue;
      ctx.strokeStyle = "#ef4444";
      ctx.lineWidth = 2;
      ctx.strokeRect(d.pos.x * tilePx + 1, d.pos.y * tilePx + 1, tilePx - 2, tilePx - 2);
    }

    canvas.onclick = (ev) => {
      const rect = canvas.getBoundingClientRect();
      const x = Math.floor(((ev.clientX - rect.left) / rect.width) * width);
      const y = Math.floor(((ev.clientY - rect.top) / rect.height) * height);
      this.handleCanvasTileClick({ x, y });
    };
  }

  private renderTabContent(): string {
    const d = this.draft!;
    if (this.activeTab === "meta") {
      const hasDay = Boolean(d.day_cycle);
      return `
        <div class="rw-panel-block">
          <h4>剧本标识与基础元数据</h4>
          <div class="kv-grid">
            <span class="k">剧本 ID</span><span><input id="st-meta-id" class="rw-input mono" value="${esc(d.scenario_id)}" style="width:100%;"/></span>
            <span class="k">剧本标题</span><span><input id="st-meta-name" class="rw-input" value="${esc(d.name_zh)}" style="width:100%;"/></span>
            <span class="k">剧本简介</span><span><input id="st-meta-desc" class="rw-input" value="${esc(d.description_zh)}" style="width:100%;"/></span>
          </div>
        </div>
        <div class="rw-panel-block" style="margin-top:8px;">
          <h4>网格尺寸、昼夜历法与采购延迟</h4>
          <div class="action-row">
            <span class="muted">宽×高:</span>
            <input id="st-map-w" class="rw-input mono" type="number" min="12" max="60" value="${d.map.width}" style="width:58px;"/>
            <input id="st-map-h" class="rw-input mono" type="number" min="10" max="40" value="${d.map.height}" style="width:58px;"/>
            <button id="st-btn-resize" class="rw-btn" type="button">应用尺寸</button>
          </div>
          <div class="action-row" style="margin-top:8px;">
            <span class="muted">昼夜排班:</span>
            <button id="st-btn-toggle-day" class="rw-seg-btn ${hasDay ? "active" : ""}" type="button">${hasDay ? "开启跨天日夜与生活需要" : "关闭（连续稳态基准）"}</button>
            ${
              d.day_cycle
                ? `<span class="muted">每时(ms):</span><input id="st-day-ms" class="rw-input mono" type="number" min="1000" step="1000" value="${d.day_cycle.ms_per_game_hour}" style="width:76px;"/>
                   <span class="muted">起始时:</span><input id="st-day-hr" class="rw-input mono" type="number" min="0" max="23" value="${d.day_cycle.start_hour}" style="width:48px;"/>`
                : ""
            }
          </div>
          <div class="action-row" style="margin-top:8px;">
            <span class="muted">请购到货提前期(秒, 0=即时到库):</span>
            <input id="st-lead-sec" class="rw-input mono" type="number" min="0" value="${Math.round((d.procurement_lead_time_ms ?? 0) / 1000)}" style="width:68px;"/>
          </div>
        </div>
      `;
    }

    if (this.activeTab === "map") {
      const selSt = d.stations[this.selectedStationIdx];
      return `
        <div class="rw-panel-block">
          <h4>画笔工具（点击右侧地图网格绘制/选取/摆放）</h4>
          <div class="rw-seg-group" style="margin-bottom:6px;">
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "select" ? "active" : ""}" data-brush="select">选取设备</button>
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "tile" && this.brush.tile === "floor" ? "active" : ""}" data-brush="tile:floor">铺地板</button>
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "tile" && this.brush.tile === "wall" ? "active" : ""}" data-brush="tile:wall">砌隔墙</button>
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "tile" && this.brush.tile === "door" ? "active" : ""}" data-brush="tile:door">装门</button>
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "tile" && this.brush.tile === "outdoor" ? "active" : ""}" data-brush="tile:outdoor">户外区</button>
            <button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "erase_station" ? "active" : ""}" data-brush="erase">删设备</button>
            <button type="button" id="st-btn-rot" class="rw-btn">${svgIcon("rotate", 12)} ${orientationLabelZh(this.orientation)}</button>
          </div>
          <div class="rw-seg-group">
            ${STATION_KINDS.map(
              (k) =>
                `<button type="button" class="rw-seg-btn st-brush ${this.brush.mode === "station" && this.brush.kind === k.k ? "active" : ""}" data-brush="st:${k.k}">${k.l}</button>`
            ).join("")}
          </div>
        </div>
        ${
          selSt
            ? `<div class="rw-panel-block" style="margin-top:8px;">
                <h4>编辑已选中设备 (${this.selectedStationIdx + 1}/${d.stations.length})</h4>
                <div class="kv-grid">
                  <span class="k">设备 ID</span><span><input id="st-sel-id" class="rw-input mono" value="${esc(selSt.id)}" style="width:100%;"/></span>
                  <span class="k">设备名称</span><span><input id="st-sel-name" class="rw-input" value="${esc(selSt.name_zh)}" style="width:100%;"/></span>
                  <span class="k">初始状态</span><span class="rw-seg-group">
                    ${(["active", "standby", "draining"] as StationAvailability[])
                      .map(
                        (av) =>
                          `<button type="button" class="rw-seg-btn st-sel-av ${selSt.initial_availability === av ? "active" : ""}" data-av="${av}">${av}</button>`
                      )
                      .join("")}
                  </span>
                  <span class="k">清洁(ms)</span><span><input id="st-sel-clean" class="rw-input mono" type="number" min="0" step="1000" value="${selSt.clean_ms}" style="width:90px;"/></span>
                </div>
              </div>`
            : ""
        }
      `;
    }

    if (this.activeTab === "workers") {
      const selW = d.workers[this.selectedWorkerIdx];
      return `
        <div class="rw-panel-block">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
            <div class="rw-seg-group">
              ${d.workers
                .map(
                  (w, idx) =>
                    `<button type="button" class="rw-seg-btn st-pick-w ${idx === this.selectedWorkerIdx ? "active" : ""}" data-idx="${idx}">${esc(w.name_zh)}</button>`
                )
                .join("")}
            </div>
            <button id="st-btn-add-w" class="rw-btn rw-btn-primary" type="button">+ 新增研究员</button>
          </div>
          ${
            selW
              ? `<div class="kv-grid">
                  <span class="k">ID / 姓名</span><span style="display:flex;gap:4px;">
                    <input id="st-w-id" class="rw-input mono" value="${esc(selW.id)}" style="width:90px;"/>
                    <input id="st-w-name" class="rw-input" value="${esc(selW.name_zh)}" style="width:90px;"/>
                    ${d.workers.length > 1 ? `<button id="st-w-del" class="rw-btn rw-btn-danger" type="button">删除</button>` : ""}
                  </span>
                  <span class="k">起点坐标</span><span style="display:flex;gap:6px;align-items:center;">
                    <span class="mono">(${selW.start_pos.x}, ${selW.start_pos.y})</span>
                    <button id="st-w-pick-pos" class="rw-seg-btn ${this.brush.mode === "pick_worker_pos" ? "active" : ""}" type="button">点右图设起点</button>
                  </span>
                  <span class="k">移速/班次</span><span style="display:flex;gap:4px;">
                    <input id="st-w-walk" class="rw-input mono" type="number" min="100" step="50" value="${selW.walk_ms_per_tile}" style="width:72px;"/>
                    <input id="st-w-shift" class="rw-input" value="${esc(selW.shift_label_zh ?? "")}" placeholder="班次标签" style="width:96px;"/>
                  </span>
                </div>
                <div class="rw-section-heading" style="margin-top:8px;">Work 1-4 技能偏好 (左/右键循环)</div>
                <div style="display:flex;flex-wrap:wrap;gap:6px;">
                  ${ALL_WORK_CATS.map((c) => {
                    const cur = selW.preferences[c.k] ?? 0;
                    return `<div style="display:flex;flex-direction:column;align-items:center;gap:2px;">
                      <span class="muted" style="font-size:10px;">${c.l}</span>
                      <button type="button" class="work-prio-btn work-prio-${cur} st-w-pref" data-cat="${c.k}" data-cur="${cur}">${cur === 0 ? "" : cur}</button>
                    </div>`;
                  }).join("")}
                </div>`
              : ""
          }
        </div>
      `;
    }

    if (this.activeTab === "materials") {
      const docks = d.stations.filter((s) => s.kind === "tool_dock");
      return `
        <div class="rw-panel-block">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:4px;">
            <h4 style="margin:0;border:none;">物料字典与初始库存 (${d.materials.length})</h4>
            <button id="st-btn-add-mat" class="rw-btn rw-btn-primary" type="button">+ 新增耗材</button>
          </div>
          <table class="data-table">
            <thead><tr><th>ID</th><th>名称</th><th>单位</th><th>初存</th><th></th></tr></thead>
            <tbody>
              ${d.materials
                .map(
                  (m, idx) => `<tr>
                    <td><input class="rw-input mono st-mat-id" data-idx="${idx}" value="${esc(m.id)}" style="width:92px;"/></td>
                    <td><input class="rw-input st-mat-name" data-idx="${idx}" value="${esc(m.name_zh)}" style="width:92px;"/></td>
                    <td><input class="rw-input st-mat-unit" data-idx="${idx}" value="${esc(m.unit_zh)}" style="width:44px;"/></td>
                    <td><input class="rw-input mono st-mat-qty" data-idx="${idx}" type="number" min="0" value="${m.initial_stock}" style="width:52px;"/></td>
                    <td>${d.materials.length > 1 ? `<button class="rw-mini-btn st-mat-del" data-idx="${idx}" type="button">删</button>` : ""}</td>
                  </tr>`
                )
                .join("")}
            </tbody>
          </table>
        </div>
        <div class="rw-panel-block" style="margin-top:8px;">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:4px;">
            <h4 style="margin:0;border:none;">共享清洁工具 (${d.tools.length})</h4>
            <button id="st-btn-add-tool" class="rw-btn" type="button">+ 新增工具</button>
          </div>
          ${d.tools
            .map(
              (t, idx) => `<div class="action-row" style="align-items:center;">
                <input class="rw-input mono st-tool-id" data-idx="${idx}" value="${esc(t.id)}" style="width:80px;"/>
                <input class="rw-input st-tool-name" data-idx="${idx}" value="${esc(t.name_zh)}" style="width:96px;"/>
                <div class="rw-seg-group">
                  ${docks
                    .map(
                      (dk) =>
                        `<button type="button" class="rw-seg-btn st-tool-dock ${t.dock_station_id === dk.id ? "active" : ""}" data-idx="${idx}" data-dock="${esc(dk.id)}">${esc(dk.id)}</button>`
                    )
                    .join("")}
                </div>
                ${d.tools.length > 1 ? `<button class="rw-mini-btn st-tool-del" data-idx="${idx}" type="button">删</button>` : ""}
              </div>`
            )
            .join("")}
        </div>
      `;
    }

    if (this.activeTab === "recipes") {
      const rec = d.recipes[this.selectedRecipeIdx];
      return `
        <div class="rw-panel-block">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
            <div class="rw-seg-group">
              ${d.recipes
                .map(
                  (r, idx) =>
                    `<button type="button" class="rw-seg-btn st-pick-rec ${idx === this.selectedRecipeIdx ? "active" : ""}" data-idx="${idx}">${esc(r.name_zh)}</button>`
                )
                .join("")}
            </div>
            <button id="st-btn-add-rec" class="rw-btn rw-btn-primary" type="button">+ 新增配方</button>
          </div>
          ${
            rec
              ? `<div class="action-row" style="margin-bottom:6px;">
                  <input id="st-rec-id" class="rw-input mono" value="${esc(rec.id)}" style="width:110px;"/>
                  <input id="st-rec-name" class="rw-input" value="${esc(rec.name_zh)}" style="width:150px;"/>
                  <button id="st-btn-add-stage" class="rw-btn" type="button">+ 新增工序</button>
                  ${d.recipes.length > 1 ? `<button id="st-btn-del-rec" class="rw-btn rw-btn-danger" type="button">删配方</button>` : ""}
                </div>
                ${rec.stages
                  .map(
                    (stg, sIdx) => `<div style="border:1px solid #2b343e;padding:5px;margin-bottom:5px;background:#13171b;">
                      <div class="action-row" style="margin-top:0;align-items:center;">
                        <span class="mono muted">#${sIdx + 1}</span>
                        <input class="rw-input st-stg-name" data-s="${sIdx}" value="${esc(stg.name_zh)}" style="width:110px;"/>
                        <span class="muted">人工(ms):</span><input class="rw-input mono st-stg-man" data-s="${sIdx}" type="number" min="1000" step="1000" value="${stg.manual_ms}" style="width:66px;"/>
                        <span class="muted">自动:</span><input class="rw-input mono st-stg-auto" data-s="${sIdx}" type="number" min="0" step="1000" value="${stg.auto_ms ?? 0}" style="width:66px;"/>
                        ${rec.stages.length > 1 ? `<button class="rw-mini-btn st-stg-del" data-s="${sIdx}" type="button">删</button>` : ""}
                      </div>
                      <div class="rw-seg-group" style="margin-top:4px;">
                        ${(["buffer_prep", "prep", "centrifuge", "chromatography", "tff", "analytics", "archive"] as StationKind[])
                          .map(
                            (sk) =>
                              `<button type="button" class="rw-seg-btn st-stg-kind ${stg.station_kind === sk ? "active" : ""}" data-s="${sIdx}" data-sk="${sk}">${STATION_KINDS.find((x) => x.k === sk)?.l ?? sk}</button>`
                          )
                          .join("")}
                      </div>
                      <div class="action-row" style="margin-top:4px;align-items:center;">
                        <span class="muted">消耗物料:</span>
                        ${d.materials
                          .map(
                            (m) =>
                              `<label class="muted" style="font-size:10px;">${esc(m.name_zh)} <input class="rw-input mono st-stg-mat" data-s="${sIdx}" data-m="${esc(m.id)}" type="number" min="0" value="${stg.consumables[m.id] ?? 0}" style="width:42px;"/></label>`
                          )
                          .join("")}
                      </div>
                    </div>`
                  )
                  .join("")}`
              : ""
          }
        </div>
      `;
    }

    // Tab 6: Initial orders + Storyteller incidents
    const procStations = d.stations.filter((s) => s.kind !== "storage" && s.kind !== "archive");
    const incidents = d.scheduled_incidents ?? [];
    return `
      <div class="rw-panel-block">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:4px;">
          <h4 style="margin:0;border:none;">初始实验委托 (${d.initial_orders.length})</h4>
          <button id="st-btn-add-ord" class="rw-btn rw-btn-primary" type="button">+ 新增委托</button>
        </div>
        ${d.initial_orders
          .map(
            (o, idx) => `<div class="action-row" style="align-items:center;">
              <input class="rw-input mono st-ord-code" data-idx="${idx}" value="${esc(o.order_code)}" style="width:92px;"/>
              <div class="rw-seg-group">
                ${d.recipes
                  .map(
                    (r) =>
                      `<button type="button" class="rw-seg-btn st-ord-rec ${o.recipe_id === r.id ? "active" : ""}" data-idx="${idx}" data-rec="${esc(r.id)}">${esc(r.name_zh)}</button>`
                  )
                  .join("")}
              </div>
              <div class="rw-seg-group">
                ${(["urgent", "high", "normal", "low"] as OrderPriority[])
                  .map(
                    (p) =>
                      `<button type="button" class="rw-seg-btn st-ord-prio ${o.priority === p ? "active" : ""}" data-idx="${idx}" data-prio="${p}">${p}</button>`
                  )
                  .join("")}
              </div>
              <button class="rw-mini-btn st-ord-del" data-idx="${idx}" type="button">删</button>
            </div>`
          )
          .join("")}
      </div>
      <div class="rw-panel-block" style="margin-top:8px;">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:4px;flex-wrap:wrap;gap:4px;">
          <h4 style="margin:0;border:none;">预定突发事件流 Storyteller (${incidents.length})</h4>
          <div class="rw-seg-group">
            <button id="st-btn-inc-fault" class="rw-btn" type="button">+ 预定设备故障</button>
            <button id="st-btn-inc-order" class="rw-btn" type="button">+ 预定紧急插单</button>
            <button id="st-btn-inc-supply" class="rw-btn" type="button">+ 预定定时补给</button>
          </div>
        </div>
        ${
          incidents.length === 0
            ? `<div class="muted">暂无预定外部事件。可通过上方按钮编排压力测试场景。</div>`
            : incidents
                .map((inc, idx) => {
                  const sec = Math.round(inc.at_ms / 1000);
                  if (inc.kind === "inject_station_fault") {
                    return `<div class="action-row" style="align-items:center;border-top:1px solid #28313b;padding-top:4px;">
                      <span class="rw-chip rw-chip-danger">故障</span>
                      <span class="muted">时刻(s):</span><input class="rw-input mono st-inc-at" data-idx="${idx}" type="number" min="0" value="${sec}" style="width:54px;"/>
                      <div class="rw-seg-group">${procStations.slice(0, 5).map((s) => `<button type="button" class="rw-seg-btn st-inc-st ${inc.station_id === s.id ? "active" : ""}" data-idx="${idx}" data-st="${esc(s.id)}">${esc(s.id)}</button>`).join("")}</div>
                      <button class="rw-mini-btn st-inc-del" data-idx="${idx}" type="button">删</button>
                    </div>`;
                  }
                  if (inc.kind === "arrive_order") {
                    return `<div class="action-row" style="align-items:center;border-top:1px solid #28313b;padding-top:4px;">
                      <span class="rw-chip rw-chip-warn">急单</span>
                      <span class="muted">时刻(s):</span><input class="rw-input mono st-inc-at" data-idx="${idx}" type="number" min="0" value="${sec}" style="width:54px;"/>
                      <input class="rw-input mono st-inc-code" data-idx="${idx}" value="${esc(inc.order_code)}" style="width:86px;"/>
                      <button class="rw-mini-btn st-inc-del" data-idx="${idx}" type="button">删</button>
                    </div>`;
                  }
                  return `<div class="action-row" style="align-items:center;border-top:1px solid #28313b;padding-top:4px;">
                    <span class="rw-chip rw-chip-ok">补给</span>
                    <span class="muted">时刻(s):</span><input class="rw-input mono st-inc-at" data-idx="${idx}" type="number" min="0" value="${sec}" style="width:54px;"/>
                    <div class="rw-seg-group">${d.materials.map((m) => `<button type="button" class="rw-seg-btn st-inc-mat ${inc.material_id === m.id ? "active" : ""}" data-idx="${idx}" data-mat="${esc(m.id)}">${esc(m.name_zh)}</button>`).join("")}</div>
                    <input class="rw-input mono st-inc-qty" data-idx="${idx}" type="number" min="1" value="${inc.quantity}" style="width:46px;"/>
                    <button class="rw-mini-btn st-inc-del" data-idx="${idx}" type="button">删</button>
                  </div>`;
                })
                .join("")
        }
      </div>
    `;
  }

  private render(): void {
    if (!this.draft) return;
    const d = this.draft;
    const rep = this.report;
    const tabs: Array<{ k: StudioTab; l: string }> = [
      { k: "meta", l: "1.基础历法" },
      { k: "map", l: "2.地图设备" },
      { k: "workers", l: "3.研究员" },
      { k: "materials", l: "4.物料工具" },
      { k: "recipes", l: "5.工艺配方" },
      { k: "orders", l: "6.委托事件" }
    ];

    this.root.innerHTML = `
      <div class="rw-frame studio-shell">
        <div class="rw-win-titlebar">
          <span>${svgIcon("studio", 13)} 剧本工坊 Scenario Studio (借鉴 RimWorld Page_ScenarioEditor)</span>
          <div class="rw-win-title-right">
            <span class="rw-chip ${rep.valid ? "rw-chip-ok" : "rw-chip-danger"}">${rep.valid ? "校验通过 · 可直接开局" : `待修复 ${rep.diagnostics.length} 项`}</span>
            <button id="st-btn-close" class="rw-close-btn" type="button">×</button>
          </div>
        </div>
        <div class="studio-main">
          <div class="studio-left">
            <div class="rw-subtabs">
              ${tabs.map((t) => `<button type="button" class="rw-subtab studio-tab ${this.activeTab === t.k ? "active" : ""}" data-tab="${t.k}">${t.l}</button>`).join("")}
            </div>
            <div class="studio-left-scroll">
              ${this.renderTabContent()}
              <div class="rw-panel-block" style="margin-top:8px;">
                <h4>剧本 JSON 文本交换 (${rep.scenario_hash ? esc(rep.scenario_hash.slice(0, 22)) + "..." : "未通过校验"})</h4>
                <textarea id="st-json-io" class="rw-textarea" rows="2" style="width:100%;" placeholder="点击下方导出当前草稿 JSON，或粘贴外部 Scenario JSON 后导入">${esc(this.jsonIoText)}</textarea>
                <div class="action-row">
                  <button id="st-btn-export-json" class="rw-btn" type="button">导出剧本 JSON 到框内</button>
                  <button id="st-btn-import-json" class="rw-btn rw-btn-warn" type="button">从框内导入 Scenario JSON</button>
                </div>
              </div>
            </div>
          </div>
          <div class="studio-right">
            <div class="studio-canvas-wrap">
              <canvas id="studio-canvas"></canvas>
            </div>
            <div class="studio-diag-bar">
              ${
                rep.valid
                  ? `<span class="rw-chip rw-chip-ok">全部结构、可达性与配方校验通过 (${d.map.width}×${d.map.height}, ${d.stations.length} 设备, ${d.workers.length} 研究员)</span>`
                  : rep.diagnostics
                      .slice(0, 4)
                      .map((diag) => `<div class="reason-box" style="margin-top:2px;"><strong>${esc(diag.code)}</strong>: ${esc(diag.message_zh)} — <span class="muted">${esc(diag.hint_zh)}</span></div>`)
                      .join("")
              }
            </div>
          </div>
        </div>
        <div class="studio-footer">
          <button id="st-btn-back" class="rw-btn" type="button">返回当前实验室</button>
          <button id="st-btn-launch" class="rw-btn rw-btn-primary" type="button" ${rep.valid ? "" : "disabled"}>以此自定义剧本开新局</button>
        </div>
      </div>
    `;

    const canvas = this.root.querySelector<HTMLCanvasElement>("#studio-canvas");
    if (canvas) this.drawStudioCanvas(canvas);
    this.bindEvents();
  }

  private bindEvents(): void {
    const d = this.draft!;
    this.root.querySelector("#st-btn-close")?.addEventListener("click", () => this.close());
    this.root.querySelector("#st-btn-back")?.addEventListener("click", () => this.close());
    this.root.querySelector("#st-btn-launch")?.addEventListener("click", () => {
      if (this.report.valid) {
        const payload = JSON.stringify(d);
        this.root.classList.add("hidden");
        this.root.innerHTML = "";
        this.onLaunch(payload);
      }
    });

    this.root.querySelectorAll<HTMLButtonElement>(".studio-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        this.activeTab = btn.dataset.tab as StudioTab;
        this.render();
      });
    });

    this.root.querySelector("#st-btn-export-json")?.addEventListener("click", () => {
      this.jsonIoText = JSON.stringify(d, null, 2);
      this.render();
    });

    this.root.querySelector("#st-btn-import-json")?.addEventListener("click", () => {
      const ta = this.root.querySelector<HTMLTextAreaElement>("#st-json-io");
      if (!ta) return;
      try {
        const parsed = JSON.parse(ta.value) as ScenarioData;
        this.draft = parsed;
        this.jsonIoText = ta.value;
        this.revalidateAndRender();
      } catch {
        this.report = {
          valid: false,
          diagnostics: [
            {
              severity: "error",
              code: "PARSE_ERROR",
              message_zh: "粘贴内容不是有效的 JSON 对象",
              hint_zh: "检查括号与逗号格式"
            }
          ]
        };
        this.render();
      }
    });

    // Tab 1 bindings
    this.root.querySelector<HTMLInputElement>("#st-meta-id")?.addEventListener("change", (ev) => {
      d.scenario_id = (ev.currentTarget as HTMLInputElement).value.trim() || "custom_lab";
      this.revalidateAndRender();
    });
    this.root.querySelector<HTMLInputElement>("#st-meta-name")?.addEventListener("change", (ev) => {
      d.name_zh = (ev.currentTarget as HTMLInputElement).value;
      this.revalidateAndRender();
    });
    this.root.querySelector<HTMLInputElement>("#st-meta-desc")?.addEventListener("change", (ev) => {
      d.description_zh = (ev.currentTarget as HTMLInputElement).value;
      this.revalidateAndRender();
    });
    this.root.querySelector("#st-btn-resize")?.addEventListener("click", () => {
      const w = Number(this.root.querySelector<HTMLInputElement>("#st-map-w")?.value ?? d.map.width);
      const h = Number(this.root.querySelector<HTMLInputElement>("#st-map-h")?.value ?? d.map.height);
      this.resizeMap(w, h);
    });
    this.root.querySelector("#st-btn-toggle-day")?.addEventListener("click", () => {
      d.day_cycle = d.day_cycle ? null : { ms_per_game_hour: 60_000, start_hour: 8, apply_room_speed_effects: true };
      this.revalidateAndRender();
    });
    this.root.querySelector<HTMLInputElement>("#st-day-ms")?.addEventListener("change", (ev) => {
      if (d.day_cycle) {
        d.day_cycle.ms_per_game_hour = Math.max(1000, Number((ev.currentTarget as HTMLInputElement).value) || 60_000);
        this.revalidateAndRender();
      }
    });
    this.root.querySelector<HTMLInputElement>("#st-day-hr")?.addEventListener("change", (ev) => {
      if (d.day_cycle) {
        d.day_cycle.start_hour = Math.max(0, Math.min(23, Number((ev.currentTarget as HTMLInputElement).value) || 0));
        this.revalidateAndRender();
      }
    });
    this.root.querySelector<HTMLInputElement>("#st-lead-sec")?.addEventListener("change", (ev) => {
      const sec = Math.max(0, Number((ev.currentTarget as HTMLInputElement).value) || 0);
      d.procurement_lead_time_ms = sec > 0 ? sec * 1000 : null;
      this.revalidateAndRender();
    });

    // Tab 2 bindings
    this.root.querySelectorAll<HTMLButtonElement>(".st-brush").forEach((btn) => {
      btn.addEventListener("click", () => {
        const b = btn.dataset.brush!;
        if (b === "select") this.brush = { mode: "select" };
        else if (b === "erase") this.brush = { mode: "erase_station" };
        else if (b.startsWith("tile:")) this.brush = { mode: "tile", tile: b.slice(5) as TileKind };
        else if (b.startsWith("st:")) this.brush = { mode: "station", kind: b.slice(3) as StationKind };
        this.render();
      });
    });
    this.root.querySelector("#st-btn-rot")?.addEventListener("click", () => {
      this.orientation = nextOrientation(this.orientation);
      this.render();
    });
    const selSt = d.stations[this.selectedStationIdx];
    if (selSt) {
      this.root.querySelector<HTMLInputElement>("#st-sel-id")?.addEventListener("change", (ev) => {
        selSt.id = (ev.currentTarget as HTMLInputElement).value.trim() || selSt.id;
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-sel-name")?.addEventListener("change", (ev) => {
        selSt.name_zh = (ev.currentTarget as HTMLInputElement).value;
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-sel-clean")?.addEventListener("change", (ev) => {
        selSt.clean_ms = Math.max(0, Number((ev.currentTarget as HTMLInputElement).value) || 0);
        this.revalidateAndRender();
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-sel-av").forEach((btn) => {
        btn.addEventListener("click", () => {
          selSt.initial_availability = btn.dataset.av as StationAvailability;
          this.revalidateAndRender();
        });
      });
    }

    // Tab 3 bindings (Workers)
    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-w").forEach((btn) => {
      btn.addEventListener("click", () => {
        this.selectedWorkerIdx = Number(btn.dataset.idx);
        this.render();
      });
    });
    this.root.querySelector("#st-btn-add-w")?.addEventListener("click", () => {
      const storage = d.stations.find((s) => s.kind === "storage") ?? d.stations[0];
      const pos = storage?.entry_pos ?? d.workers[0]?.start_pos ?? { x: 2, y: 2 };
      const nw: WorkerDef = {
        id: `w-custom-${d.workers.length + 1}`,
        name_zh: `研究员${d.workers.length + 1}`,
        start_pos: { ...pos },
        walk_ms_per_tile: 1000,
        initially_active: true,
        preferences: { buffer_prep: 2, prep: 2, centrifuge: 2, chromatography: 2, tff: 2, analytics: 2, archive: 2, cleaning: 2 },
        shift_label_zh: "机动班"
      };
      d.workers.push(nw);
      this.selectedWorkerIdx = d.workers.length - 1;
      this.revalidateAndRender();
    });
    const selW = d.workers[this.selectedWorkerIdx];
    if (selW) {
      this.root.querySelector<HTMLInputElement>("#st-w-id")?.addEventListener("change", (ev) => {
        selW.id = (ev.currentTarget as HTMLInputElement).value.trim() || selW.id;
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-w-name")?.addEventListener("change", (ev) => {
        selW.name_zh = (ev.currentTarget as HTMLInputElement).value;
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-w-walk")?.addEventListener("change", (ev) => {
        selW.walk_ms_per_tile = Math.max(100, Number((ev.currentTarget as HTMLInputElement).value) || 1000);
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-w-shift")?.addEventListener("change", (ev) => {
        selW.shift_label_zh = (ev.currentTarget as HTMLInputElement).value || null;
        this.revalidateAndRender();
      });
      this.root.querySelector("#st-w-del")?.addEventListener("click", () => {
        if (d.workers.length > 1) {
          d.workers.splice(this.selectedWorkerIdx, 1);
          this.selectedWorkerIdx = Math.max(0, this.selectedWorkerIdx - 1);
          this.revalidateAndRender();
        }
      });
      this.root.querySelector("#st-w-pick-pos")?.addEventListener("click", () => {
        this.brush = { mode: "pick_worker_pos", workerIdx: this.selectedWorkerIdx };
        this.render();
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-w-pref").forEach((btn) => {
        const nextL = (c: number) => (c === 0 ? 1 : c >= 4 ? 0 : c + 1);
        const nextR = (c: number) => (c === 0 ? 4 : c <= 1 ? 0 : c - 1);
        btn.addEventListener("click", () => {
          selW.preferences[btn.dataset.cat as WorkCategory] = nextL(Number(btn.dataset.cur));
          this.revalidateAndRender();
        });
        btn.addEventListener("contextmenu", (ev) => {
          ev.preventDefault();
          selW.preferences[btn.dataset.cat as WorkCategory] = nextR(Number(btn.dataset.cur));
          this.revalidateAndRender();
        });
      });
    }

    // Tab 4 bindings (Materials & Tools)
    this.root.querySelector("#st-btn-add-mat")?.addEventListener("click", () => {
      d.materials.push({ id: `mat_${d.materials.length + 1}`, name_zh: `试剂#${d.materials.length + 1}`, unit_zh: "份", initial_stock: 6 });
      this.revalidateAndRender();
    });
    this.root.querySelectorAll<HTMLInputElement>(".st-mat-id").forEach((el) =>
      el.addEventListener("change", () => {
        d.materials[Number(el.dataset.idx)]!.id = el.value.trim();
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-mat-name").forEach((el) =>
      el.addEventListener("change", () => {
        d.materials[Number(el.dataset.idx)]!.name_zh = el.value;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-mat-unit").forEach((el) =>
      el.addEventListener("change", () => {
        d.materials[Number(el.dataset.idx)]!.unit_zh = el.value;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-mat-qty").forEach((el) =>
      el.addEventListener("change", () => {
        d.materials[Number(el.dataset.idx)]!.initial_stock = Math.max(0, Number(el.value) || 0);
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-mat-del").forEach((el) =>
      el.addEventListener("click", () => {
        d.materials.splice(Number(el.dataset.idx), 1);
        this.revalidateAndRender();
      })
    );
    this.root.querySelector("#st-btn-add-tool")?.addEventListener("click", () => {
      const dock = d.stations.find((s) => s.kind === "tool_dock")?.id ?? "dock-1";
      d.tools.push({ id: `tool-${d.tools.length + 1}`, name_zh: `清洁套件#${d.tools.length + 1}`, dock_station_id: dock, initially_accepting: true });
      this.revalidateAndRender();
    });
    this.root.querySelectorAll<HTMLInputElement>(".st-tool-id").forEach((el) =>
      el.addEventListener("change", () => {
        d.tools[Number(el.dataset.idx)]!.id = el.value.trim();
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-tool-name").forEach((el) =>
      el.addEventListener("change", () => {
        d.tools[Number(el.dataset.idx)]!.name_zh = el.value;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-tool-dock").forEach((el) =>
      el.addEventListener("click", () => {
        d.tools[Number(el.dataset.idx)]!.dock_station_id = el.dataset.dock!;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-tool-del").forEach((el) =>
      el.addEventListener("click", () => {
        d.tools.splice(Number(el.dataset.idx), 1);
        this.revalidateAndRender();
      })
    );

    // Tab 5 bindings (Recipes)
    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-rec").forEach((btn) =>
      btn.addEventListener("click", () => {
        this.selectedRecipeIdx = Number(btn.dataset.idx);
        this.render();
      })
    );
    this.root.querySelector("#st-btn-add-rec")?.addEventListener("click", () => {
      d.recipes.push({
        id: `recipe_${d.recipes.length + 1}`,
        name_zh: `自定义工艺#${d.recipes.length + 1}`,
        stages: [
          { name_zh: "制备", category: "prep", station_kind: "prep", manual_ms: 8000, auto_ms: null, consumables: {} },
          { name_zh: "归档入库", category: "archive", station_kind: "archive", manual_ms: 4000, auto_ms: null, consumables: {} }
        ]
      });
      this.selectedRecipeIdx = d.recipes.length - 1;
      this.revalidateAndRender();
    });
    const rec = d.recipes[this.selectedRecipeIdx];
    if (rec) {
      this.root.querySelector<HTMLInputElement>("#st-rec-id")?.addEventListener("change", (ev) => {
        rec.id = (ev.currentTarget as HTMLInputElement).value.trim() || rec.id;
        this.revalidateAndRender();
      });
      this.root.querySelector<HTMLInputElement>("#st-rec-name")?.addEventListener("change", (ev) => {
        rec.name_zh = (ev.currentTarget as HTMLInputElement).value;
        this.revalidateAndRender();
      });
      this.root.querySelector("#st-btn-del-rec")?.addEventListener("click", () => {
        d.recipes.splice(this.selectedRecipeIdx, 1);
        this.selectedRecipeIdx = Math.max(0, this.selectedRecipeIdx - 1);
        this.revalidateAndRender();
      });
      this.root.querySelector("#st-btn-add-stage")?.addEventListener("click", () => {
        const idx = Math.max(0, rec.stages.length - 1);
        rec.stages.splice(idx, 0, {
          name_zh: "新增工序",
          category: "prep",
          station_kind: "prep",
          manual_ms: 6000,
          auto_ms: 8000,
          consumables: {}
        });
        this.revalidateAndRender();
      });
      this.root.querySelectorAll<HTMLInputElement>(".st-stg-name").forEach((el) =>
        el.addEventListener("change", () => {
          rec.stages[Number(el.dataset.s)]!.name_zh = el.value;
          this.revalidateAndRender();
        })
      );
      this.root.querySelectorAll<HTMLInputElement>(".st-stg-man").forEach((el) =>
        el.addEventListener("change", () => {
          rec.stages[Number(el.dataset.s)]!.manual_ms = Math.max(1000, Number(el.value) || 1000);
          this.revalidateAndRender();
        })
      );
      this.root.querySelectorAll<HTMLInputElement>(".st-stg-auto").forEach((el) =>
        el.addEventListener("change", () => {
          const v = Math.max(0, Number(el.value) || 0);
          rec.stages[Number(el.dataset.s)]!.auto_ms = v > 0 ? v : null;
          this.revalidateAndRender();
        })
      );
      this.root.querySelectorAll<HTMLButtonElement>(".st-stg-kind").forEach((el) =>
        el.addEventListener("click", () => {
          const stg = rec.stages[Number(el.dataset.s)]!;
          const sk = el.dataset.sk as StationKind;
          stg.station_kind = sk;
          stg.category = stationCategory(sk);
          if (sk === "archive") stg.auto_ms = null;
          this.revalidateAndRender();
        })
      );
      this.root.querySelectorAll<HTMLInputElement>(".st-stg-mat").forEach((el) =>
        el.addEventListener("change", () => {
          const stg = rec.stages[Number(el.dataset.s)]!;
          const q = Math.max(0, Math.floor(Number(el.value) || 0));
          if (q > 0) stg.consumables[el.dataset.m!] = q;
          else delete stg.consumables[el.dataset.m!];
          this.revalidateAndRender();
        })
      );
      this.root.querySelectorAll<HTMLButtonElement>(".st-stg-del").forEach((el) =>
        el.addEventListener("click", () => {
          rec.stages.splice(Number(el.dataset.s), 1);
          this.revalidateAndRender();
        })
      );
    }

    // Tab 6 bindings (Orders + Storyteller Incidents)
    this.root.querySelector("#st-btn-add-ord")?.addEventListener("click", () => {
      const rId = d.recipes[0]?.id ?? "";
      d.initial_orders.push({ order_code: `ORD-CUST-${d.initial_orders.length + 1}`, recipe_id: rId, priority: "normal" });
      this.revalidateAndRender();
    });
    this.root.querySelectorAll<HTMLInputElement>(".st-ord-code").forEach((el) =>
      el.addEventListener("change", () => {
        d.initial_orders[Number(el.dataset.idx)]!.order_code = el.value.trim();
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-ord-rec").forEach((el) =>
      el.addEventListener("click", () => {
        d.initial_orders[Number(el.dataset.idx)]!.recipe_id = el.dataset.rec!;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-ord-prio").forEach((el) =>
      el.addEventListener("click", () => {
        d.initial_orders[Number(el.dataset.idx)]!.priority = el.dataset.prio as OrderPriority;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-ord-del").forEach((el) =>
      el.addEventListener("click", () => {
        d.initial_orders.splice(Number(el.dataset.idx), 1);
        this.revalidateAndRender();
      })
    );

    const ensureInc = (): ScheduledIncidentDef[] => {
      if (!d.scheduled_incidents) d.scheduled_incidents = [];
      return d.scheduled_incidents;
    };
    this.root.querySelector("#st-btn-inc-fault")?.addEventListener("click", () => {
      const stId = d.stations.find((s) => s.kind !== "storage" && s.kind !== "archive")?.id ?? d.stations[0]?.id ?? "prep-1";
      ensureInc().push({ kind: "inject_station_fault", at_ms: 120_000, station_id: stId, auto_repair_after_ms: 30_000, reason_zh: "剧本预定过载停机" });
      this.revalidateAndRender();
    });
    this.root.querySelector("#st-btn-inc-order")?.addEventListener("click", () => {
      const rId = d.recipes[0]?.id ?? "";
      ensureInc().push({ kind: "arrive_order", at_ms: 180_000, order_code: `URG-${ensureInc().length + 1}`, recipe_id: rId, priority: "urgent" });
      this.revalidateAndRender();
    });
    this.root.querySelector("#st-btn-inc-supply")?.addEventListener("click", () => {
      const mId = d.materials[0]?.id ?? "prep_kit";
      ensureInc().push({ kind: "supply_delivery", at_ms: 240_000, material_id: mId, quantity: 4 });
      this.revalidateAndRender();
    });
    this.root.querySelectorAll<HTMLInputElement>(".st-inc-at").forEach((el) =>
      el.addEventListener("change", () => {
        ensureInc()[Number(el.dataset.idx)]!.at_ms = Math.max(0, Number(el.value) || 0) * 1000;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-st").forEach((el) =>
      el.addEventListener("click", () => {
        const inc = ensureInc()[Number(el.dataset.idx)];
        if (inc && inc.kind === "inject_station_fault") inc.station_id = el.dataset.st!;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-inc-code").forEach((el) =>
      el.addEventListener("change", () => {
        const inc = ensureInc()[Number(el.dataset.idx)];
        if (inc && inc.kind === "arrive_order") inc.order_code = el.value.trim();
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-mat").forEach((el) =>
      el.addEventListener("click", () => {
        const inc = ensureInc()[Number(el.dataset.idx)];
        if (inc && inc.kind === "supply_delivery") inc.material_id = el.dataset.mat!;
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLInputElement>(".st-inc-qty").forEach((el) =>
      el.addEventListener("change", () => {
        const inc = ensureInc()[Number(el.dataset.idx)];
        if (inc && inc.kind === "supply_delivery") inc.quantity = Math.max(1, Number(el.value) || 1);
        this.revalidateAndRender();
      })
    );
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-del").forEach((el) =>
      el.addEventListener("click", () => {
        ensureInc().splice(Number(el.dataset.idx), 1);
        this.revalidateAndRender();
      })
    );
  }
}
