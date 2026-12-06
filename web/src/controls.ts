import { renderArchitectDrawer, type ArchitectState, type ArchitectTool } from "./architect.js";
import { svgIcon } from "./icons.js";
import { renderPoliciesDrawer } from "./policies-drawer.js";
import {
  formatSimTime,
  type BranchComparisonReport,
  type OrderPriority,
  type SavedSnapshotEntry,
  type SelectedEntity,
  type SimCommand,
  type StationKind,
  type TimeAssignment,
  type WorkCategory,
  type WorldView
} from "./world-client.js";

export type DrawerKind =
  | "policies"
  | "architect"
  | "workers"
  | "schedule"
  | "orders"
  | "flow"
  | "ops"
  | "log"
  | null;

export interface DrawerContext {
  view: WorldView;
  recipeIds: Array<{ id: string; name_zh: string }>;
  snapshots: SavedSnapshotEntry[];
  lastComparison: BranchComparisonReport | null;
  architect: ArchitectState;
  activeScheduleBrush: TimeAssignment;
  scheduleClipboard: TimeAssignment[] | null;
  onCloseDrawer: () => void;
  onSelect: (sel: SelectedEntity) => void;
  onCommand: (cmd: SimCommand) => void;
  onPickArchitectTool: (tool: ArchitectTool | null) => void;
  onRotateArchitect: () => void;
  onRoomLabelChange: (label: string) => void;
  onSetScheduleBrush: (a: TimeAssignment) => void;
  onCopySchedule: (hours: TimeAssignment[]) => void;
  onSaveSnapshot: (label?: string) => void;
  onRestoreSnapshotEntry: (snapId: string) => void;
  onImportSnapshotJson: (jsonText: string) => void;
  onExportSnapshotJson: () => string;
  onExportCommandLogJson: () => string;
  onRunCompare: (
    snapId: string,
    horizonDeltaMs: number,
    presetA: string,
    presetB: string
  ) => void;
  onStartAgentDemoReplay?: () => void;
  onImportAgentReplayJson?: (jsonText: string) => void;
}

const ALL_WORKER_CATS: Array<{ k: WorkCategory; l: string }> = [
  { k: "buffer_prep", l: "配液" },
  { k: "prep", l: "制备" },
  { k: "centrifuge", l: "离心" },
  { k: "chromatography", l: "层析" },
  { k: "tff", l: "超滤" },
  { k: "analytics", l: "分析" },
  { k: "archive", l: "归档" },
  { k: "cleaning", l: "清洁" }
];

const FLOW_STAGES_ORDER: Array<{ kind: StationKind; title: string }> = [
  { kind: "buffer_prep", title: "配液制备 (Buffer)" },
  { kind: "prep", title: "样品制备 (Prep)" },
  { kind: "centrifuge", title: "离心收获 (Centrifuge)" },
  { kind: "chromatography", title: "层析纯化 (Chrom)" },
  { kind: "tff", title: "超滤换液 (TFF)" },
  { kind: "analytics", title: "分析检测 (Analytics)" },
  { kind: "archive", title: "归档入库 (Archive)" }
];

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function drawerTitle(kind: Exclude<DrawerKind, null>): string {
  switch (kind) {
    case "policies":
      return "常驻运营策略规则 (Policies — 人类与 AI 智能体共享同源策略引擎)";
    case "architect":
      return "GOD MODE 园区造物与空投台 (Architect — 右键取消 · R 旋转朝向)";
    case "workers":
      return "工作优先级矩阵 (Work 1-4) 与多物料台账";
    case "schedule":
      return "24小时跨天排班与考勤日程 (Schedule — 点击或拖拽刷涂)";
    case "orders":
      return "实验委托列表 (Bills) 与等待条件";
    case "flow":
      return "产线流向、洁净倍率与背压透视 (Flow)";
    case "ops":
      return "世界快照、JSON 校验导入与双分支对比 (Saves)";
    case "log":
      return "离散事件与操作审计日志 (Log)";
  }
}

export function renderDrawer(
  panel: HTMLElement,
  activeDrawer: DrawerKind,
  ctx: DrawerContext
): void {
  if (!activeDrawer) {
    panel.classList.add("hidden");
    panel.innerHTML = "";
    return;
  }
  panel.classList.remove("hidden");

  const timeChip = ctx.view.calendar
    ? `D${ctx.view.calendar.day_index} ${String(ctx.view.calendar.hour_of_day).padStart(2, "0")}:${String(ctx.view.calendar.minute_of_hour).padStart(2, "0")}`
    : formatSimTime(ctx.view.now_ms);

  panel.innerHTML = `
    <div class="rw-win-titlebar">
      <span>${esc(drawerTitle(activeDrawer))}</span>
      <div class="rw-win-title-right">
        <span class="rw-chip mono">${esc(timeChip)}</span>
        <button id="drw-btn-close" class="rw-close-btn" type="button" title="关闭窗口 (Esc)">×</button>
      </div>
    </div>
    <div id="drw-scroll-body" class="rw-drawer-scroll"></div>
  `;
  panel.querySelector("#drw-btn-close")?.addEventListener("click", () => ctx.onCloseDrawer());

  const body = panel.querySelector("#drw-scroll-body") as HTMLElement;
  switch (activeDrawer) {
    case "policies":
      renderPoliciesDrawer(body, ctx.view, ctx.onCommand);
      break;
    case "architect":
      renderArchitectDrawer(
        body,
        ctx.view,
        ctx.architect,
        ctx.onPickArchitectTool,
        ctx.onRotateArchitect,
        ctx.onRoomLabelChange,
        ctx.onCommand
      );
      break;
    case "orders":
      renderOrdersDrawer(body, ctx);
      break;
    case "workers":
      renderWorkersAndMaterialsDrawer(body, ctx);
      break;
    case "schedule":
      renderScheduleDrawer(body, ctx);
      break;
    case "flow":
      renderFlowAndBackpressureDrawer(body, ctx);
      break;
    case "ops":
      renderOpsDrawer(body, ctx);
      break;
    case "log":
      renderLogDrawer(body, ctx);
      break;
  }
}

function renderOrdersDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view, recipeIds } = ctx;
  body.innerHTML = `
    <div class="drawer-columns">
      <div class="rw-panel-block">
        <h4>实验委托清单 (${view.summary.completed_orders}/${view.summary.total_orders} 完成 · 阻塞 ${view.summary.blocked_orders})</h4>
        <table class="data-table">
          <thead>
            <tr><th>工单</th><th>样品</th><th>当前工序</th><th>优先级</th><th>状态</th></tr>
          </thead>
          <tbody>
            ${view.orders
              .map(
                (o) => `<tr data-pick-order="${esc(o.id)}" style="cursor:pointer;">
                  <td><strong>${esc(o.order_code)}</strong><br/><small class="muted mono">${esc(o.id)}</small></td>
                  <td class="mono">${esc(o.sample_id)}</td>
                  <td>${o.completed ? "归档完成" : `第 ${o.current_stage_index + 1}/${o.total_stages} 步 · ${esc(o.current_stage_zh)}`}</td>
                  <td>
                    <button type="button"
                      class="prio-cycle-btn prio-cycle-${o.priority}"
                      data-order-id="${esc(o.id)}"
                      data-cur-prio="${o.priority}"
                      ${o.completed ? "disabled" : ""}
                      title="左键/右键切换优先级 (普通 / 高 / 紧急 / 低)">
                      ${o.priority === "urgent" ? "紧急" : o.priority === "high" ? "高" : o.priority === "low" ? "低" : "普通"}
                    </button>
                  </td>
                  <td>${
                    o.completed
                      ? `<span class="rw-chip rw-chip-ok mono">完成 ${formatSimTime(o.completed_at_ms ?? 0)}</span>`
                      : o.blocked
                        ? `<span class="rw-chip rw-chip-warn">阻塞 (${o.waiting_reasons.length})</span>`
                        : `<span class="rw-chip">推进中</span>`
                  }</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>

      <div style="display:flex;flex-direction:column;gap:8px;">
        <div class="rw-panel-block">
          <h4>新增实验委托 (Add Bill)</h4>
          <p class="muted" style="margin:0 0 6px 0;">
            新增委托会同步接收一份新原始样品入库并绑定工单，<strong>不会自动补充耗材试剂</strong>。
          </p>
          <div class="action-row">
            <input id="drw-new-order-code" class="rw-input" type="text" placeholder="订单号(可选)" style="width:110px;" />
            <div class="rw-seg-group" id="drw-new-order-recipe" aria-label="工艺模板">
              ${recipeIds
                .map(
                  (r, idx) =>
                    `<button type="button" class="rw-seg-btn ${idx === 0 ? "active" : ""}" data-new-recipe="${esc(r.id)}">${esc(r.name_zh)}</button>`
                )
                .join("")}
            </div>
            <div class="rw-seg-group" id="drw-new-order-prio" aria-label="委托优先级">
              <button type="button" class="rw-seg-btn" data-new-prio="urgent">紧急</button>
              <button type="button" class="rw-seg-btn" data-new-prio="high">高</button>
              <button type="button" class="rw-seg-btn active" data-new-prio="normal">普通</button>
              <button type="button" class="rw-seg-btn" data-new-prio="low">低</button>
            </div>
            <button id="drw-btn-add-order" class="rw-btn rw-btn-primary" type="button">
              ${svgIcon("plus", 12)}<span>创建并收样</span>
            </button>
          </div>
        </div>

        <div class="rw-panel-block">
          <h4>当前全部结构化等待条件 (${view.waiting_reasons.length})</h4>
          ${
            view.waiting_reasons.length === 0
              ? `<p class="muted" style="margin:0;">当前无阻塞条件。</p>`
              : view.waiting_reasons
                  .slice(0, 8)
                  .map(
                    (w) => `<div class="reason-box">
                      <strong>${esc(w.subject_id)} · ${esc(w.label_zh)}</strong> (<span class="mono">${esc(w.resource_id)}</span>)<br/>
                      ${esc(w.detail_zh)}
                    </div>`
                  )
                  .join("")
          }
        </div>
      </div>
    </div>
  `;

  body.querySelectorAll<HTMLElement>("[data-pick-order]").forEach((row) => {
    row.addEventListener("click", (ev) => {
      if ((ev.target as HTMLElement).closest("button")) return;
      ctx.onSelect({ kind: "order", id: row.dataset.pickOrder! });
    });
  });

  const prioOrder: OrderPriority[] = ["normal", "high", "urgent", "low"];
  const cyclePrio = (cur: OrderPriority, dir: 1 | -1): OrderPriority => {
    const idx = prioOrder.indexOf(cur);
    const nextIdx = (Math.max(0, idx) + dir + prioOrder.length) % prioOrder.length;
    return prioOrder[nextIdx] ?? "normal";
  };

  body.querySelectorAll<HTMLButtonElement>(".prio-cycle-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cur = (btn.dataset.curPrio as OrderPriority) || "normal";
      ctx.onCommand({
        kind: "set_order_priority",
        order_id: btn.dataset.orderId!,
        priority: cyclePrio(cur, 1)
      });
    });
    btn.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      const cur = (btn.dataset.curPrio as OrderPriority) || "normal";
      ctx.onCommand({
        kind: "set_order_priority",
        order_id: btn.dataset.orderId!,
        priority: cyclePrio(cur, -1)
      });
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-new-recipe]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-new-recipe]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-new-prio]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-new-prio]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelector("#drw-btn-add-order")?.addEventListener("click", () => {
    const code = (body.querySelector("#drw-new-order-code") as HTMLInputElement).value.trim();
    const recipeBtn = body.querySelector<HTMLButtonElement>("[data-new-recipe].active") ?? body.querySelector<HTMLButtonElement>("[data-new-recipe]");
    const prioBtn = body.querySelector<HTMLButtonElement>("[data-new-prio].active");
    const recipe_id = recipeBtn?.dataset.newRecipe ?? recipeIds[0]?.id ?? "";
    const priority = (prioBtn?.dataset.newPrio as OrderPriority) || "normal";
    ctx.onCommand({
      kind: "add_order",
      order_code: code || undefined,
      recipe_id,
      priority
    });
  });
}

function renderWorkersAndMaterialsDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const presentKeys = new Set<WorkCategory>(["cleaning"]);
  for (const w of view.workers) {
    for (const k of Object.keys(w.preferences) as WorkCategory[]) {
      presentKeys.add(k);
    }
  }
  const cats = ALL_WORKER_CATS.filter((c) => presentKeys.has(c.k));

  const nextRankLeft = (cur: number): number => (cur === 0 ? 1 : cur >= 4 ? 0 : cur + 1);
  const nextRankRight = (cur: number): number => (cur === 0 ? 4 : cur <= 1 ? 0 : cur - 1);

  body.innerHTML = `
    <div class="drawer-columns">
      <div class="rw-panel-block">
        <h4>RimWorld 手动工作优先级 (左键 1→2→3→4→空 · 右键 反向循环)</h4>
        <table class="data-table">
          <thead>
            <tr>
              <th>研究员</th>
              <th>接单</th>
              <th>考勤 / 当前 Toil</th>
              ${cats.map((c) => `<th style="text-align:center;">${c.l}</th>`).join("")}
            </tr>
          </thead>
          <tbody>
            ${view.workers
              .map(
                (w) => `<tr>
                  <td>
                    <a href="#" data-pick-worker="${esc(w.id)}" style="color:#93c5fd;font-weight:700;text-decoration:none;">${esc(w.name_zh)}</a>
                    ${w.is_slacking ? `<span class="rw-chip rw-chip-warn" style="margin-left:3px;">摸鱼</span>` : ""}
                  </td>
                  <td>
                    <button class="rw-btn ${w.active ? "rw-btn-warn" : "rw-btn-primary"} drw-worker-toggle" data-worker="${esc(w.id)}" data-active="${w.active ? "false" : "true"}" type="button">
                      ${w.active ? "停领" : "恢复"}
                    </button>
                  </td>
                  <td>${esc(w.step_zh ?? (w.attendance === "off_site" ? "休班离园" : "空闲待命"))}</td>
                  ${cats
                    .map((c) => {
                      const cur = w.preferences[c.k] ?? 0;
                      return `<td style="text-align:center;">
                        <button type="button" class="work-prio-btn work-prio-${cur}" data-worker="${esc(w.id)}" data-cat="${c.k}" data-cur="${cur}" title="左键升序循环 (1→2→3→4→空)，右键降序循环 (空→4→3→2→1)">
                          ${cur === 0 ? "" : cur}
                        </button>
                      </td>`;
                    })
                    .join("")}
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>

      <div class="rw-panel-block">
        <h4>物料守恒台账与补料 (累计收货 = 货架 + 已发未耗 + 已耗 + 报废)</h4>
        <table class="data-table">
          <thead>
            <tr><th>物料</th><th>收货</th><th>货架(可约/已约)</th><th>已发</th><th>已耗</th><th>报废</th></tr>
          </thead>
          <tbody>
            ${view.materials
              .map(
                (m) => `<tr>
                  <td>${esc(m.name_zh)}<br/><small class="muted mono">${esc(m.material_id)}</small></td>
                  <td class="mono">${m.total_received}</td>
                  <td class="mono">${m.shelf_available_total} (${m.shelf_reservable}/${m.shelf_reserved})</td>
                  <td class="mono">${m.issued_unconsumed}</td>
                  <td class="mono">${m.consumed}</td>
                  <td class="mono">${m.scrapped}</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
        <div class="action-row" style="margin-top:10px;">
          <div class="rw-seg-group" id="drw-restock-mat" aria-label="补料品类">
            ${view.materials
              .map(
                (m, idx) =>
                  `<button type="button" class="rw-seg-btn ${idx === 0 ? "active" : ""}" data-restock-mat="${esc(m.material_id)}">${esc(m.name_zh)}</button>`
              )
              .join("")}
          </div>
          <input id="drw-restock-qty" class="rw-input mono" type="number" min="1" step="1" value="2" style="width:68px;" />
          <button id="drw-btn-restock" class="rw-btn rw-btn-primary" type="button">立即补料</button>
        </div>
      </div>
    </div>
  `;

  body.querySelectorAll<HTMLElement>("[data-pick-worker]").forEach((el) => {
    el.addEventListener("click", (ev) => {
      ev.preventDefault();
      ctx.onSelect({ kind: "worker", id: el.dataset.pickWorker! });
    });
  });

  body.querySelectorAll<HTMLElement>(".drw-worker-toggle").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onCommand({
        kind: "set_worker_active",
        worker_id: btn.dataset.worker!,
        active: btn.dataset.active === "true"
      });
    });
  });

  body.querySelectorAll<HTMLButtonElement>(".work-prio-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cur = Number(btn.dataset.cur ?? "0");
      ctx.onCommand({
        kind: "set_worker_preference",
        worker_id: btn.dataset.worker!,
        category: btn.dataset.cat as WorkCategory,
        rank: nextRankLeft(cur)
      });
    });
    btn.addEventListener("contextmenu", (ev) => {
      ev.preventDefault();
      const cur = Number(btn.dataset.cur ?? "0");
      ctx.onCommand({
        kind: "set_worker_preference",
        worker_id: btn.dataset.worker!,
        category: btn.dataset.cat as WorkCategory,
        rank: nextRankRight(cur)
      });
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-restock-mat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-restock-mat]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelector("#drw-btn-restock")?.addEventListener("click", () => {
    const activeMatBtn = body.querySelector<HTMLButtonElement>("[data-restock-mat].active") ?? body.querySelector<HTMLButtonElement>("[data-restock-mat]");
    const material_id = activeMatBtn?.dataset.restockMat ?? view.materials[0]?.material_id ?? "";
    const qty = Math.max(
      1,
      Math.floor(Number((body.querySelector("#drw-restock-qty") as HTMLInputElement).value) || 1)
    );
    ctx.onCommand({ kind: "restock_material", material_id, quantity: qty });
  });
}

function renderScheduleDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view, activeScheduleBrush, scheduleClipboard } = ctx;
  if (!view.calendar) {
    body.innerHTML = `<div class="rw-panel-block">
      <h4>24小时跨天排班 (Schedule Timetable)</h4>
      <p class="muted" style="margin:0;">当前加载的是标准 PD 工艺室连续稳态场景，未启用跨天日夜排班。可在「菜单 Menu (Esc) → 生物医药研发园区」切换体验多班次排班与打卡。</p>
    </div>`;
    return;
  }

  const curHour = view.calendar.hour_of_day;
  const brushes: Array<{ key: TimeAssignment; label: string }> = [
    { key: "anything", label: "自由 Anything" },
    { key: "work", label: "工作 Work" },
    { key: "joy", label: "休息/娱乐 Joy" },
    { key: "sleep", label: "休班 Sleep" }
  ];

  body.innerHTML = `
    <div class="rw-panel-block">
      <div class="sched-toolbar">
        <span class="muted">画笔选择：</span>
        ${brushes
          .map(
            (b) => `<button type="button" class="rw-btn sched-brush-btn sched-cell-${b.key} ${activeScheduleBrush === b.key ? "active" : ""}" data-sched-brush="${b.key}">
              ${esc(b.label)}
            </button>`
          )
          .join("")}
        <span class="muted" style="margin-left:auto;">第 ${view.calendar.day_index} 天 · 当前 ${String(curHour).padStart(2, "0")} 时（高亮列）· 休班不强行中断在手实验，交接后自动打卡</span>
      </div>

      <div style="overflow-x:auto;margin-top:8px;">
        <table class="sched-table">
          <thead>
            <tr>
              <th class="sched-worker-col">研究员 / 班次</th>
              <th class="sched-copy-col">整行</th>
              ${Array.from({ length: 24 }, (_, h) => `<th class="mono ${h === curHour ? "now-hour" : ""}">${String(h).padStart(2, "0")}</th>`).join("")}
            </tr>
          </thead>
          <tbody>
            ${view.workers
              .map((w) => {
                const slots = w.schedule ?? Array<TimeAssignment>(24).fill("anything");
                return `<tr data-sched-row="${esc(w.id)}">
                  <td class="sched-worker-col">
                    <a href="#" data-pick-worker="${esc(w.id)}" style="color:#93c5fd;font-weight:700;text-decoration:none;">${esc(w.name_zh)}</a>
                    <small class="muted" style="margin-left:4px;">${esc(w.shift_label_zh ?? "")}</small>
                  </td>
                  <td class="sched-copy-col">
                    <button type="button" class="rw-mini-btn drw-sched-copy" data-worker="${esc(w.id)}" title="复制整行排班">复制</button>
                    <button type="button" class="rw-mini-btn drw-sched-paste" data-worker="${esc(w.id)}" ${scheduleClipboard ? "" : "disabled"} title="粘贴整行排班">粘贴</button>
                  </td>
                  ${slots
                    .map(
                      (a, h) => `<td>
                        <button type="button"
                          class="sched-cell sched-cell-${a} ${h === curHour ? "now-hour" : ""}"
                          data-worker="${esc(w.id)}"
                          data-hour="${h}"
                          title="${esc(w.name_zh)} ${String(h).padStart(2, "0")}:00 → ${esc(a)}"
                        ></button>
                      </td>`
                    )
                    .join("")}
                </tr>`;
              })
              .join("")}
          </tbody>
        </table>
      </div>
    </div>
  `;

  body.querySelectorAll<HTMLElement>("[data-pick-worker]").forEach((el) => {
    el.addEventListener("click", (ev) => {
      ev.preventDefault();
      ctx.onSelect({ kind: "worker", id: el.dataset.pickWorker! });
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-sched-brush]").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onSetScheduleBrush(btn.dataset.schedBrush as TimeAssignment);
    });
  });

  body.querySelectorAll<HTMLButtonElement>(".drw-sched-copy").forEach((btn) => {
    btn.addEventListener("click", () => {
      const w = view.workers.find((x) => x.id === btn.dataset.worker);
      if (w?.schedule) ctx.onCopySchedule([...w.schedule]);
    });
  });

  body.querySelectorAll<HTMLButtonElement>(".drw-sched-paste").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (!ctx.scheduleClipboard) return;
      const wid = btn.dataset.worker!;
      const byAssign = new Map<TimeAssignment, number[]>();
      ctx.scheduleClipboard.forEach((a, h) => {
        const list = byAssign.get(a) ?? [];
        list.push(h);
        byAssign.set(a, list);
      });
      for (const [assignment, hours] of byAssign.entries()) {
        ctx.onCommand({ kind: "set_worker_schedule", worker_id: wid, hours, assignment });
      }
    });
  });

  let paintingWorker: string | null = null;
  const paintedHours = new Set<number>();

  const flushPaint = (): void => {
    if (!paintingWorker || paintedHours.size === 0) return;
    const wid = paintingWorker;
    const hours = [...paintedHours].sort((a, b) => a - b);
    paintingWorker = null;
    paintedHours.clear();
    ctx.onCommand({
      kind: "set_worker_schedule",
      worker_id: wid,
      hours,
      assignment: ctx.activeScheduleBrush
    });
  };

  body.querySelectorAll<HTMLButtonElement>(".sched-cell").forEach((cell) => {
    const wid = cell.dataset.worker!;
    const hour = Number(cell.dataset.hour);

    const markCell = (): void => {
      paintedHours.add(hour);
      cell.classList.remove(
        "sched-cell-anything",
        "sched-cell-work",
        "sched-cell-joy",
        "sched-cell-sleep"
      );
      cell.classList.add(`sched-cell-${ctx.activeScheduleBrush}`);
    };

    cell.addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      paintingWorker = wid;
      paintedHours.clear();
      markCell();
      window.addEventListener("mouseup", flushPaint, { once: true });
    });

    cell.addEventListener("mouseenter", (ev) => {
      if (ev.buttons === 1 && paintingWorker === wid) {
        markCell();
      }
    });
  });
}

function renderFlowAndBackpressureDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const activeStages = FLOW_STAGES_ORDER.filter((stInfo) =>
    view.stations.some((s) => s.kind === stInfo.kind)
  );

  body.innerHTML = `
    <div class="flow-grid" style="grid-template-columns:repeat(${Math.min(4, Math.max(1, activeStages.length))}, minmax(165px, 1fr));">
      ${activeStages
        .map((stInfo, stageIdx) => {
          const machines = view.stations.filter((s) => s.kind === stInfo.kind);
          const wip = view.orders.filter(
            (o) => !o.completed && o.current_stage_index === stageIdx
          ).length;
          return `<div class="rw-panel-block">
            <h4>${stInfo.title}</h4>
            <div class="muted" style="margin-bottom:6px;">
              在制委托: <strong>${wip}</strong> · 活跃设备: <strong>${machines.filter((m) => m.availability === "active" && !m.faulted).length}/${machines.length}</strong>
            </div>
            ${machines
              .map((m) => {
                const badge = m.faulted
                  ? `<span class="rw-chip rw-chip-danger">故障</span>`
                  : m.availability !== "active"
                    ? `<span class="rw-chip">${esc(m.availability_zh)}</span>`
                    : m.slot_kind === "output_ready"
                      ? `<span class="rw-chip rw-chip-warn">满槽 [1/1]</span>`
                      : m.cleanliness_kind !== "clean"
                        ? `<span class="rw-chip rw-chip-warn">${esc(m.cleanliness_zh)}</span>`
                        : m.slot_kind !== "empty"
                          ? `<span class="rw-chip rw-chip-ok">${esc(m.slot_zh)}</span>`
                          : `<span class="rw-chip">空闲 [0/1]</span>`;
                return `<div style="display:flex;justify-content:space-between;align-items:center;padding:3px 0;border-top:1px solid #262f38;cursor:pointer;" data-jump-st="${esc(m.id)}">
                  <span>${esc(m.name_zh)} <small class="muted mono">${(m.work_speed_permille / 1000).toFixed(2)}×</small></span>
                  ${badge}
                </div>`;
              })
              .join("")}
          </div>`;
        })
        .join("")}
    </div>
    <div style="margin-top:8px;" class="muted">
      当前活跃原子预占令牌：<strong class="mono">${view.reservations.length}</strong> 条 · 阻塞原因：<strong class="mono">${view.waiting_reasons.length}</strong> 项（按 Alt 可切换地图连线与洁净叠加层）。
    </div>
  `;

  body.querySelectorAll<HTMLElement>("[data-jump-st]").forEach((row) => {
    row.addEventListener("click", () => {
      ctx.onSelect({ kind: "station", id: row.dataset.jumpSt! });
    });
  });
}

function renderOpsDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { snapshots, lastComparison } = ctx;

  body.innerHTML = `
    <div class="drawer-columns">
      <div class="rw-panel-block">
        <h4>快照保存、恢复与 JSON 事务式导入导出</h4>
        <div class="action-row">
          <input id="drw-snap-label" class="rw-input" type="text" placeholder="快照标签(可选)" style="width:150px;" />
          <button id="drw-btn-save-snap" class="rw-btn rw-btn-primary" type="button">保存当前快照</button>
          <button id="drw-btn-export-snap" class="rw-btn" type="button">导出快照 JSON</button>
          <button id="drw-btn-export-log" class="rw-btn" type="button">导出命令日志 JSON</button>
        </div>

        <div style="margin-top:8px;">
          ${
            snapshots.length === 0
              ? `<p class="muted" style="margin:4px 0;">尚无已保存快照。保存快照后可随时还原或进行双分支反事实对比。</p>`
              : `<table class="data-table">
                  <thead><tr><th>快照</th><th>模拟时间</th><th>操作</th></tr></thead>
                  <tbody>
                    ${snapshots
                      .map(
                        (s) => `<tr>
                          <td><strong>${esc(s.label)}</strong><br/><small class="muted mono">${esc(s.state_hash.slice(0, 22))}...</small></td>
                          <td class="mono">${formatSimTime(s.now_ms)}</td>
                          <td>
                            <button class="rw-btn drw-restore-snap" data-snap="${esc(s.id)}" type="button">还原</button>
                          </td>
                        </tr>`
                      )
                      .join("")}
                  </tbody>
                </table>`
          }
        </div>

        <div style="margin-top:8px;">
          <textarea id="drw-json-io" class="rw-textarea" rows="3" style="width:100%;" placeholder="在此粘贴快照 JSON 进行事务式导入（校验失败不破坏当前世界），或粘贴 AI CommandLogFile JSON 回放智能体决策轨迹"></textarea>
          <div class="action-row" style="flex-wrap:wrap;gap:6px;">
            <button id="drw-btn-import-snap" class="rw-btn rw-btn-warn" type="button">导入并还原快照 JSON</button>
            <button id="drw-btn-demo-ai-replay" class="rw-btn rw-btn-primary" type="button">观战 AI Demo 回放</button>
            <button id="drw-btn-import-ai-replay" class="rw-btn" type="button">回放上方 CommandLog JSON</button>
          </div>
        </div>
      </div>

      <div class="rw-panel-block">
        <h4>反事实双分支对比（同起点 · 同绝对终点）</h4>
        ${
          snapshots.length === 0
            ? `<p class="muted">请先在左侧点击「保存当前快照」，再从同一时间起点对比两套调度方案。</p>`
            : `<div class="rw-choice-list">
                <div class="rw-seg-group" id="drw-cmp-snap" aria-label="起点快照">
                  ${snapshots.map((s, idx) => `<button type="button" class="rw-seg-btn ${idx === 0 ? "active" : ""}" data-cmp-snap="${esc(s.id)}">${esc(s.label)}</button>`).join("")}
                </div>
                <div class="rw-seg-group" id="drw-cmp-a" aria-label="分支 A">
                  <button type="button" class="rw-seg-btn active" data-cmp-a="keep">分支A：保持当前配置</button>
                  <button type="button" class="rw-seg-btn" data-cmp-a="enable_ana1">分支A：仅启用分析仪 ana-1</button>
                  <button type="button" class="rw-seg-btn" data-cmp-a="restock_2">分支A：补料 prep_kit +2</button>
                </div>
                <div class="rw-seg-group" id="drw-cmp-b" aria-label="分支 B">
                  <button type="button" class="rw-seg-btn active" data-cmp-b="enable_both_ana">分支B：同时启用 ana-1 与 ana-2</button>
                  <button type="button" class="rw-seg-btn" data-cmp-b="enable_standby_ana2">分支B：启用备用分析仪 ana-2</button>
                  <button type="button" class="rw-seg-btn" data-cmp-b="restock_4">分支B：补料 prep_kit +4</button>
                </div>
              </div>
              <div class="action-row" style="margin-bottom:8px;">
                <input id="drw-cmp-horizon" class="rw-input mono" type="number" min="60000" step="60000" value="3600000" style="width:100px;" title="推进时长(ms)" />
                <button id="drw-btn-run-cmp" class="rw-btn rw-btn-primary" type="button">执行分支比较</button>
              </div>
              ${
                lastComparison
                  ? `<div class="reason-box" style="background:#132433;border-color:#2c5677;color:#dbeafe;">
                      起点 Hash: <span class="mono">${esc(lastComparison.origin_snapshot_hash.slice(0, 22))}...</span> | 终点: <span class="mono">${formatSimTime(lastComparison.until_ms)}</span><br/>
                      <strong>${esc(lastComparison.branch_a.branch_name)}</strong>: 完成 ${lastComparison.branch_a.completed_orders}/${lastComparison.branch_a.total_orders} (在制 ${lastComparison.branch_a.in_progress_orders}, 阻塞 ${lastComparison.branch_a.blocked_orders}), 均耗 ${lastComparison.branch_a.avg_completed_order_duration_ms ?? "-"} ms, hash <span class="mono">${esc(lastComparison.branch_a.final_state_hash.slice(0, 18))}...</span><br/>
                      <strong>${esc(lastComparison.branch_b.branch_name)}</strong>: 完成 ${lastComparison.branch_b.completed_orders}/${lastComparison.branch_b.total_orders} (在制 ${lastComparison.branch_b.in_progress_orders}, 阻塞 ${lastComparison.branch_b.blocked_orders}), 均耗 ${lastComparison.branch_b.avg_completed_order_duration_ms ?? "-"} ms, hash <span class="mono">${esc(lastComparison.branch_b.final_state_hash.slice(0, 18))}...</span>
                    </div>`
                  : `<p class="muted">选择起点快照并设定推进时长 (ms) 后点击「执行分支比较」。</p>`
              }`
        }
      </div>
    </div>
  `;

  body.querySelector("#drw-btn-save-snap")?.addEventListener("click", () => {
    const label = (body.querySelector("#drw-snap-label") as HTMLInputElement).value;
    ctx.onSaveSnapshot(label);
  });

  body.querySelectorAll<HTMLElement>(".drw-restore-snap").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onRestoreSnapshotEntry(btn.dataset.snap!);
    });
  });

  body.querySelector("#drw-btn-export-snap")?.addEventListener("click", () => {
    const ta = body.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ta.value = ctx.onExportSnapshotJson();
  });

  body.querySelector("#drw-btn-export-log")?.addEventListener("click", () => {
    const ta = body.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ta.value = ctx.onExportCommandLogJson();
  });

  body.querySelector("#drw-btn-import-snap")?.addEventListener("click", () => {
    const ta = body.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ctx.onImportSnapshotJson(ta.value);
  });

  body.querySelector("#drw-btn-demo-ai-replay")?.addEventListener("click", () => {
    ctx.onStartAgentDemoReplay?.();
  });

  body.querySelector("#drw-btn-import-ai-replay")?.addEventListener("click", () => {
    const ta = body.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ctx.onImportAgentReplayJson?.(ta.value);
  });

  body.querySelectorAll<HTMLButtonElement>("[data-cmp-snap]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-cmp-snap]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-cmp-a]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-cmp-a]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelectorAll<HTMLButtonElement>("[data-cmp-b]").forEach((btn) => {
    btn.addEventListener("click", () => {
      body.querySelectorAll<HTMLButtonElement>("[data-cmp-b]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  body.querySelector("#drw-btn-run-cmp")?.addEventListener("click", () => {
    const snapBtn = body.querySelector<HTMLButtonElement>("[data-cmp-snap].active") ?? body.querySelector<HTMLButtonElement>("[data-cmp-snap]");
    const aBtn = body.querySelector<HTMLButtonElement>("[data-cmp-a].active") ?? body.querySelector<HTMLButtonElement>("[data-cmp-a]");
    const bBtn = body.querySelector<HTMLButtonElement>("[data-cmp-b].active") ?? body.querySelector<HTMLButtonElement>("[data-cmp-b]");
    const snapId = snapBtn?.dataset.cmpSnap ?? snapshots[0]?.id ?? "";
    const presetA = aBtn?.dataset.cmpA ?? "keep";
    const presetB = bBtn?.dataset.cmpB ?? "enable_both_ana";
    const delta = Math.max(
      1000,
      Number((body.querySelector("#drw-cmp-horizon") as HTMLInputElement).value) || 3_600_000
    );
    ctx.onRunCompare(snapId, delta, presetA, presetB);
  });
}

function renderLogDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const recent = [...view.recent_events].reverse().slice(0, 80);

  body.innerHTML = `
    <div class="rw-panel-block">
      <h4>确定性离散事件与操作审计记录 (总计 ${view.summary.events_processed_total} · 最近显示 ${recent.length})</h4>
      ${
        recent.length === 0
          ? `<div class="muted">当前时间点尚未发生离散事件。</div>`
          : `<table class="data-table">
              <thead><tr><th style="width:96px;">模拟时刻</th><th style="width:150px;">事件类别</th><th>详细内容</th></tr></thead>
              <tbody>
                ${recent
                  .map(
                    (ev) => `<tr>
                      <td class="mono">${formatSimTime(ev.time_ms)}</td>
                      <td><strong>${esc(ev.label_zh)}</strong></td>
                      <td>${esc(ev.detail_zh)}</td>
                    </tr>`
                  )
                  .join("")}
              </tbody>
            </table>`
      }
    </div>
  `;
}
