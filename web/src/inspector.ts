import {
  formatSimTime,
  type OrderPriority,
  type SimCommand,
  type WorkCategory,
  type WorldView,
  type SelectedEntity
} from "./world-client.js";

const WORK_CATEGORIES: Array<{ key: WorkCategory; label: string }> = [
  { key: "prep", label: "样品制备" },
  { key: "chromatography", label: "层析纯化" },
  { key: "analytics", label: "分析检测" },
  { key: "archive", label: "归档入库" },
  { key: "cleaning", label: "设备清洁" }
];

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export function renderInspector(
  container: HTMLElement,
  badgeEl: HTMLElement,
  view: WorldView,
  selected: SelectedEntity | null,
  onSelect: (sel: SelectedEntity) => void,
  onCommand: (cmd: SimCommand) => void
): void {
  if (!selected) {
    badgeEl.textContent = "未选中";
    badgeEl.className = "badge";
    container.innerHTML = `<p class="muted">请在左侧地图点击任意样品圆标、人员、设备或清洁工具，或在下方抽屉选择实验订单。</p>
      <div class="card">
        <h4>当前世界总览</h4>
        <div class="kv-grid">
          <span class="k">场景</span><span>${esc(view.scenario_name_zh)}</span>
          <span class="k">总订单</span><span>${view.summary.total_orders}（已完成 ${view.summary.completed_orders}，在制 ${view.summary.in_progress_orders}，阻塞 ${view.summary.blocked_orders}）</span>
          <span class="k">实验室净稳</span><span>${view.summary.lab_settled_and_clean ? "是（全单归档且全设备已清洁）" : "否"}</span>
          <span class="k">已处理事件</span><span>${view.summary.events_processed_total}</span>
        </div>
      </div>`;
    return;
  }

  if (selected.kind === "sample") {
    const smp = view.samples.find((s) => s.id === selected.id);
    if (!smp) {
      badgeEl.textContent = "对象不存在";
      container.innerHTML = `<p class="muted">未找到样品 ${esc(selected.id)}</p>`;
      return;
    }
    const ord = view.orders.find((o) => o.id === smp.order_id);
    badgeEl.textContent = "样品";
    badgeEl.className = "badge badge-wasm";
    container.innerHTML = `
      <div class="card">
        <h3>样品 ${esc(smp.id)}</h3>
        <div class="kv-grid">
          <span class="k">所属订单</span><span>${esc(smp.order_code)} (${esc(smp.order_id)})</span>
          <span class="k">当前位置</span><span>${esc(smp.location_zh)}</span>
          <span class="k">位置类型</span><span>${esc(smp.location_kind)}</span>
          <span class="k">当前工序</span><span>第 ${smp.current_stage_index + 1} 步 · ${esc(smp.current_stage_zh)}</span>
        </div>
        <div class="action-row">
          ${ord ? `<button class="btn btn-small" data-jump-kind="order" data-jump-id="${esc(ord.id)}">查看关联订单</button>` : ""}
          ${smp.location_kind === "on_station" || smp.location_kind === "stored" || smp.location_kind === "archived"
            ? `<button class="btn btn-small" data-jump-kind="station" data-jump-id="${esc(smp.holder_id)}">查看所在设备 (${esc(smp.holder_id)})</button>`
            : `<button class="btn btn-small" data-jump-kind="worker" data-jump-id="${esc(smp.holder_id)}">查看携带人员 (${esc(smp.holder_id)})</button>`}
        </div>
      </div>
      ${ord && ord.waiting_reasons.length > 0 ? renderWaitingCards(ord.waiting_reasons) : ""}
    `;
  } else if (selected.kind === "station") {
    const st = view.stations.find((s) => s.id === selected.id);
    if (!st) {
      badgeEl.textContent = "对象不存在";
      container.innerHTML = `<p class="muted">未找到设备 ${esc(selected.id)}</p>`;
      return;
    }
    badgeEl.textContent = st.kind_zh;
    badgeEl.className = st.faulted ? "badge badge-danger" : "badge";

    const opPct =
      st.operation_total_ms && st.operation_remaining_ms !== null
        ? Math.max(0, Math.min(100, Math.round((1 - st.operation_remaining_ms / st.operation_total_ms) * 100)))
        : 0;

    container.innerHTML = `
      <div class="card">
        <h3>${esc(st.name_zh)} <small class="muted">(${esc(st.id)})</small></h3>
        <div class="kv-grid">
          <span class="k">启用状态</span><span>${esc(st.availability_zh)}</span>
          <span class="k">清洁状态</span><span>${esc(st.cleanliness_zh)}</span>
          <span class="k">槽位占用</span><span>${esc(st.slot_zh)}</span>
          <span class="k">入口坐标</span><span>(${st.entry_pos.x}, ${st.entry_pos.y})</span>
          <span class="k">样品</span><span>${st.sample_id ? esc(st.sample_id) : "无"}</span>
          <span class="k">当前预约</span><span>${st.reserved_by ? esc(st.reserved_by) : "无"}</span>
          ${st.archive_capacity !== null ? `<span class="k">归档容量</span><span>${st.archived_count} / ${st.archive_capacity}</span>` : ""}
        </div>
        ${st.sample_id ? `<div class="action-row"><button class="btn btn-small" data-jump-kind="sample" data-jump-id="${esc(st.sample_id)}">选中槽内样品 ${esc(st.sample_id)}</button></div>` : ""}
      </div>

      ${
        st.operation_id
          ? `<div class="card">
              <h4>当前工序 / 清洁进度</h4>
              <div class="kv-grid">
                <span class="k">作业编号</span><span>${esc(st.operation_id)}</span>
                <span class="k">剩余时间</span><span><strong>${st.operation_remaining_ms ?? 0} ms</strong> / ${st.operation_total_ms ?? 0} ms</span>
              </div>
              <div class="progress-track"><div class="progress-fill-op" style="width:${opPct}%"></div></div>
            </div>`
          : ""
      }

      ${
        st.faulted
          ? `<div class="card" style="border-color:#b91c1c;">
              <h4 style="color:#fca5a5;">设备故障信息（与工序计时独立）</h4>
              <div class="kv-grid">
                <span class="k">故障原因</span><span>${esc(st.fault_reason_zh ?? "未知")}</span>
                <span class="k">维修剩余</span><span>${st.fault_repair_remaining_ms !== null ? `${st.fault_repair_remaining_ms} ms（自动修复倒计时）` : "需手动修复"}</span>
              </div>
              <div class="progress-track"><div class="progress-fill-fault" style="width:100%"></div></div>
            </div>`
          : ""
      }

      ${
        st.kind === "prep" || st.kind === "chromatography" || st.kind === "analytics"
          ? `<div class="card">
              <h4>设备干预控制</h4>
              <div class="action-row">
                ${
                  st.availability === "standby"
                    ? `<button id="ins-enable-standby" class="btn btn-primary btn-small">启用备用设备</button>`
                    : st.availability === "active"
                      ? `<button id="ins-toggle-station" data-active="false" class="btn btn-warn btn-small">停接新单 (Draining)</button>`
                      : `<button id="ins-toggle-station" data-active="true" class="btn btn-primary btn-small">恢复运行 (Active)</button>`
                }
                ${
                  st.faulted
                    ? `<button id="ins-repair-station" class="btn btn-primary btn-small">立即手动修复</button>`
                    : `<button id="ins-inject-fault-manual" class="btn btn-danger btn-small">注入故障 (手动待修)</button>
                       <button id="ins-inject-fault-auto" class="btn btn-danger btn-small">注入故障 (30s 自修)</button>`
                }
              </div>
            </div>
            <div class="card">
              <h4>设备占用分项统计 (ms)</h4>
              <div class="kv-grid">
                <span class="k">预约占用</span><span>${st.metrics.reserved_ms}</span>
                <span class="k">人工上机</span><span>${st.metrics.manual_work_ms}</span>
                <span class="k">无人自动</span><span>${st.metrics.auto_run_ms}</span>
                <span class="k">输出等待</span><span>${st.metrics.output_blocked_ms}</span>
                <span class="k">待洁等待</span><span>${st.metrics.dirty_wait_ms}</span>
                <span class="k">清洁占用</span><span>${st.metrics.cleaning_ms}</span>
                <span class="k">故障停机</span><span>${st.metrics.faulted_ms}</span>
              </div>
            </div>`
          : ""
      }
    `;
  } else if (selected.kind === "worker") {
    const w = view.workers.find((x) => x.id === selected.id);
    if (!w) {
      badgeEl.textContent = "对象不存在";
      container.innerHTML = `<p class="muted">未找到人员 ${esc(selected.id)}</p>`;
      return;
    }
    badgeEl.textContent = "研究员";
    badgeEl.className = w.active ? "badge badge-wasm" : "badge badge-warn";

    const mats = Object.entries(w.carried_materials)
      .map(([k, v]) => `${k}×${v}`)
      .join(", ");

    container.innerHTML = `
      <div class="card">
        <h3>${esc(w.name_zh)} <small class="muted">(${esc(w.id)})</small></h3>
        <div class="kv-grid">
          <span class="k">接单状态</span><span>${w.active ? "正常接新任务" : "已停领新任务（当前任务安全收尾）"}</span>
          <span class="k">当前位置</span><span>(${w.pos.x}, ${w.pos.y})</span>
          <span class="k">当前动作</span><span>${esc(w.step_zh ?? "空闲待命")}</span>
          <span class="k">携带样品</span><span>${w.carried_sample ? esc(w.carried_sample) : "无"}</span>
          <span class="k">携带耗材</span><span>${mats ? esc(mats) : "无"}</span>
          <span class="k">携带工具</span><span>${w.carried_tool ? esc(w.carried_tool) : "无"}</span>
        </div>
        <div class="action-row">
          <button id="ins-toggle-worker" data-active="${w.active ? "false" : "true"}" class="btn ${w.active ? "btn-warn" : "btn-primary"} btn-small">
            ${w.active ? "停领新任务" : "恢复接领新任务"}
          </button>
          ${w.carried_sample ? `<button class="btn btn-small" data-jump-kind="sample" data-jump-id="${esc(w.carried_sample)}">查看携带样品</button>` : ""}
        </div>
      </div>
      <div class="card">
        <h4>工作类别偏好 (0=禁用，1最高..4最低)</h4>
        <div class="kv-grid">
          ${WORK_CATEGORIES.map((cat) => {
            const val = w.preferences[cat.key] ?? 0;
            return `<span class="k">${cat.label}</span>
              <span>
                <select class="ins-pref-select" data-cat="${cat.key}">
                  <option value="0" ${val === 0 ? "selected" : ""}>0 (禁用)</option>
                  <option value="1" ${val === 1 ? "selected" : ""}>1 (最高)</option>
                  <option value="2" ${val === 2 ? "selected" : ""}>2</option>
                  <option value="3" ${val === 3 ? "selected" : ""}>3</option>
                  <option value="4" ${val === 4 ? "selected" : ""}>4 (最低)</option>
                </select>
              </span>`;
          }).join("")}
        </div>
      </div>
      <div class="card">
        <h4>人员时间统计 (ms)</h4>
        <div class="kv-grid">
          <span class="k">空闲</span><span>${w.metrics.idle_ms}</span>
          <span class="k">行走搬运</span><span>${w.metrics.walking_ms}</span>
          <span class="k">人工上机</span><span>${w.metrics.manual_work_ms}</span>
          <span class="k">清洁作业</span><span>${w.metrics.cleaning_ms}</span>
          <span class="k">等待故障</span><span>${w.metrics.waiting_fault_ms}</span>
        </div>
      </div>
    `;
  } else if (selected.kind === "tool") {
    const t = view.tools.find((x) => x.id === selected.id);
    if (!t) {
      badgeEl.textContent = "对象不存在";
      container.innerHTML = `<p class="muted">未找到清洁工具 ${esc(selected.id)}</p>`;
      return;
    }
    badgeEl.textContent = "共享清洁工具";
    badgeEl.className = "badge";
    container.innerHTML = `
      <div class="card">
        <h3>${esc(t.name_zh)} <small class="muted">(${esc(t.id)})</small></h3>
        <div class="kv-grid">
          <span class="k">当前状态</span><span>${esc(t.state_zh)}</span>
          <span class="k">归属工具架</span><span>${esc(t.dock_station_id)}</span>
          <span class="k">接受预约</span><span>${t.accepting_reservations ? "是" : "否（已借出仍可归还）"}</span>
        </div>
        <div class="action-row">
          <button id="ins-toggle-tool" data-accepting="${t.accepting_reservations ? "false" : "true"}" class="btn btn-small ${t.accepting_reservations ? "btn-warn" : "btn-primary"}">
            ${t.accepting_reservations ? "暂停清洁工具新预约" : "恢复清洁工具预约"}
          </button>
        </div>
      </div>
    `;
  } else if (selected.kind === "order") {
    const ord = view.orders.find((o) => o.id === selected.id);
    if (!ord) {
      badgeEl.textContent = "对象不存在";
      container.innerHTML = `<p class="muted">未找到订单 ${esc(selected.id)}</p>`;
      return;
    }
    badgeEl.textContent = "实验订单";
    badgeEl.className = ord.completed ? "badge badge-wasm" : ord.blocked ? "badge badge-warn" : "badge";
    container.innerHTML = `
      <div class="card">
        <h3>${esc(ord.order_code)} <small class="muted">(${esc(ord.id)})</small></h3>
        <div class="kv-grid">
          <span class="k">工艺模板</span><span>${esc(ord.recipe_name_zh)}</span>
          <span class="k">绑定样品</span><span>${esc(ord.sample_id)}</span>
          <span class="k">阶段进度</span><span>${ord.completed ? "已完成" : `第 ${ord.current_stage_index + 1}/${ord.total_stages} 步 · ${esc(ord.current_stage_zh)}`}</span>
          <span class="k">完成时间</span><span>${ord.completed_at_ms !== null ? formatSimTime(ord.completed_at_ms) : "进行中"}</span>
          <span class="k">优先级</span><span>
            <select id="ins-order-priority" ${ord.completed ? "disabled" : ""}>
              <option value="urgent" ${ord.priority === "urgent" ? "selected" : ""}>紧急</option>
              <option value="high" ${ord.priority === "high" ? "selected" : ""}>高</option>
              <option value="normal" ${ord.priority === "normal" ? "selected" : ""}>普通</option>
              <option value="low" ${ord.priority === "low" ? "selected" : ""}>低</option>
            </select>
          </span>
        </div>
        <div class="action-row">
          <button class="btn btn-small" data-jump-kind="sample" data-jump-id="${esc(ord.sample_id)}">定位绑定样品 (${esc(ord.sample_id)})</button>
          <button id="ins-cancel-order" class="btn btn-small btn-danger">尝试取消订单</button>
        </div>
      </div>
      ${ord.waiting_reasons.length > 0 ? renderWaitingCards(ord.waiting_reasons) : ""}
    `;
  }

  // Bind inspector interactive handlers
  container.querySelectorAll<HTMLElement>("[data-jump-kind]").forEach((el) => {
    el.addEventListener("click", () => {
      const kind = el.dataset.jumpKind as SelectedEntity["kind"];
      const id = el.dataset.jumpId!;
      onSelect({ kind, id });
    });
  });

  if (selected.kind === "station") {
    container.querySelector("#ins-enable-standby")?.addEventListener("click", () => {
      onCommand({ kind: "enable_standby_station", station_id: selected.id });
    });
    container.querySelector("#ins-toggle-station")?.addEventListener("click", (ev) => {
      const active = (ev.currentTarget as HTMLElement).dataset.active === "true";
      onCommand({ kind: "set_station_active", station_id: selected.id, active });
    });
    container.querySelector("#ins-repair-station")?.addEventListener("click", () => {
      onCommand({ kind: "repair_station", station_id: selected.id });
    });
    container.querySelector("#ins-inject-fault-manual")?.addEventListener("click", () => {
      onCommand({
        kind: "inject_fault",
        station_id: selected.id,
        auto_repair_after_ms: null,
        reason: "人工注入故障（待手动维修）"
      });
    });
    container.querySelector("#ins-inject-fault-auto")?.addEventListener("click", () => {
      onCommand({
        kind: "inject_fault",
        station_id: selected.id,
        auto_repair_after_ms: 30_000,
        reason: "人工注入故障（30秒自然修复）"
      });
    });
  } else if (selected.kind === "worker") {
    container.querySelector("#ins-toggle-worker")?.addEventListener("click", (ev) => {
      const active = (ev.currentTarget as HTMLElement).dataset.active === "true";
      onCommand({ kind: "set_worker_active", worker_id: selected.id, active });
    });
    container.querySelectorAll<HTMLSelectElement>(".ins-pref-select").forEach((sel) => {
      sel.addEventListener("change", () => {
        const category = sel.dataset.cat as WorkCategory;
        const rank = Number(sel.value);
        onCommand({
          kind: "set_worker_preference",
          worker_id: selected.id,
          category,
          rank
        });
      });
    });
  } else if (selected.kind === "tool") {
    container.querySelector("#ins-toggle-tool")?.addEventListener("click", (ev) => {
      const accepting = (ev.currentTarget as HTMLElement).dataset.accepting === "true";
      onCommand({ kind: "set_tool_accepting", tool_id: selected.id, accepting });
    });
  } else if (selected.kind === "order") {
    container.querySelector<HTMLSelectElement>("#ins-order-priority")?.addEventListener("change", (ev) => {
      const priority = (ev.currentTarget as HTMLSelectElement).value as OrderPriority;
      onCommand({ kind: "set_order_priority", order_id: selected.id, priority });
    });
    container.querySelector("#ins-cancel-order")?.addEventListener("click", () => {
      onCommand({ kind: "cancel_order", order_id: selected.id });
    });
  }
}

function renderWaitingCards(reasons: WorldView["waiting_reasons"]): string {
  return `<div class="card">
    <h4>结构化阻塞/等待原因（如实列示全部条件）</h4>
    ${reasons
      .map(
        (r) => `<div class="reason-box">
          <strong>[${esc(r.label_zh)}]</strong> 资源: <code>${esc(r.resource_id)}</code> · 阻塞源: <code>${esc(r.blocking_ids.join(", "))}</code> · 自 ${formatSimTime(r.since_ms)}<br/>
          ${esc(r.detail_zh)}
        </div>`
      )
      .join("")}
  </div>`;
}
