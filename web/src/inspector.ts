import { svgIcon } from "./icons.js";
import {
  formatSimTime,
  type OrderPriority,
  type ReservationView,
  type SelectedEntity,
  type SimCommand,
  type StationMetricsView,
  type WorkCategory,
  type WorldView
} from "./world-client.js";

export type InspectorTab = "overview" | "reservations" | "metrics";

const WORK_CATEGORIES: Array<{ key: WorkCategory; label: string }> = [
  { key: "prep", label: "样品制备" },
  { key: "chromatography", label: "层析纯化" },
  { key: "analytics", label: "分析检测" },
  { key: "archive", label: "归档入库" },
  { key: "cleaning", label: "设备清洁" }
];

const PIPELINE_NAMES = ["制备", "层析", "分析", "归档"];

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function renderPipelineStepper(stageIndex: number, completed: boolean, totalStages: number): string {
  const steps = Array.from({ length: totalStages }, (_, idx) => {
    const label =
      totalStages === 4
        ? (PIPELINE_NAMES[idx] ?? `S${idx + 1}`)
        : idx === totalStages - 1
          ? "归档"
          : `S${idx + 1}`;
    const cls = completed || idx < stageIndex ? "done" : idx === stageIndex ? "active" : "";
    return `<div class="pipe-step ${cls}">${esc(label)}</div>`;
  });
  return `<div class="pipeline-stepper">${steps.join("")}</div>`;
}

function renderReservationSection(resList: ReservationView[], title: string): string {
  if (resList.length === 0) {
    return `<div class="rw-section">
      <div class="rw-section-heading">${esc(title)} (0)</div>
      <div class="muted">当前无关联预占令牌。</div>
    </div>`;
  }
  return `<div class="rw-section">
    <div class="rw-section-heading">${esc(title)} (${resList.length})</div>
    ${resList
      .map(
        (r) => `<div class="muted" style="margin-bottom:3px;font-size:10.5px;">
          <span class="mono">${esc(r.token)}</span> · <strong>${esc(r.owner_id)}</strong> → ${esc(r.target_kind)}: <span class="mono">${esc(r.target_id)}</span>${r.qty > 1 ? ` ×${r.qty}` : ""}
        </div>`
      )
      .join("")}
  </div>`;
}

function renderWaitingSection(reasons: WorldView["waiting_reasons"], title: string): string {
  if (reasons.length === 0) return "";
  return `<div class="rw-section">
    <div class="rw-section-heading">${esc(title)} (${reasons.length})</div>
    ${reasons
      .map(
        (r) => `<div class="reason-box">
          <strong>[${esc(r.label_zh)}]</strong> <span class="mono">${esc(r.resource_id)}</span> · 阻塞源: <span class="mono">${esc(r.blocking_ids.join(", "))}</span> · 自 ${formatSimTime(r.since_ms)}<br/>
          ${esc(r.detail_zh)}
        </div>`
      )
      .join("")}
  </div>`;
}

function renderStationStackedBar(m: StationMetricsView): string {
  const total =
    m.reserved_ms +
    m.manual_work_ms +
    m.auto_run_ms +
    m.output_blocked_ms +
    m.dirty_wait_ms +
    m.cleaning_ms +
    m.faulted_ms;
  if (total <= 0) {
    return `<div class="stacked-bar" title="暂无累计占用"></div>`;
  }
  const segs: Array<{ val: number; color: string; label: string }> = [
    { val: m.manual_work_ms, color: "#38bdf8", label: "人工" },
    { val: m.auto_run_ms, color: "#22c55e", label: "自动" },
    { val: m.output_blocked_ms, color: "#f59e0b", label: "满槽等待" },
    { val: m.dirty_wait_ms, color: "#92400e", label: "待洁" },
    { val: m.cleaning_ms, color: "#fde047", label: "清洁" },
    { val: m.reserved_ms, color: "#6366f1", label: "预占" },
    { val: m.faulted_ms, color: "#ef4444", label: "故障" }
  ];
  return `<div class="stacked-bar">${segs
    .filter((s) => s.val > 0)
    .map(
      (s) =>
        `<div style="width:${((s.val / total) * 100).toFixed(2)}%;background:${s.color};" title="${s.label}: ${s.val} ms"></div>`
    )
    .join("")}</div>`;
}

export function renderInspector(
  container: HTMLElement,
  titleEl: HTMLElement,
  badgeEl: HTMLElement,
  gizmoEl: HTMLElement,
  view: WorldView,
  selected: SelectedEntity | null,
  activeTab: InspectorTab,
  onSelect: (sel: SelectedEntity) => void,
  onCommand: (cmd: SimCommand) => void
): void {
  if (!selected) {
    titleEl.textContent = "实验室实时总览";
    badgeEl.textContent = "全局";
    badgeEl.className = "rw-chip";
    gizmoEl.innerHTML = "";

    if (activeTab === "reservations") {
      container.innerHTML =
        renderReservationSection(view.reservations.slice(0, 14), "当前活跃预占令牌") +
        (view.waiting_reasons.length > 0
          ? renderWaitingSection(view.waiting_reasons.slice(0, 6), "等待与阻塞条件")
          : `<div class="rw-section muted">当前无全局阻塞条件。</div>`);
    } else if (activeTab === "metrics") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">系统运行统计</div>
        <div class="kv-grid">
          <span class="k">已完成委托</span><span class="mono">${view.summary.completed_orders} / ${view.summary.total_orders}</span>
          <span class="k">在制 / 阻塞</span><span class="mono">${view.summary.in_progress_orders} / ${view.summary.blocked_orders}</span>
          <span class="k">活跃预占</span><span class="mono">${view.reservations.length}</span>
          <span class="k">已处理事件</span><span class="mono">${view.summary.events_processed_total}</span>
          <span class="k">净稳状态</span><span>${view.summary.lab_settled_and_clean ? "是（全单归档且全清洁）" : "否"}</span>
        </div>
      </div>`;
    } else {
      container.innerHTML = `<div class="rw-section">
        <div class="kv-grid">
          <span class="k">当前场景</span><span>${esc(view.scenario_name_zh)}</span>
          <span class="k">委托进度</span><span class="mono">${view.summary.completed_orders}/${view.summary.total_orders}（在制 ${view.summary.in_progress_orders}，阻塞 ${view.summary.blocked_orders}）</span>
          <span class="k">活跃预占</span><span class="mono">${view.reservations.length} 条原子令牌</span>
          <span class="k">已处理事件</span><span class="mono">${view.summary.events_processed_total}</span>
        </div>
        <div class="muted" style="margin-top:6px;">点击地图设备、样品管或顶部研究员头像即可选中查看与下达指令。</div>
      </div>`;
    }
    return;
  }

  let gizmosHtml = "";

  if (selected.kind === "sample") {
    const smp = view.samples.find((s) => s.id === selected.id);
    if (!smp) {
      titleEl.textContent = "对象不存在";
      badgeEl.textContent = "缺失";
      badgeEl.className = "rw-chip rw-chip-danger";
      gizmoEl.innerHTML = "";
      container.innerHTML = `<div class="muted">未找到样品 ${esc(selected.id)}</div>`;
      return;
    }
    const ord = view.orders.find((o) => o.id === smp.order_id);
    const res = view.reservations.filter(
      (r) => r.target_id === smp.id || r.owner_id === smp.id
    );
    titleEl.textContent = `样品 ${smp.id}`;
    badgeEl.textContent = "样品管";
    badgeEl.className = "rw-chip rw-chip-ok";

    if (activeTab === "reservations") {
      container.innerHTML =
        renderReservationSection(res, "样品关联预占令牌") +
        (ord ? renderWaitingSection(ord.waiting_reasons, "所属委托等待原因") : "");
    } else if (activeTab === "metrics") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">工艺流水线进度</div>
        <div class="kv-grid">
          <span class="k">关联委托</span><span>${esc(smp.order_code)} (${esc(smp.order_id)})</span>
          <span class="k">当前阶段</span><span>${ord ? `${ord.current_stage_index + 1} / ${ord.total_stages}` : "-"}</span>
          <span class="k">完成时刻</span><span class="mono">${ord && ord.completed_at_ms !== null ? formatSimTime(ord.completed_at_ms) : "进行中"}</span>
        </div>
        ${ord ? renderPipelineStepper(ord.current_stage_index, ord.completed, ord.total_stages) : ""}
      </div>`;
    } else {
      container.innerHTML = `<div class="rw-section">
        <div class="kv-grid">
          <span class="k">所属委托</span><span>${esc(smp.order_code)} (${esc(smp.order_id)})</span>
          <span class="k">物理位置</span><span>${esc(smp.location_zh)}</span>
          <span class="k">当前工序</span><span>${esc(smp.current_stage_zh)}</span>
        </div>
        ${ord ? renderPipelineStepper(ord.current_stage_index, ord.completed, ord.total_stages) : ""}
      </div>
      ${ord && ord.waiting_reasons.length > 0 ? renderWaitingSection(ord.waiting_reasons.slice(0, 2), "当前等待原因") : ""}`;
    }

    gizmosHtml = `
      ${
        ord
          ? `<button class="gizmo-btn" data-jump-kind="order" data-jump-id="${esc(ord.id)}">
              <span class="gizmo-icon">${svgIcon("order", 22)}</span>
              <span class="gizmo-label">查看委托<br/>${esc(ord.order_code)}</span>
            </button>`
          : ""
      }
      ${
        smp.location_kind === "on_station" ||
        smp.location_kind === "stored" ||
        smp.location_kind === "archived"
          ? `<button class="gizmo-btn" data-jump-kind="station" data-jump-id="${esc(smp.holder_id)}">
              <span class="gizmo-icon">${svgIcon("center", 22)}</span>
              <span class="gizmo-label">定位设备<br/>${esc(smp.holder_id)}</span>
            </button>`
          : `<button class="gizmo-btn" data-jump-kind="worker" data-jump-id="${esc(smp.holder_id)}">
              <span class="gizmo-icon">${svgIcon("center", 22)}</span>
              <span class="gizmo-label">定位人员<br/>${esc(smp.holder_id)}</span>
            </button>`
      }
    `;
  } else if (selected.kind === "station") {
    const st = view.stations.find((s) => s.id === selected.id);
    if (!st) {
      titleEl.textContent = "对象不存在";
      badgeEl.textContent = "缺失";
      badgeEl.className = "rw-chip rw-chip-danger";
      gizmoEl.innerHTML = "";
      container.innerHTML = `<div class="muted">未找到设备 ${esc(selected.id)}</div>`;
      return;
    }

    titleEl.textContent = st.name_zh;
    badgeEl.textContent = st.faulted ? "故障" : st.kind_zh;
    badgeEl.className = st.faulted
      ? "rw-chip rw-chip-danger"
      : st.availability === "active"
        ? "rw-chip rw-chip-ok"
        : "rw-chip rw-chip-warn";

    const opPct =
      st.operation_total_ms && st.operation_remaining_ms !== null
        ? Math.max(
            0,
            Math.min(100, Math.round((1 - st.operation_remaining_ms / st.operation_total_ms) * 100))
          )
        : 0;
    const res = view.reservations.filter((r) => r.target_id === st.id);
    const relatedWaiting = view.waiting_reasons.filter(
      (w) => w.resource_id === st.id || w.blocking_ids.includes(st.id)
    );

    if (activeTab === "reservations") {
      container.innerHTML =
        renderReservationSection(res, "设备当前预占令牌") +
        renderWaitingSection(relatedWaiting, "涉及此设备的等待队列");
    } else if (activeTab === "metrics") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">设备时间利用分项 (ms)</div>
        ${renderStationStackedBar(st.metrics)}
        <div class="kv-grid">
          <span class="k">预约占用</span><span class="mono">${st.metrics.reserved_ms}</span>
          <span class="k">人工上机</span><span class="mono">${st.metrics.manual_work_ms}</span>
          <span class="k">无人自动</span><span class="mono">${st.metrics.auto_run_ms}</span>
          <span class="k">满槽阻塞</span><span class="mono">${st.metrics.output_blocked_ms}</span>
          <span class="k">待洁等待</span><span class="mono">${st.metrics.dirty_wait_ms}</span>
          <span class="k">清洁占用</span><span class="mono">${st.metrics.cleaning_ms}</span>
          <span class="k">故障停机</span><span class="mono">${st.metrics.faulted_ms}</span>
        </div>
      </div>`;
    } else {
      container.innerHTML = `
        <div class="rw-section">
          <div class="kv-grid">
            <span class="k">启用状态</span><span>${esc(st.availability_zh)} (${esc(st.id)})</span>
            <span class="k">清洁状态</span><span>${esc(st.cleanliness_zh)}</span>
            <span class="k">输出槽位</span><span>${esc(st.slot_zh)}${st.kind === "prep" || st.kind === "chromatography" || st.kind === "analytics" ? (st.slot_kind === "output_ready" ? " [1/1]" : " [0/1]") : ""}</span>
            <span class="k">入口站位</span><span class="mono">(${st.entry_pos.x}, ${st.entry_pos.y})</span>
            <span class="k">当前样品</span><span class="mono">${st.sample_id ? esc(st.sample_id) : "无"}</span>
            <span class="k">占用主体</span><span class="mono">${st.reserved_by ? esc(st.reserved_by) : "无"}</span>
            ${st.archive_capacity !== null ? `<span class="k">归档容量</span><span class="mono">${st.archived_count} / ${st.archive_capacity}</span>` : ""}
          </div>
        </div>
        ${
          st.operation_id
            ? `<div class="rw-section">
                <div class="rw-section-heading">工序 / 清洁进度 (${esc(st.operation_id)})</div>
                <div class="kv-grid">
                  <span class="k">剩余时间</span><span class="mono"><strong>${st.operation_remaining_ms ?? 0} ms</strong> / ${st.operation_total_ms ?? 0} ms</span>
                </div>
                <div class="progress-track"><div class="progress-fill-op" style="width:${opPct}%"></div></div>
              </div>`
            : ""
        }
        ${
          st.faulted
            ? `<div class="rw-section">
                <div class="fault-box">
                  <strong>设备故障停机（工序与维修计时独立）</strong>
                  <div class="kv-grid" style="margin-top:4px;">
                    <span class="k">原因</span><span>${esc(st.fault_reason_zh ?? "未知")}</span>
                    <span class="k">维修剩余</span><span class="mono">${st.fault_repair_remaining_ms !== null ? `${st.fault_repair_remaining_ms} ms` : "需手动修复"}</span>
                  </div>
                  <div class="progress-track"><div class="progress-fill-fault" style="width:100%"></div></div>
                </div>
              </div>`
            : ""
        }
      `;
    }

    if (st.kind === "prep" || st.kind === "chromatography" || st.kind === "analytics") {
      gizmosHtml +=
        st.availability === "standby"
          ? `<button id="ins-enable-standby" class="gizmo-btn gizmo-active" type="button">
              <span class="gizmo-icon">${svgIcon("power", 22)}</span>
              <span class="gizmo-label">启用备用<br/>设备</span>
            </button>`
          : st.availability === "active"
            ? `<button id="ins-toggle-station" data-active="false" class="gizmo-btn gizmo-warn" type="button">
                <span class="gizmo-icon">${svgIcon("drain", 22)}</span>
                <span class="gizmo-label">停接新单<br/>Draining</span>
              </button>`
            : `<button id="ins-toggle-station" data-active="true" class="gizmo-btn" type="button">
                <span class="gizmo-icon">${svgIcon("play", 22)}</span>
                <span class="gizmo-label">恢复运行<br/>Active</span>
              </button>`;

      gizmosHtml += st.faulted
        ? `<button id="ins-repair-station" class="gizmo-btn gizmo-active" type="button">
            <span class="gizmo-icon">${svgIcon("wrench", 22)}</span>
            <span class="gizmo-label">立即手动<br/>修复</span>
          </button>`
        : `<button id="ins-inject-fault-manual" class="gizmo-btn gizmo-danger" type="button">
            <span class="gizmo-icon">${svgIcon("alert", 22)}</span>
            <span class="gizmo-label">注入故障<br/>手动待修</span>
          </button>
          <button id="ins-inject-fault-auto" class="gizmo-btn gizmo-danger" type="button">
            <span class="gizmo-icon">${svgIcon("timer", 22)}</span>
            <span class="gizmo-label">注入故障<br/>30s自修</span>
          </button>`;
    } else if (st.kind === "storage" && view.materials[0]) {
      const mat = view.materials[0];
      gizmosHtml += `<button id="ins-quick-restock" data-mat="${esc(mat.material_id)}" class="gizmo-btn gizmo-active" type="button">
        <span class="gizmo-icon">${svgIcon("kit", 22)}</span>
        <span class="gizmo-label">快速补料<br/>+2 试剂盒</span>
      </button>`;
    }

    if (st.sample_id) {
      gizmosHtml += `<button class="gizmo-btn" data-jump-kind="sample" data-jump-id="${esc(st.sample_id)}" type="button">
        <span class="gizmo-icon">${svgIcon("vial", 22)}</span>
        <span class="gizmo-label">选中样品<br/>${esc(st.sample_id)}</span>
      </button>`;
    }
  } else if (selected.kind === "worker") {
    const w = view.workers.find((x) => x.id === selected.id);
    if (!w) {
      titleEl.textContent = "对象不存在";
      badgeEl.textContent = "缺失";
      badgeEl.className = "rw-chip rw-chip-danger";
      gizmoEl.innerHTML = "";
      container.innerHTML = `<div class="muted">未找到研究员 ${esc(selected.id)}</div>`;
      return;
    }

    titleEl.textContent = w.name_zh;
    badgeEl.textContent = w.active ? "研究员·在岗" : "研究员·停领";
    badgeEl.className = w.active ? "rw-chip rw-chip-ok" : "rw-chip rw-chip-warn";

    const mats = Object.entries(w.carried_materials)
      .map(([k, v]) => `${k}×${v}`)
      .join(", ");
    const res = view.reservations.filter((r) => r.worker_id === w.id || r.target_id === w.id);

    if (activeTab === "reservations") {
      container.innerHTML = renderReservationSection(res, "人员持有预占 (Pre-Toil)");
    } else if (activeTab === "metrics") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">人员工时统计 (ms)</div>
        <div class="kv-grid">
          <span class="k">空闲</span><span class="mono">${w.metrics.idle_ms}</span>
          <span class="k">行走搬运</span><span class="mono">${w.metrics.walking_ms}</span>
          <span class="k">人工上机</span><span class="mono">${w.metrics.manual_work_ms}</span>
          <span class="k">清洁作业</span><span class="mono">${w.metrics.cleaning_ms}</span>
          <span class="k">等待故障</span><span class="mono">${w.metrics.waiting_fault_ms}</span>
        </div>
      </div>`;
    } else {
      container.innerHTML = `
        <div class="rw-section">
          <div class="kv-grid">
            <span class="k">接单状态</span><span>${w.active ? "正常接新任务" : "停领新任务（安全收尾中）"}</span>
            <span class="k">当前位置</span><span class="mono">(${w.pos.x}, ${w.pos.y}) · ${esc(w.id)}</span>
            <span class="k">当前 Toil</span><span>${esc(w.step_zh ?? "空闲待命")}</span>
            <span class="k">携带样品</span><span class="mono">${w.carried_sample ? esc(w.carried_sample) : "无"}</span>
            <span class="k">携带耗材</span><span class="mono">${mats ? esc(mats) : "无"}</span>
            <span class="k">携带工具</span><span class="mono">${w.carried_tool ? esc(w.carried_tool) : "无"}</span>
          </div>
        </div>
        <div class="rw-section">
          <div class="rw-section-heading">工作偏好 (0=禁用, 1最高..4最低)</div>
          <div class="kv-grid">
            ${WORK_CATEGORIES.map((cat) => {
              const val = w.preferences[cat.key] ?? 0;
              return `<span class="k">${cat.label}</span>
                <span>
                  <select class="rw-select ins-pref-select" data-cat="${cat.key}">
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
      `;
    }

    gizmosHtml = `
      <button id="ins-toggle-worker" data-active="${w.active ? "false" : "true"}" class="gizmo-btn ${w.active ? "gizmo-warn" : "gizmo-active"}" type="button">
        <span class="gizmo-icon">${svgIcon(w.active ? "pause" : "play", 22)}</span>
        <span class="gizmo-label">${w.active ? "停领新任务" : "恢复接单"}</span>
      </button>
      ${
        w.carried_sample
          ? `<button class="gizmo-btn" data-jump-kind="sample" data-jump-id="${esc(w.carried_sample)}" type="button">
              <span class="gizmo-icon">${svgIcon("vial", 22)}</span>
              <span class="gizmo-label">查看样品<br/>${esc(w.carried_sample)}</span>
            </button>`
          : ""
      }
    `;
  } else if (selected.kind === "tool") {
    const t = view.tools.find((x) => x.id === selected.id);
    if (!t) {
      titleEl.textContent = "对象不存在";
      badgeEl.textContent = "缺失";
      badgeEl.className = "rw-chip rw-chip-danger";
      gizmoEl.innerHTML = "";
      container.innerHTML = `<div class="muted">未找到清洁工具 ${esc(selected.id)}</div>`;
      return;
    }

    titleEl.textContent = t.name_zh;
    badgeEl.textContent = "清洁工具";
    badgeEl.className = t.accepting_reservations ? "rw-chip rw-chip-ok" : "rw-chip rw-chip-warn";

    const res = view.reservations.filter((r) => r.target_id === t.id);
    if (activeTab === "reservations") {
      container.innerHTML = renderReservationSection(res, "工具持有预占令牌");
    } else {
      container.innerHTML = `<div class="rw-section">
        <div class="kv-grid">
          <span class="k">工具编号</span><span class="mono">${esc(t.id)}</span>
          <span class="k">当前状态</span><span>${esc(t.state_zh)}</span>
          <span class="k">归属工位</span><span class="mono">${esc(t.dock_station_id)}</span>
          <span class="k">接受预约</span><span>${t.accepting_reservations ? "是" : "否（借出者仍可归还）"}</span>
        </div>
      </div>`;
    }

    gizmosHtml = `
      <button id="ins-toggle-tool" data-accepting="${t.accepting_reservations ? "false" : "true"}" class="gizmo-btn ${t.accepting_reservations ? "gizmo-warn" : "gizmo-active"}" type="button">
        <span class="gizmo-icon">${svgIcon(t.accepting_reservations ? "lock" : "unlock", 22)}</span>
        <span class="gizmo-label">${t.accepting_reservations ? "暂停新预约" : "恢复预约"}</span>
      </button>
    `;
  } else if (selected.kind === "order") {
    const ord = view.orders.find((o) => o.id === selected.id);
    if (!ord) {
      titleEl.textContent = "对象不存在";
      badgeEl.textContent = "缺失";
      badgeEl.className = "rw-chip rw-chip-danger";
      gizmoEl.innerHTML = "";
      container.innerHTML = `<div class="muted">未找到委托 ${esc(selected.id)}</div>`;
      return;
    }

    titleEl.textContent = `委托 ${ord.order_code}`;
    badgeEl.textContent = ord.completed ? "已完成" : ord.blocked ? "阻塞中" : "实验委托";
    badgeEl.className = ord.completed
      ? "rw-chip rw-chip-ok"
      : ord.blocked
        ? "rw-chip rw-chip-warn"
        : "rw-chip";

    const res = view.reservations.filter(
      (r) => r.owner_id === ord.sample_id || r.target_id === ord.sample_id
    );

    if (activeTab === "reservations") {
      container.innerHTML =
        renderWaitingSection(ord.waiting_reasons, "结构化阻塞与等待原因") +
        renderReservationSection(res, "关联样品预占令牌");
    } else if (activeTab === "metrics") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">委托阶段里程碑</div>
        <div class="kv-grid">
          <span class="k">完成时间</span><span class="mono">${ord.completed_at_ms !== null ? formatSimTime(ord.completed_at_ms) : "进行中"}</span>
          <span class="k">阻塞次数</span><span class="mono">${ord.waiting_reasons.length} 项当前阻塞</span>
        </div>
        ${renderPipelineStepper(ord.current_stage_index, ord.completed, ord.total_stages)}
      </div>`;
    } else {
      container.innerHTML = `
        <div class="rw-section">
          <div class="kv-grid">
            <span class="k">工艺模板</span><span>${esc(ord.recipe_name_zh)} (${esc(ord.id)})</span>
            <span class="k">绑定样品</span><span class="mono">${esc(ord.sample_id)}</span>
            <span class="k">阶段进度</span><span>${ord.completed ? "已完成归档" : `第 ${ord.current_stage_index + 1}/${ord.total_stages} 步 · ${esc(ord.current_stage_zh)}`}</span>
            <span class="k">优先级</span><span>
              <select id="ins-order-priority" class="rw-select" ${ord.completed ? "disabled" : ""}>
                <option value="urgent" ${ord.priority === "urgent" ? "selected" : ""}>紧急</option>
                <option value="high" ${ord.priority === "high" ? "selected" : ""}>高</option>
                <option value="normal" ${ord.priority === "normal" ? "selected" : ""}>普通</option>
                <option value="low" ${ord.priority === "low" ? "selected" : ""}>低</option>
              </select>
            </span>
          </div>
          ${renderPipelineStepper(ord.current_stage_index, ord.completed, ord.total_stages)}
        </div>
        ${ord.waiting_reasons.length > 0 ? renderWaitingSection(ord.waiting_reasons.slice(0, 2), "当前阻塞条件") : ""}
      `;
    }

    gizmosHtml = `
      <button class="gizmo-btn" data-jump-kind="sample" data-jump-id="${esc(ord.sample_id)}" type="button">
        <span class="gizmo-icon">${svgIcon("vial", 22)}</span>
        <span class="gizmo-label">定位样品<br/>${esc(ord.sample_id)}</span>
      </button>
      <button id="ins-cancel-order" class="gizmo-btn gizmo-danger" type="button">
        <span class="gizmo-icon">${svgIcon("cancel", 22)}</span>
        <span class="gizmo-label">尝试取消<br/>该委托</span>
      </button>
    `;
  }

  gizmoEl.innerHTML = gizmosHtml;

  const bindJumpButtons = (root: HTMLElement): void => {
    root.querySelectorAll<HTMLElement>("[data-jump-kind]").forEach((el) => {
      el.addEventListener("click", () => {
        const kind = el.dataset.jumpKind as SelectedEntity["kind"];
        const id = el.dataset.jumpId!;
        onSelect({ kind, id });
      });
    });
  };
  bindJumpButtons(container);
  bindJumpButtons(gizmoEl);

  if (selected.kind === "station") {
    gizmoEl.querySelector("#ins-enable-standby")?.addEventListener("click", () => {
      onCommand({ kind: "enable_standby_station", station_id: selected.id });
    });
    gizmoEl.querySelector("#ins-toggle-station")?.addEventListener("click", (ev) => {
      const active = (ev.currentTarget as HTMLElement).dataset.active === "true";
      onCommand({ kind: "set_station_active", station_id: selected.id, active });
    });
    gizmoEl.querySelector("#ins-repair-station")?.addEventListener("click", () => {
      onCommand({ kind: "repair_station", station_id: selected.id });
    });
    gizmoEl.querySelector("#ins-inject-fault-manual")?.addEventListener("click", () => {
      onCommand({
        kind: "inject_fault",
        station_id: selected.id,
        auto_repair_after_ms: null,
        reason: "人工注入故障（待手动维修）"
      });
    });
    gizmoEl.querySelector("#ins-inject-fault-auto")?.addEventListener("click", () => {
      onCommand({
        kind: "inject_fault",
        station_id: selected.id,
        auto_repair_after_ms: 30_000,
        reason: "人工注入故障（30秒自然修复）"
      });
    });
    gizmoEl.querySelector("#ins-quick-restock")?.addEventListener("click", (ev) => {
      const matId = (ev.currentTarget as HTMLElement).dataset.mat!;
      onCommand({ kind: "restock_material", material_id: matId, quantity: 2 });
    });
  } else if (selected.kind === "worker") {
    gizmoEl.querySelector("#ins-toggle-worker")?.addEventListener("click", (ev) => {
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
    gizmoEl.querySelector("#ins-toggle-tool")?.addEventListener("click", (ev) => {
      const accepting = (ev.currentTarget as HTMLElement).dataset.accepting === "true";
      onCommand({ kind: "set_tool_accepting", tool_id: selected.id, accepting });
    });
  } else if (selected.kind === "order") {
    container
      .querySelector<HTMLSelectElement>("#ins-order-priority")
      ?.addEventListener("change", (ev) => {
        const priority = (ev.currentTarget as HTMLSelectElement).value as OrderPriority;
        onCommand({ kind: "set_order_priority", order_id: selected.id, priority });
      });
    gizmoEl.querySelector("#ins-cancel-order")?.addEventListener("click", () => {
      onCommand({ kind: "cancel_order", order_id: selected.id });
    });
  }
}
