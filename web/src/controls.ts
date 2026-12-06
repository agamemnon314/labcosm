import { svgIcon } from "./icons.js";
import {
  formatSimTime,
  type BranchComparisonReport,
  type OrderPriority,
  type SavedSnapshotEntry,
  type SelectedEntity,
  type SimCommand,
  type WorkCategory,
  type WorldView
} from "./world-client.js";

export type DrawerKind = "orders" | "workers" | "flow" | "ops" | "log" | null;

export interface DrawerContext {
  view: WorldView;
  recipeIds: Array<{ id: string; name_zh: string }>;
  snapshots: SavedSnapshotEntry[];
  lastComparison: BranchComparisonReport | null;
  onCloseDrawer: () => void;
  onSelect: (sel: SelectedEntity) => void;
  onCommand: (cmd: SimCommand) => void;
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
}

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function drawerTitle(kind: Exclude<DrawerKind, null>): string {
  switch (kind) {
    case "workers":
      return "工作优先级矩阵 (Work 1-4) 与耗材台账";
    case "orders":
      return "实验委托列表 (Bills) 与等待条件";
    case "flow":
      return "产线流向与背压透视 (Flow)";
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

  const headerHtml = `
    <div class="rw-win-titlebar">
      <span>${esc(drawerTitle(activeDrawer))}</span>
      <div class="rw-win-title-right">
        <span class="rw-chip mono">${formatSimTime(ctx.view.now_ms)}</span>
        <button id="drw-btn-close" class="rw-close-btn" type="button" title="关闭窗口 (Esc)">×</button>
      </div>
    </div>
    <div id="drw-scroll-body" class="rw-drawer-scroll"></div>
  `;
  panel.innerHTML = headerHtml;
  panel.querySelector("#drw-btn-close")?.addEventListener("click", () => ctx.onCloseDrawer());

  const body = panel.querySelector("#drw-scroll-body") as HTMLElement;
  if (activeDrawer === "orders") {
    renderOrdersDrawer(body, ctx);
  } else if (activeDrawer === "workers") {
    renderWorkersAndMaterialsDrawer(body, ctx);
  } else if (activeDrawer === "flow") {
    renderFlowAndBackpressureDrawer(body, ctx);
  } else if (activeDrawer === "ops") {
    renderOpsDrawer(body, ctx);
  } else {
    renderLogDrawer(body, ctx);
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
                    <select class="rw-select drw-order-prio" data-order-id="${esc(o.id)}" ${o.completed ? "disabled" : ""}>
                      <option value="urgent" ${o.priority === "urgent" ? "selected" : ""}>紧急</option>
                      <option value="high" ${o.priority === "high" ? "selected" : ""}>高</option>
                      <option value="normal" ${o.priority === "normal" ? "selected" : ""}>普通</option>
                      <option value="low" ${o.priority === "low" ? "selected" : ""}>低</option>
                    </select>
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
            新增委托会同步接收一份新原始样品入库并绑定工单，<strong>不会自动补充准备试剂盒</strong>。
          </p>
          <div class="action-row">
            <input id="drw-new-order-code" class="rw-input" type="text" placeholder="订单号(可选)" style="width:110px;" />
            <select id="drw-new-order-recipe" class="rw-select">
              ${recipeIds.map((r) => `<option value="${esc(r.id)}">${esc(r.name_zh)} (${esc(r.id)})</option>`).join("")}
            </select>
            <select id="drw-new-order-prio" class="rw-select">
              <option value="normal">普通</option>
              <option value="high">高</option>
              <option value="urgent">紧急</option>
              <option value="low">低</option>
            </select>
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
      if ((ev.target as HTMLElement).tagName === "SELECT") return;
      ctx.onSelect({ kind: "order", id: row.dataset.pickOrder! });
    });
  });

  body.querySelectorAll<HTMLSelectElement>(".drw-order-prio").forEach((sel) => {
    sel.addEventListener("change", () => {
      ctx.onCommand({
        kind: "set_order_priority",
        order_id: sel.dataset.orderId!,
        priority: sel.value as OrderPriority
      });
    });
  });

  body.querySelector("#drw-btn-add-order")?.addEventListener("click", () => {
    const code = (body.querySelector("#drw-new-order-code") as HTMLInputElement).value.trim();
    const recipe_id = (body.querySelector("#drw-new-order-recipe") as HTMLSelectElement).value;
    const priority = (body.querySelector("#drw-new-order-prio") as HTMLSelectElement).value as OrderPriority;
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
  const cats: Array<{ k: WorkCategory; l: string }> = [
    { k: "prep", l: "制备" },
    { k: "chromatography", l: "层析" },
    { k: "analytics", l: "分析" },
    { k: "archive", l: "归档" },
    { k: "cleaning", l: "清洁" }
  ];

  // RimWorld manual priority controls:
  // Left-click: 1 -> 2 -> 3 -> 4 -> 0 (blank) -> 1 (or 0 -> 4? RimWorld starts 0->4 on right, 0->1 on left)
  const nextRankLeft = (cur: number): number => (cur === 0 ? 1 : cur >= 4 ? 0 : cur + 1);
  // Right-click: 0 -> 4 -> 3 -> 2 -> 1 -> 0
  const nextRankRight = (cur: number): number => (cur === 0 ? 4 : cur <= 1 ? 0 : cur - 1);

  body.innerHTML = `
    <div class="drawer-columns">
      <div class="rw-panel-block">
        <h4>RimWorld 手动工作优先级 (左键 1→2→3→4→空 · 右键 反向循环)</h4>
        <table class="data-table">
          <thead>
            <tr>
              <th>研究员</th>
              <th>状态</th>
              <th>当前 Toil</th>
              ${cats.map((c) => `<th style="text-align:center;">${c.l}</th>`).join("")}
            </tr>
          </thead>
          <tbody>
            ${view.workers
              .map(
                (w) => `<tr>
                  <td><a href="#" data-pick-worker="${esc(w.id)}" style="color:#93c5fd;font-weight:700;text-decoration:none;">${esc(w.name_zh)}</a></td>
                  <td>
                    <button class="rw-btn ${w.active ? "rw-btn-warn" : "rw-btn-primary"} drw-worker-toggle" data-worker="${esc(w.id)}" data-active="${w.active ? "false" : "true"}" type="button">
                      ${w.active ? "停领" : "恢复"}
                    </button>
                  </td>
                  <td>${esc(w.step_zh ?? "空闲待命")}</td>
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
          <select id="drw-restock-mat" class="rw-select">
            ${view.materials.map((m) => `<option value="${esc(m.material_id)}">${esc(m.name_zh)} (${esc(m.material_id)})</option>`).join("")}
          </select>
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

  body.querySelector("#drw-btn-restock")?.addEventListener("click", () => {
    const material_id = (body.querySelector("#drw-restock-mat") as HTMLSelectElement).value;
    const qty = Math.max(
      1,
      Math.floor(Number((body.querySelector("#drw-restock-qty") as HTMLInputElement).value) || 1)
    );
    ctx.onCommand({ kind: "restock_material", material_id, quantity: qty });
  });
}

function renderFlowAndBackpressureDrawer(body: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const stages: Array<{ kind: string; title: string; stageIdx: number }> = [
    { kind: "prep", title: "1. 样品制备 (Prep)", stageIdx: 0 },
    { kind: "chromatography", title: "2. 层析纯化 (Chrom)", stageIdx: 1 },
    { kind: "analytics", title: "3. 分析检测 (Analytics)", stageIdx: 2 },
    { kind: "archive", title: "4. 归档入库 (Archive)", stageIdx: 3 }
  ];

  body.innerHTML = `
    <div class="flow-grid">
      ${stages
        .map((stInfo) => {
          const machines = view.stations.filter((s) => s.kind === stInfo.kind);
          const wip = view.orders.filter(
            (o) => !o.completed && o.current_stage_index === stInfo.stageIdx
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
                  <span>${esc(m.name_zh)}</span>
                  ${badge}
                </div>`;
              })
              .join("")}
          </div>`;
        })
        .join("")}
    </div>
    <div style="margin-top:8px;" class="muted">
      当前活跃原子预占令牌：<strong class="mono">${view.reservations.length}</strong> 条 · 阻塞原因：<strong class="mono">${view.waiting_reasons.length}</strong> 项（如实列示并发多瓶颈，按 Alt 可切换地图连线透视）。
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
          <textarea id="drw-json-io" class="rw-textarea" rows="3" style="width:100%;" placeholder="在此粘贴快照 JSON 进行事务式导入（校验失败不破坏当前世界），或点击上方按钮导出 JSON 到此处"></textarea>
          <div class="action-row">
            <button id="drw-btn-import-snap" class="rw-btn rw-btn-warn" type="button">导入并还原快照 JSON</button>
          </div>
        </div>
      </div>

      <div class="rw-panel-block">
        <h4>反事实双分支对比（同起点 · 同绝对终点）</h4>
        ${
          snapshots.length === 0
            ? `<p class="muted">请先在左侧点击「保存当前快照」，再从同一时间起点对比两套调度方案。</p>`
            : `<div class="action-row" style="margin-bottom:8px;">
                <select id="drw-cmp-snap" class="rw-select">
                  ${snapshots.map((s) => `<option value="${esc(s.id)}">${esc(s.label)}</option>`).join("")}
                </select>
                <select id="drw-cmp-a" class="rw-select">
                  <option value="keep">分支 A：保持当前配置</option>
                  <option value="enable_ana1">分支 A：仅启用分析仪 ana-1</option>
                  <option value="restock_2">分支 A：补料 prep_kit +2</option>
                </select>
                <select id="drw-cmp-b" class="rw-select">
                  <option value="enable_both_ana">分支 B：同时启用 ana-1 与 ana-2</option>
                  <option value="enable_standby_ana2">分支 B：启用备用分析仪 ana-2</option>
                  <option value="restock_4">分支 B：补料 prep_kit +4</option>
                </select>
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

  body.querySelector("#drw-btn-run-cmp")?.addEventListener("click", () => {
    const snapId = (body.querySelector("#drw-cmp-snap") as HTMLSelectElement).value;
    const presetA = (body.querySelector("#drw-cmp-a") as HTMLSelectElement).value;
    const presetB = (body.querySelector("#drw-cmp-b") as HTMLSelectElement).value;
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
