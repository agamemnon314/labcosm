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

export type DrawerKind = "orders" | "workers" | "flow" | "ops" | null;

export interface DrawerContext {
  view: WorldView;
  recipeIds: Array<{ id: string; name_zh: string }>;
  snapshots: SavedSnapshotEntry[];
  lastComparison: BranchComparisonReport | null;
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

export function renderDrawer(
  panel: HTMLElement,
  activeDrawer: DrawerKind,
  ctx: DrawerContext
): void {
  if (!activeDrawer) {
    panel.classList.add("hidden");
    return;
  }
  panel.classList.remove("hidden");

  if (activeDrawer === "orders") {
    renderOrdersDrawer(panel, ctx);
  } else if (activeDrawer === "workers") {
    renderWorkersAndMaterialsDrawer(panel, ctx);
  } else if (activeDrawer === "flow") {
    renderFlowAndBackpressureDrawer(panel, ctx);
  } else {
    renderOpsDrawer(panel, ctx);
  }
}

function renderOrdersDrawer(panel: HTMLElement, ctx: DrawerContext): void {
  const { view, recipeIds } = ctx;
  panel.innerHTML = `
    <div class="drawer-columns">
      <div class="card" style="margin-bottom:0;">
        <h4>实验委托列表 (Bills · ${view.summary.completed_orders}/${view.summary.total_orders} 完成，阻塞 ${view.summary.blocked_orders})</h4>
        <table class="data-table">
          <thead>
            <tr><th>工单</th><th>样品</th><th>阶段</th><th>优先级</th><th>状态</th></tr>
          </thead>
          <tbody>
            ${view.orders
              .map(
                (o) => `<tr data-pick-order="${esc(o.id)}" style="cursor:pointer;">
                  <td><strong>${esc(o.order_code)}</strong><br/><small class="muted">${esc(o.id)}</small></td>
                  <td>${esc(o.sample_id)}</td>
                  <td>${o.completed ? "归档完成" : `第 ${o.current_stage_index + 1}/${o.total_stages} 步 · ${esc(o.current_stage_zh)}`}</td>
                  <td>
                    <select class="drw-order-prio" data-order-id="${esc(o.id)}" ${o.completed ? "disabled" : ""}>
                      <option value="urgent" ${o.priority === "urgent" ? "selected" : ""}>紧急</option>
                      <option value="high" ${o.priority === "high" ? "selected" : ""}>高</option>
                      <option value="normal" ${o.priority === "normal" ? "selected" : ""}>普通</option>
                      <option value="low" ${o.priority === "low" ? "selected" : ""}>低</option>
                    </select>
                  </td>
                  <td>${
                    o.completed
                      ? `<span class="badge badge-wasm">已完成 ${formatSimTime(o.completed_at_ms ?? 0)}</span>`
                      : o.blocked
                        ? `<span class="badge badge-warn">阻塞中 (${o.waiting_reasons.length})</span>`
                        : `<span class="badge">推进中</span>`
                  }</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>

      <div>
        <div class="card">
          <h4>新增实验订单</h4>
          <p class="muted" style="margin:0 0 6px 0;">
            注：新增实验订单同时模拟接收一份新原始样品入库并绑定委托，<strong>不会自动补充准备耗材</strong>。
          </p>
          <div class="action-row">
            <input id="drw-new-order-code" type="text" placeholder="订单号(可选)" style="width:110px;" />
            <select id="drw-new-order-recipe">
              ${recipeIds.map((r) => `<option value="${esc(r.id)}">${esc(r.name_zh)} (${esc(r.id)})</option>`).join("")}
            </select>
            <select id="drw-new-order-prio">
              <option value="normal">普通</option>
              <option value="high">高</option>
              <option value="urgent">紧急</option>
              <option value="low">低</option>
            </select>
            <button id="drw-btn-add-order" class="btn btn-primary btn-small" type="button">创建并收样</button>
          </div>
        </div>

        <div class="card" style="margin-bottom:0;">
          <h4>当前全部阻塞条件 (${view.waiting_reasons.length})</h4>
          ${
            view.waiting_reasons.length === 0
              ? `<p class="muted" style="margin:0;">当前无阻塞条件。</p>`
              : view.waiting_reasons
                  .slice(0, 8)
                  .map(
                    (w) => `<div class="reason-box">
                      <strong>${esc(w.subject_id)} · ${esc(w.label_zh)}</strong> (${esc(w.resource_id)})<br/>
                      ${esc(w.detail_zh)}
                    </div>`
                  )
                  .join("")
          }
        </div>
      </div>
    </div>
  `;

  panel.querySelectorAll<HTMLElement>("[data-pick-order]").forEach((row) => {
    row.addEventListener("click", (ev) => {
      if ((ev.target as HTMLElement).tagName === "SELECT") return;
      ctx.onSelect({ kind: "order", id: row.dataset.pickOrder! });
    });
  });

  panel.querySelectorAll<HTMLSelectElement>(".drw-order-prio").forEach((sel) => {
    sel.addEventListener("change", () => {
      ctx.onCommand({
        kind: "set_order_priority",
        order_id: sel.dataset.orderId!,
        priority: sel.value as OrderPriority
      });
    });
  });

  panel.querySelector("#drw-btn-add-order")?.addEventListener("click", () => {
    const code = (panel.querySelector("#drw-new-order-code") as HTMLInputElement).value.trim();
    const recipe_id = (panel.querySelector("#drw-new-order-recipe") as HTMLSelectElement).value;
    const priority = (panel.querySelector("#drw-new-order-prio") as HTMLSelectElement).value as OrderPriority;
    ctx.onCommand({
      kind: "add_order",
      order_code: code || undefined,
      recipe_id,
      priority
    });
  });
}

function renderWorkersAndMaterialsDrawer(panel: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const cats: Array<{ k: WorkCategory; l: string }> = [
    { k: "prep", l: "制备" },
    { k: "chromatography", l: "层析" },
    { k: "analytics", l: "分析" },
    { k: "archive", l: "归档" },
    { k: "cleaning", l: "清洁" }
  ];

  // RimWorld click cycle: 1 -> 2 -> 3 -> 4 -> 0 (disabled) -> 1
  const nextRank = (cur: number): number => (cur === 0 ? 1 : cur >= 4 ? 0 : cur + 1);

  panel.innerHTML = `
    <div class="drawer-columns">
      <div class="card" style="margin-bottom:0;">
        <h4>RimWorld 工作分配矩阵 (点击数字格循环切换 1→2→3→4→禁)</h4>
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
                  <td><a href="#" data-pick-worker="${esc(w.id)}" style="color:#7dd3fc;font-weight:700;">${esc(w.name_zh)}</a></td>
                  <td>
                    <button class="btn btn-small ${w.active ? "btn-warn" : "btn-primary"} drw-worker-toggle" data-worker="${esc(w.id)}" data-active="${w.active ? "false" : "true"}" type="button">
                      ${w.active ? "停领" : "恢复"}
                    </button>
                  </td>
                  <td>${esc(w.step_zh ?? "空闲")}</td>
                  ${cats
                    .map((c) => {
                      const cur = w.preferences[c.k] ?? 0;
                      return `<td style="text-align:center;">
                        <button type="button" class="work-prio-btn work-prio-${cur}" data-worker="${esc(w.id)}" data-cat="${c.k}" data-cur="${cur}" title="点击切换优先级">
                          ${cur === 0 ? "—" : cur}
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

      <div class="card" style="margin-bottom:0;">
        <h4>物料守恒账本与补料 (累计收货 = 货架总计 + 已发未耗 + 已消耗 + 报废)</h4>
        <table class="data-table">
          <thead>
            <tr><th>物料</th><th>收货</th><th>货架(可约/已约)</th><th>已发</th><th>已耗</th><th>报废</th></tr>
          </thead>
          <tbody>
            ${view.materials
              .map(
                (m) => `<tr>
                  <td>${esc(m.name_zh)}<br/><small class="muted">${esc(m.material_id)}</small></td>
                  <td>${m.total_received}</td>
                  <td>${m.shelf_available_total} (${m.shelf_reservable}/${m.shelf_reserved})</td>
                  <td>${m.issued_unconsumed}</td>
                  <td>${m.consumed}</td>
                  <td>${m.scrapped}</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
        <div class="action-row" style="margin-top:10px;">
          <select id="drw-restock-mat">
            ${view.materials.map((m) => `<option value="${esc(m.material_id)}">${esc(m.name_zh)} (${esc(m.material_id)})</option>`).join("")}
          </select>
          <input id="drw-restock-qty" type="number" min="1" step="1" value="2" style="width:70px;" />
          <button id="drw-btn-restock" class="btn btn-primary btn-small" type="button">立即补料</button>
        </div>
      </div>
    </div>
  `;

  panel.querySelectorAll<HTMLElement>("[data-pick-worker]").forEach((el) => {
    el.addEventListener("click", (ev) => {
      ev.preventDefault();
      ctx.onSelect({ kind: "worker", id: el.dataset.pickWorker! });
    });
  });

  panel.querySelectorAll<HTMLElement>(".drw-worker-toggle").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onCommand({
        kind: "set_worker_active",
        worker_id: btn.dataset.worker!,
        active: btn.dataset.active === "true"
      });
    });
  });

  panel.querySelectorAll<HTMLButtonElement>(".work-prio-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cur = Number(btn.dataset.cur ?? "0");
      ctx.onCommand({
        kind: "set_worker_preference",
        worker_id: btn.dataset.worker!,
        category: btn.dataset.cat as WorkCategory,
        rank: nextRank(cur)
      });
    });
  });

  panel.querySelector("#drw-btn-restock")?.addEventListener("click", () => {
    const material_id = (panel.querySelector("#drw-restock-mat") as HTMLSelectElement).value;
    const qty = Math.max(
      1,
      Math.floor(Number((panel.querySelector("#drw-restock-qty") as HTMLInputElement).value) || 1)
    );
    ctx.onCommand({ kind: "restock_material", material_id, quantity: qty });
  });
}

function renderFlowAndBackpressureDrawer(panel: HTMLElement, ctx: DrawerContext): void {
  const { view } = ctx;
  const stages: Array<{ kind: string; title: string; stageIdx: number }> = [
    { kind: "prep", title: "1. 样品制备 (Prep)", stageIdx: 0 },
    { kind: "chromatography", title: "2. 层析纯化 (Chrom)", stageIdx: 1 },
    { kind: "analytics", title: "3. 分析检测 (Analytics)", stageIdx: 2 },
    { kind: "archive", title: "4. 归档入库 (Archive)", stageIdx: 3 }
  ];

  panel.innerHTML = `
    <div class="flow-grid">
      ${stages
        .map((stInfo) => {
          const machines = view.stations.filter((s) => s.kind === stInfo.kind);
          const wip = view.orders.filter(
            (o) => !o.completed && o.current_stage_index === stInfo.stageIdx
          ).length;
          return `<div class="card" style="margin-bottom:0;">
            <h4>${stInfo.title}</h4>
            <div class="muted" style="margin-bottom:6px;">
              在制订单: <strong>${wip}</strong> · 活跃设备: <strong>${machines.filter((m) => m.availability === "active" && !m.faulted).length}/${machines.length}</strong>
            </div>
            ${machines
              .map((m) => {
                const badge = m.faulted
                  ? `<span class="badge badge-danger">故障</span>`
                  : m.availability !== "active"
                    ? `<span class="badge">${esc(m.availability_zh)}</span>`
                    : m.slot_kind === "output_ready"
                      ? `<span class="badge badge-warn">满槽 [1/1]</span>`
                      : m.cleanliness_kind !== "clean"
                        ? `<span class="badge badge-warn">${esc(m.cleanliness_zh)}</span>`
                        : m.slot_kind !== "empty"
                          ? `<span class="badge badge-wasm">${esc(m.slot_zh)}</span>`
                          : `<span class="badge">空闲 [0/1]</span>`;
                return `<div style="display:flex;justify-content:space-between;align-items:center;padding:3px 0;border-top:1px solid #263849;cursor:pointer;" data-jump-st="${esc(m.id)}">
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
      当前活跃原子预占令牌：<strong>${view.reservations.length}</strong> 条 · 阻塞原因：<strong>${view.waiting_reasons.length}</strong> 项（可同时存在多处阻塞，不伪造单一全局瓶颈）。
    </div>
  `;

  panel.querySelectorAll<HTMLElement>("[data-jump-st]").forEach((row) => {
    row.addEventListener("click", () => {
      ctx.onSelect({ kind: "station", id: row.dataset.jumpSt! });
    });
  });
}

function renderOpsDrawer(panel: HTMLElement, ctx: DrawerContext): void {
  const { view, snapshots, lastComparison } = ctx;
  const recent = [...view.recent_events].reverse().slice(0, 30);

  panel.innerHTML = `
    <div class="drawer-columns">
      <div class="card" style="margin-bottom:0;">
        <h4>快照、JSON 导入导出与分支对比</h4>
        <div class="action-row">
          <input id="drw-snap-label" type="text" placeholder="快照标签(可选)" style="width:140px;" />
          <button id="drw-btn-save-snap" class="btn btn-primary btn-small" type="button">保存当前快照</button>
          <button id="drw-btn-export-snap" class="btn btn-small" type="button">导出快照 JSON</button>
          <button id="drw-btn-export-log" class="btn btn-small" type="button">导出命令日志 JSON</button>
        </div>

        <div style="margin-top:8px;">
          ${
            snapshots.length === 0
              ? `<p class="muted" style="margin:4px 0;">尚无已保存快照。保存快照后可随时还原或进行双分支对比。</p>`
              : `<table class="data-table">
                  <thead><tr><th>快照</th><th>时间</th><th>操作</th></tr></thead>
                  <tbody>
                    ${snapshots
                      .map(
                        (s) => `<tr>
                          <td>${esc(s.label)}<br/><small class="muted">${esc(s.state_hash.slice(0, 22))}...</small></td>
                          <td>${formatSimTime(s.now_ms)}</td>
                          <td>
                            <button class="btn btn-small drw-restore-snap" data-snap="${esc(s.id)}" type="button">还原</button>
                          </td>
                        </tr>`
                      )
                      .join("")}
                  </tbody>
                </table>`
          }
        </div>

        <div style="margin-top:8px;">
          <textarea id="drw-json-io" rows="3" style="width:100%;" placeholder="在此粘贴快照 JSON 进行事务式导入（校验失败不破坏当前世界），或点击上方按钮导出 JSON 到此处"></textarea>
          <div class="action-row">
            <button id="drw-btn-import-snap" class="btn btn-warn btn-small" type="button">导入并还原快照 JSON</button>
          </div>
        </div>

        ${
          snapshots.length > 0
            ? `<div style="margin-top:10px;border-top:1px solid #283b4e;padding-top:8px;">
                <strong>反事实双分支比较（同起点 · 同绝对终点）</strong>
                <div class="action-row">
                  <select id="drw-cmp-snap">
                    ${snapshots.map((s) => `<option value="${esc(s.id)}">${esc(s.label)}</option>`).join("")}
                  </select>
                  <select id="drw-cmp-a">
                    <option value="keep">分支 A：保持当前配置</option>
                    <option value="enable_ana1">分支 A：仅启用分析仪 ana-1</option>
                    <option value="restock_2">分支 A：补料 prep_kit +2</option>
                  </select>
                  <select id="drw-cmp-b">
                    <option value="enable_both_ana">分支 B：同时启用 ana-1 与 ana-2</option>
                    <option value="enable_standby_ana2">分支 B：启用备用分析仪 ana-2</option>
                    <option value="restock_4">分支 B：补料 prep_kit +4</option>
                  </select>
                  <input id="drw-cmp-horizon" type="number" min="60000" step="60000" value="3600000" style="width:100px;" title="推进时长(ms)" />
                  <button id="drw-btn-run-cmp" class="btn btn-primary btn-small" type="button">执行分支比较</button>
                </div>
                ${
                  lastComparison
                    ? `<div class="reason-box" style="background:#132838;border-color:#2b597b;color:#d6eeff;">
                        起点 Hash: <code>${esc(lastComparison.origin_snapshot_hash.slice(0, 22))}...</code> | 终点: ${formatSimTime(lastComparison.until_ms)}<br/>
                        <strong>${esc(lastComparison.branch_a.branch_name)}</strong>: 完成 ${lastComparison.branch_a.completed_orders}/${lastComparison.branch_a.total_orders} (在制 ${lastComparison.branch_a.in_progress_orders}, 阻塞 ${lastComparison.branch_a.blocked_orders}), 均耗 ${lastComparison.branch_a.avg_completed_order_duration_ms ?? "-"} ms, hash <code>${esc(lastComparison.branch_a.final_state_hash.slice(0, 18))}...</code><br/>
                        <strong>${esc(lastComparison.branch_b.branch_name)}</strong>: 完成 ${lastComparison.branch_b.completed_orders}/${lastComparison.branch_b.total_orders} (在制 ${lastComparison.branch_b.in_progress_orders}, 阻塞 ${lastComparison.branch_b.blocked_orders}), 均耗 ${lastComparison.branch_b.avg_completed_order_duration_ms ?? "-"} ms, hash <code>${esc(lastComparison.branch_b.final_state_hash.slice(0, 18))}...</code>
                      </div>`
                    : ""
                }
              </div>`
            : ""
        }
      </div>

      <div class="card" style="margin-bottom:0;">
        <h4>最近世界与操作事件 (${view.recent_events.length})</h4>
        <table class="data-table">
          <thead><tr><th>时间</th><th>事件</th><th>详情</th></tr></thead>
          <tbody>
            ${recent
              .map(
                (ev) => `<tr>
                  <td>${formatSimTime(ev.time_ms)}</td>
                  <td>${esc(ev.label_zh)}</td>
                  <td>${esc(ev.detail_zh)}</td>
                </tr>`
              )
              .join("")}
          </tbody>
        </table>
      </div>
    </div>
  `;

  panel.querySelector("#drw-btn-save-snap")?.addEventListener("click", () => {
    const label = (panel.querySelector("#drw-snap-label") as HTMLInputElement).value;
    ctx.onSaveSnapshot(label);
  });

  panel.querySelectorAll<HTMLElement>(".drw-restore-snap").forEach((btn) => {
    btn.addEventListener("click", () => {
      ctx.onRestoreSnapshotEntry(btn.dataset.snap!);
    });
  });

  panel.querySelector("#drw-btn-export-snap")?.addEventListener("click", () => {
    const ta = panel.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ta.value = ctx.onExportSnapshotJson();
  });

  panel.querySelector("#drw-btn-export-log")?.addEventListener("click", () => {
    const ta = panel.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ta.value = ctx.onExportCommandLogJson();
  });

  panel.querySelector("#drw-btn-import-snap")?.addEventListener("click", () => {
    const ta = panel.querySelector("#drw-json-io") as HTMLTextAreaElement;
    ctx.onImportSnapshotJson(ta.value);
  });

  panel.querySelector("#drw-btn-run-cmp")?.addEventListener("click", () => {
    const snapId = (panel.querySelector("#drw-cmp-snap") as HTMLSelectElement).value;
    const presetA = (panel.querySelector("#drw-cmp-a") as HTMLSelectElement).value;
    const presetB = (panel.querySelector("#drw-cmp-b") as HTMLSelectElement).value;
    const delta = Math.max(
      1000,
      Number((panel.querySelector("#drw-cmp-horizon") as HTMLInputElement).value) || 3_600_000
    );
    ctx.onRunCompare(snapId, delta, presetA, presetB);
  });
}
