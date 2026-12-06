import { svgIcon } from "./icons.js";
import type {
  GridPos,
  Orientation,
  SimCommand,
  StationKind,
  TileKind,
  WorkerDef,
  WorldView
} from "./world-client.js";

export type ArchitectTool =
  | { mode: "tile"; tile: TileKind; label: string; desc: string }
  | { mode: "station"; stationKind: StationKind; label: string; desc: string }
  | { mode: "demolish"; label: string; desc: string };

export interface ArchitectState {
  activeTool: ArchitectTool | null;
  orientation: Orientation;
  roomLabelInput: string;
}

export const ARCHITECT_GROUPS: Array<{
  title: string;
  tools: ArchitectTool[];
}> = [
  {
    title: "结构与扩建",
    tools: [
      { mode: "tile", tile: "floor", label: "铺洁净地板", desc: "拖拽拉框铺设室内洁净地板" },
      { mode: "tile", tile: "wall", label: "砌洁净隔墙", desc: "拖拽拉框围合封闭房间或隔断" },
      { mode: "tile", tile: "door", label: "装自动感应门", desc: "连接走廊与房间通道" },
      { mode: "tile", tile: "outdoor", label: "拆回室外空地", desc: "清除多余墙体/地板还原扩建区" },
      { mode: "demolish", label: "拆除空闲设备", desc: "点击地图上任意空闲非核心设备拆除" }
    ]
  },
  {
    title: "PD 工艺设备",
    tools: [
      { mode: "station", stationKind: "buffer_prep", label: "配液安全柜", desc: "3×2 · 配制缓冲液 (Stage 1)" },
      { mode: "station", stationKind: "prep", label: "样品制备台", desc: "3×2 · 制备/解冻上样" },
      { mode: "station", stationKind: "centrifuge", label: "高速离心机", desc: "3×2 · 离心澄清" },
      { mode: "station", stationKind: "chromatography", label: "ÄKTA 层析系统", desc: "3×2 · 蛋白纯化层析" },
      { mode: "station", stationKind: "tff", label: "超滤系统 TFF", desc: "3×2 · UF/DF 浓缩换液" },
      { mode: "station", stationKind: "analytics", label: "UPLC 分析仪", desc: "3×2 · SEC/纯度检测" }
    ]
  },
  {
    title: "仓储与洗消",
    tools: [
      { mode: "station", stationKind: "storage", label: "冷链物料库", desc: "4×2 · 耗材/原样货架" },
      { mode: "station", stationKind: "archive", label: "-80℃ 留样柜", desc: "4×2 · 成品留样归档" },
      { mode: "station", stationKind: "tool_dock", label: "CIP 洗消站", desc: "4×2 · 同步新增 1 套清洁套件" }
    ]
  },
  {
    title: "员工考勤与生活",
    tools: [
      { mode: "station", stationKind: "timeclock", label: "考勤打卡机", desc: "1×1 · 上下班刷卡" },
      { mode: "station", stationKind: "cafeteria", label: "员工餐厅", desc: "3×2 · 恢复饱腹感" },
      { mode: "station", stationKind: "lounge", label: "咖啡休息角", desc: "3×2 · 喝咖啡恢复精力" },
      { mode: "station", stationKind: "restroom", label: "独立卫生间", desc: "2×2 · 解决如厕需求" }
    ]
  }
];

export function nextOrientation(cur: Orientation): Orientation {
  switch (cur) {
    case "south":
      return "west";
    case "west":
      return "north";
    case "north":
      return "east";
    case "east":
      return "south";
  }
}

export function orientationLabelZh(o: Orientation): string {
  switch (o) {
    case "south":
      return "朝南 (入口在下方)";
    case "north":
      return "朝北 (入口在上方)";
    case "east":
      return "朝东 (入口在右侧)";
    case "west":
      return "朝西 (入口在左侧)";
  }
}

export function stationBlueprintGeometry(
  kind: StationKind,
  topLeft: GridPos,
  orientation: Orientation
): { footprint: GridPos[]; entryPos: GridPos } {
  let baseW = 3;
  let baseH = 2;
  if (kind === "storage" || kind === "archive" || kind === "tool_dock") {
    baseW = 4;
    baseH = 2;
  } else if (kind === "restroom") {
    baseW = 2;
    baseH = 2;
  } else if (kind === "campus_gate") {
    baseW = 2;
    baseH = 1;
  } else if (kind === "timeclock") {
    baseW = 1;
    baseH = 1;
  }

  const w = orientation === "south" || orientation === "north" ? baseW : baseH;
  const h = orientation === "south" || orientation === "north" ? baseH : baseW;

  const footprint: GridPos[] = [];
  for (let dy = 0; dy < h; dy++) {
    for (let dx = 0; dx < w; dx++) {
      footprint.push({ x: topLeft.x + dx, y: topLeft.y + dy });
    }
  }

  let ex = topLeft.x + Math.floor(w / 2);
  let ey = topLeft.y + h;
  if (orientation === "north") {
    ex = topLeft.x + Math.floor(w / 2);
    ey = topLeft.y - 1;
  } else if (orientation === "east") {
    ex = topLeft.x + w;
    ey = topLeft.y + Math.floor(h / 2);
  } else if (orientation === "west") {
    ex = topLeft.x - 1;
    ey = topLeft.y + Math.floor(h / 2);
  }

  return { footprint, entryPos: { x: ex, y: ey } };
}

export function isPlacementLocallyValid(
  view: WorldView,
  kind: StationKind,
  topLeft: GridPos,
  orientation: Orientation
): boolean {
  const { footprint, entryPos } = stationBlueprintGeometry(kind, topLeft, orientation);
  const { width, height, tiles } = view.map;

  const occupied = new Set<string>();
  for (const st of view.stations) {
    for (const p of st.footprint) {
      occupied.add(`${p.x},${p.y}`);
    }
  }

  for (const p of footprint) {
    if (p.x < 0 || p.y < 0 || p.x >= width || p.y >= height) return false;
    const t = tiles[p.y * width + p.x];
    if (kind === "campus_gate") {
      if (t !== "floor" && t !== "outdoor") return false;
    } else if (t !== "floor") {
      return false;
    }
    if (occupied.has(`${p.x},${p.y}`)) return false;
  }

  if (
    entryPos.x < 0 ||
    entryPos.y < 0 ||
    entryPos.x >= width ||
    entryPos.y >= height
  ) {
    return false;
  }
  const et = tiles[entryPos.y * width + entryPos.x];
  if (et === "wall") return false;
  if (occupied.has(`${entryPos.x},${entryPos.y}`)) return false;

  return true;
}

export function toolKey(t: ArchitectTool): string {
  if (t.mode === "tile") return `tile:${t.tile}`;
  if (t.mode === "station") return `st:${t.stationKind}`;
  return "demolish";
}

export function renderArchitectDrawer(
  body: HTMLElement,
  view: WorldView,
  state: ArchitectState,
  onPickTool: (tool: ArchitectTool | null) => void,
  onRotate: () => void,
  onRoomLabelChange: (val: string) => void,
  onCommand: (cmd: SimCommand) => void
): void {
  const activeKey = state.activeTool ? toolKey(state.activeTool) : "";

  body.innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:8px;padding:5px 8px;background:#13171b;border:1px solid #303943;">
      <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
        <span class="rw-chip rw-chip-warn">GOD MODE · 导演即时造物</span>
        <span class="muted">当前方向：<strong style="color:#f4c869;">${orientationLabelZh(state.orientation)}</strong></span>
        <button id="arch-btn-rotate" class="rw-btn" type="button">${svgIcon("rotate", 12)}<span>旋转方向 (R)</span></button>
        <input id="arch-room-label" class="rw-input" type="text" placeholder="新扩建房间名称(可选)" value="${state.roomLabelInput.replaceAll('"', "&quot;")}" style="width:160px;" />
      </div>
      <div style="display:flex;align-items:center;gap:6px;">
        ${state.activeTool ? `<button id="arch-btn-cancel" class="rw-btn rw-btn-warn" type="button">取消当前蓝图 (右键/Esc)</button>` : `<span class="muted">选择任意蓝图后在地图点击或拖拽施工</span>`}
      </div>
    </div>

    <div class="arch-groups">
      ${ARCHITECT_GROUPS.map(
        (g) => `<div class="rw-panel-block">
          <h4>${g.title}</h4>
          <div class="arch-tool-grid">
            ${g.tools
              .map((t) => {
                const k = toolKey(t);
                const active = k === activeKey;
                const iconName =
                  t.mode === "demolish"
                    ? "demolish"
                    : t.mode === "tile"
                      ? "architect"
                      : t.stationKind === "cafeteria"
                        ? "meal"
                        : t.stationKind === "lounge"
                          ? "coffee"
                          : t.stationKind === "restroom"
                            ? "restroom"
                            : t.stationKind === "timeclock"
                              ? "clock_card"
                              : "power";
                return `<button type="button" class="arch-tool-btn ${active ? "active" : ""}" data-arch-key="${k}" title="${t.desc}">
                  <span class="arch-tool-ico">${svgIcon(iconName, 16)}</span>
                  <span class="arch-tool-name">${t.label}</span>
                </button>`;
              })
              .join("")}
          </div>
        </div>`
      ).join("")}
      <div class="rw-panel-block">
        <h4>[GOD] 导演空投与人员调配</h4>
        <div class="action-row" style="flex-wrap:wrap;gap:6px;">
          <button id="arch-btn-spawn-worker" class="rw-btn rw-btn-danger" type="button">[GOD] 现场增派研究员</button>
          ${view.materials
            .map(
              (m) =>
                `<button class="rw-btn arch-btn-grant-mat" data-grant-mat="${m.material_id}" type="button">[GOD] 空投 ${m.name_zh} +5</button>`
            )
            .join("")}
        </div>
        <div class="muted" style="margin-top:6px;">提示：空投耗材无采购提前期，并会将本局标记为导演沙盒模式。</div>
      </div>
    </div>
  `;

  body.querySelector("#arch-btn-rotate")?.addEventListener("click", onRotate);
  body.querySelector("#arch-btn-cancel")?.addEventListener("click", () => onPickTool(null));
  body.querySelector<HTMLInputElement>("#arch-room-label")?.addEventListener("input", (ev) => {
    onRoomLabelChange((ev.currentTarget as HTMLInputElement).value);
  });

  body.querySelector("#arch-btn-spawn-worker")?.addEventListener("click", () => {
    const gate =
      view.stations.find((s) => s.kind === "campus_gate") ??
      view.stations.find((s) => s.kind === "storage");
    const spawnPos: GridPos = gate?.entry_pos ?? { x: 2, y: 2 };
    const seq = view.workers.length + 1;
    const worker: WorkerDef = {
      id: `w-god-${Date.now() % 10000}-${seq}`,
      name_zh: `特派研究员 ${seq}`,
      start_pos: { ...spawnPos },
      walk_ms_per_tile: 1000,
      initially_active: true,
      preferences: {
        buffer_prep: 2,
        prep: 2,
        centrifuge: 2,
        chromatography: 2,
        tff: 2,
        analytics: 2,
        archive: 2,
        cleaning: 2
      },
      shift_label_zh: "导演编队"
    };
    onCommand({ kind: "spawn_worker", worker });
  });

  body.querySelectorAll<HTMLButtonElement>(".arch-btn-grant-mat").forEach((btn) => {
    btn.addEventListener("click", () => {
      onCommand({
        kind: "director_grant_material",
        material_id: btn.dataset.grantMat!,
        quantity: 5
      });
    });
  });

  const allTools = ARCHITECT_GROUPS.flatMap((g) => g.tools);
  body.querySelectorAll<HTMLButtonElement>("[data-arch-key]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const k = btn.dataset.archKey!;
      const picked = allTools.find((t) => toolKey(t) === k) ?? null;
      if (picked && activeKey === k) {
        onPickTool(null);
      } else {
        onPickTool(picked);
      }
    });
  });
}
