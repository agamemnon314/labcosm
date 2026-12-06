import { svgIcon } from "./icons.js";
import { formatAssignmentLabelZh, formatDurationHumanZh } from "./scenario-preview.js";
import {
  formatSimTime,
  type OrderPriority,
  type ReservationView,
  type SelectedEntity,
  type SimCommand,
  type StationMetricsView,
  type WorkCategory,
  type WorkerNeedsView,
  type WorldView
} from "./world-client.js";

export type InspectorTab = "overview" | "needs" | "reservations" | "metrics";

const ALL_WORK_CATEGORIES: Array<{ key: WorkCategory; label: string }> = [
  { key: "buffer_prep", label: "配液制备" },
  { key: "prep", label: "样品制备" },
  { key: "centrifuge", label: "离心收获" },
  { key: "chromatography", label: "层析纯化" },
  { key: "tff", label: "超滤换液" },
  { key: "analytics", label: "分析检测" },
  { key: "archive", label: "归档入库" },
  { key: "cleaning", label: "设备清洁" }
];

const PIPELINE_NAMES_4 = ["制备", "层析", "分析", "归档"];
const PIPELINE_NAMES_7 = ["配液", "制备", "离心", "层析", "超滤", "分析", "归档"];

const REMOVABLE_STATION_KINDS = new Set([
  "buffer_prep",
  "prep",
  "centrifuge",
  "chromatography",
  "tff",
  "analytics",
  "cafeteria",
  "lounge",
  "restroom"
]);

const PROCESS_STATION_KINDS = new Set([
  "buffer_prep",
  "prep",
  "centrifuge",
  "chromatography",
  "tff",
  "analytics"
]);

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
        ? (PIPELINE_NAMES_4[idx] ?? `S${idx + 1}`)
        : totalStages === 7
          ? (PIPELINE_NAMES_7[idx] ?? `S${idx + 1}`)
          : idx === totalStages - 1
            ? "归档"
            : `S${idx + 1}`;
    const cls = completed || idx < stageIndex ? "done" : idx === stageIndex ? "active" : "";
    return `<div class="pipe-step ${cls}">${esc(label)}</div>`;
  });
  return `<div class="pipeline-stepper" style="grid-template-columns:repeat(${Math.min(7, Math.max(1, totalStages))}, 1fr);">${steps.join("")}</div>`;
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

function deltaArrow(delta: number): { glyph: string; cls: string } {
  if (delta <= -3) return { glyph: "▾▾", cls: "delta-down-fast" };
  if (delta < 0) return { glyph: "▾", cls: "delta-down" };
  if (delta > 0) return { glyph: "▴", cls: "delta-up" };
  return { glyph: "·", cls: "delta-flat" };
}

function needColor(valPermille: number): string {
  if (valPermille <= 180) return "#ef4444";
  if (valPermille <= 350) return "#f59e0b";
  if (valPermille <= 650) return "#38bdf8";
  return "#4ade80";
}

function renderNeedRow(
  label: string,
  valPermille: number,
  thresholdPct: number,
  delta: number
): string {
  const pct = Math.max(0, Math.min(100, Math.round(valPermille / 10)));
  const arrow = deltaArrow(delta);
  const fill = needColor(valPermille);
  return `<div class="need-row">
    <div class="need-row-head">
      <span>${esc(label)}</span>
      <span class="mono">
        <span class="${arrow.cls}">${arrow.glyph}</span> ${pct}%
      </span>
    </div>
    <div class="need-bar-track" title="临界阈值 ${thresholdPct}%">
      <div class="need-bar-fill" style="width:${pct}%;background:${fill};"></div>
      <div class="need-threshold-tick" style="left:${thresholdPct}%;"></div>
    </div>
  </div>`;
}

function renderNeedsPanel(needs: WorkerNeedsView): string {
  return `<div class="rw-section">
    <div class="rw-section-heading">RimWorld 生理需求与专注度 (Needs)</div>
    <div class="needs-list">
      ${renderNeedRow("饱腹 Food", needs.food, 15, needs.food_delta)}
      ${renderNeedRow("精力 Rest", needs.rest, 15, needs.rest_delta)}
      ${renderNeedRow("专注/娱乐 Joy", needs.joy, 12, needs.joy_delta)}
      ${renderNeedRow("如厕 Bladder", needs.bladder, 15, needs.bladder_delta)}
    </div>
    <div class="kv-grid" style="margin-top:6px;">
      <span class="k">打卡计数</span><span class="mono">上班 ${needs.punch_in_count} · 下班 ${needs.punch_out_count}</span>
      <span class="k">摸鱼 / 督促</span><span class="mono">${needs.slack_count} 次</span>
      <span class="k">工间休憩</span><span class="mono">${Math.round(needs.personal_break_ms / 1000)} s</span>
      <span class="k">跨班加班</span><span class="mono">${Math.round(needs.overtime_ms / 1000)} s</span>
    </div>
  </div>`;
}

function attendanceLabelZh(attendance: string | null): string {
  switch (attendance) {
    case "on_duty":
      return "在岗执勤";
    case "off_site":
      return "已下班离园";
    case "punching_in":
      return "上班签到中";
    case "punching_out":
      return "交接打卡下班";
    default:
      return "常驻在岗";
  }
}

function roomRoleLabelZh(roleKind: string): string {
  switch (roleKind) {
    case "sterile_lab":
      return "无菌实验室";
    case "dirty_lab":
      return "污染待洁实验室";
    case "contaminated_lab":
      return "混用污染实验室";
    case "warehouse":
      return "仓储物流区";
    case "corridor":
      return "气闸走廊";
    case "restroom":
      return "卫生间";
    case "canteen":
      return "餐饮区";
    case "lounge":
      return "休息区";
    case "entrance":
      return "门禁考勤区";
    default:
      return "通用园区室";
  }
}

function activeWorkerCategories(view: WorldView): Array<{ key: WorkCategory; label: string }> {
  const keys = new Set<WorkCategory>(["cleaning"]);
  for (const w of view.workers) {
    for (const k of Object.keys(w.preferences) as WorkCategory[]) {
      keys.add(k);
    }
  }
  const filtered = ALL_WORK_CATEGORIES.filter((c) => keys.has(c.key));
  return filtered.length > 0 ? filtered : ALL_WORK_CATEGORIES.slice(1);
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
    badgeEl.textContent = view.calendar ? `第${view.calendar.day_index}天` : "全局";
    badgeEl.className = "rw-chip";
    gizmoEl.innerHTML = "";

    if (activeTab === "reservations") {
      container.innerHTML =
        renderReservationSection(view.reservations.slice(0, 14), "当前活跃预占令牌") +
        (view.waiting_reasons.length > 0
          ? renderWaitingSection(view.waiting_reasons.slice(0, 6), "等待与阻塞条件")
          : `<div class="rw-section muted">当前无全局阻塞条件。</div>`);
    } else if (activeTab === "needs") {
      if (!view.calendar) {
        container.innerHTML = `<div class="rw-section muted">该经典对比场景未开启昼夜排班与生理需求系统。切换至「生物医药研发园区」即可查看 5 位研究员的饱腹/精力/娱乐/如厕四维曲线。</div>`;
      } else {
        container.innerHTML = `<div class="rw-section">
          <div class="rw-section-heading">全员考勤与生理节律概览</div>
          ${view.workers
            .map((w) => {
              const joyPct = w.needs ? Math.round(w.needs.joy / 10) : 100;
              const restPct = w.needs ? Math.round(w.needs.rest / 10) : 100;
              return `<div class="muted" style="display:flex;justify-content:space-between;padding:3px 0;border-bottom:1px solid #262f38;">
                <span><strong>${esc(w.name_zh)}</strong> · ${esc(attendanceLabelZh(w.attendance))}${w.is_slacking ? " <span class='rw-chip rw-chip-warn'>摸鱼</span>" : ""}</span>
                <span class="mono">精${restPct}% 愉${joyPct}%</span>
              </div>`;
            })
            .join("")}
        </div>`;
      }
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
          <span class="k">房间数量</span><span class="mono">${view.map.rooms.length} 个封闭房间</span>
        </div>
        <div class="muted" style="margin-top:6px;">点击地图设备、样品管或顶部研究员头像即可选中；双指拖拽平移，右下切换建造/日程。</div>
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
    } else if (activeTab === "needs") {
      container.innerHTML = `<div class="rw-section muted">样品管无生理需求；请切换到「概览」或跳转查看所属工单与当前设备。</div>`;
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
          ? `<button class="gizmo-btn" data-jump-kind="order" data-jump-id="${esc(ord.id)}" type="button">
              <span class="gizmo-icon">${svgIcon("order", 22)}</span>
              <span class="gizmo-label">查看委托<br/>${esc(ord.order_code)}</span>
            </button>`
          : ""
      }
      ${
        smp.location_kind === "on_station" ||
        smp.location_kind === "stored" ||
        smp.location_kind === "archived"
          ? `<button class="gizmo-btn" data-jump-kind="station" data-jump-id="${esc(smp.holder_id)}" type="button">
              <span class="gizmo-icon">${svgIcon("center", 22)}</span>
              <span class="gizmo-label">定位设备<br/>${esc(smp.holder_id)}</span>
            </button>`
          : `<button class="gizmo-btn" data-jump-kind="worker" data-jump-id="${esc(smp.holder_id)}" type="button">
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

    const room = st.room_id ? view.map.rooms.find((r) => r.room_id === st.room_id) : undefined;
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
    } else if (activeTab === "needs") {
      container.innerHTML = `<div class="rw-section">
        <div class="rw-section-heading">所属房间环境与洁净修正 (RoomStats)</div>
        ${
          room
            ? `<div class="kv-grid">
                <span class="k">所在房间</span><span>${esc(room.name_zh)} (${esc(room.room_id)})</span>
                <span class="k">房间角色</span><span>${esc(roomRoleLabelZh(room.role_kind ?? "general"))}</span>
                <span class="k">洁净评分</span><span class="mono">${room.cleanliness_score ?? 0} / 面积 ${room.tile_count ?? 0} 格</span>
                <span class="k">工效倍率</span><span class="mono"><strong>${(st.work_speed_permille / 1000).toFixed(2)}×</strong></span>
              </div>`
            : `<div class="muted">设备位于开放区或尚未形成气密围合房间（工效倍率 ${(st.work_speed_permille / 1000).toFixed(2)}×）。</div>`
        }
      </div>`;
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
            <span class="k">所在房间</span><span>${room ? `${esc(room.name_zh)} · ${(st.work_speed_permille / 1000).toFixed(2)}×` : `${(st.work_speed_permille / 1000).toFixed(2)}×`}</span>
            <span class="k">输出槽位</span><span>${esc(st.slot_zh)}${PROCESS_STATION_KINDS.has(st.kind) ? (st.slot_kind === "output_ready" ? " [1/1]" : " [0/1]") : ""}</span>
            <span class="k">入口站位</span><span class="mono">(${st.entry_pos.x}, ${st.entry_pos.y})</span>
            <span class="k">当前样品</span><span class="mono">${st.sample_id ? esc(st.sample_id) : "无"}</span>
            <span class="k">占用主体</span><span>${esc(formatAssignmentLabelZh(st.reserved_by))}</span>
            ${st.archive_capacity !== null ? `<span class="k">归档容量</span><span class="mono">${st.archived_count} / ${st.archive_capacity}</span>` : ""}
            ${st.facility_capacity !== null ? `<span class="k">设施席位</span><span class="mono">${st.facility_occupants.length} / ${st.facility_capacity}</span>` : ""}
          </div>
        </div>
        ${
          st.operation_id
            ? `<div class="rw-section">
                <div class="rw-section-heading">当前工序 / 洗消进度</div>
                <div class="kv-grid">
                  <span class="k">剩余耗时</span><span class="mono"><strong>${formatDurationHumanZh(st.operation_remaining_ms ?? 0)}</strong> / ${formatDurationHumanZh(st.operation_total_ms ?? 0)}</span>
                </div>
                <div class="progress-track"><div class="progress-fill-op" style="width:${opPct}%"></div></div>
              </div>`
            : ""
        }
        ${
          st.faulted
            ? `<div class="rw-section">
                <div class="fault-box">
                  <strong>设备故障停机（工序进度已挂起）</strong>
                  <div class="kv-grid" style="margin-top:4px;">
                    <span class="k">故障原因</span><span>${esc(st.fault_reason_zh ?? "未知")}</span>
                    <span class="k">恢复方式</span><span class="mono">${st.fault_repair_remaining_ms !== null ? `剩余 ${formatDurationHumanZh(st.fault_repair_remaining_ms)}` : "需手动修复"}</span>
                  </div>
                  <div class="progress-track"><div class="progress-fill-fault" style="width:100%"></div></div>
                </div>
              </div>`
            : ""
        }
      `;
    }

    if (PROCESS_STATION_KINDS.has(st.kind)) {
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

      if (view.god_mode) {
        gizmosHtml += st.faulted
          ? `<button id="ins-repair-station" class="gizmo-btn gizmo-active" type="button" title="立即修复故障">
              <span class="gizmo-icon">${svgIcon("wrench", 22)}</span>
              <span class="gizmo-label">手动修复</span>
            </button>`
          : `<button id="ins-inject-fault-manual" class="gizmo-btn gizmo-danger" type="button" title="模拟手动故障">
              <span class="gizmo-icon">${svgIcon("alert", 22)}</span>
              <span class="gizmo-label">触发故障</span>
            </button>
            <button id="ins-inject-fault-auto" class="gizmo-btn gizmo-danger" type="button" title="模拟30秒自修故障">
              <span class="gizmo-icon">${svgIcon("timer", 22)}</span>
              <span class="gizmo-label">30s故障</span>
            </button>`;
      }
    } else if (st.kind === "storage" && view.materials[0]) {
      const mat = view.materials[0];
      gizmosHtml += `<button id="ins-quick-restock" data-mat="${esc(mat.material_id)}" class="gizmo-btn gizmo-active" type="button">
        <span class="gizmo-icon">${svgIcon("kit", 22)}</span>
        <span class="gizmo-label">请购补料<br/>+2 ${esc(mat.name_zh.slice(0, 4))}</span>
      </button>`;
    }

    if (view.god_mode && REMOVABLE_STATION_KINDS.has(st.kind)) {
      gizmosHtml += `<button id="ins-demolish-station" class="gizmo-btn gizmo-danger" type="button" title="立即拆除设备">
        <span class="gizmo-icon">${svgIcon("demolish", 22)}</span>
        <span class="gizmo-label">拆除设备</span>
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
    badgeEl.textContent = w.is_slacking
      ? "摸鱼休息中"
      : !w.active
        ? "停领新任务"
        : attendanceLabelZh(w.attendance);
    badgeEl.className = w.is_slacking
      ? "rw-chip rw-chip-warn"
      : w.active
        ? "rw-chip rw-chip-ok"
        : "rw-chip rw-chip-warn";

    const mats = Object.entries(w.carried_materials)
      .map(([k, v]) => `${k}×${v}`)
      .join(", ");
    const res = view.reservations.filter((r) => r.worker_id === w.id || r.target_id === w.id);
    const workerCats = activeWorkerCategories(view);
    const curRoom = view.map.rooms.find(
      (r) =>
        (r.cells && r.cells.some((c) => c.x === w.pos.x && c.y === w.pos.y)) ||
        (w.pos.x >= r.x && w.pos.x < r.x + r.width && w.pos.y >= r.y && w.pos.y < r.y + r.height)
    );

    if (activeTab === "reservations") {
      container.innerHTML = renderReservationSection(res, "人员持有预占 (Pre-Toil)");
    } else if (activeTab === "needs") {
      container.innerHTML =
        (w.needs
          ? renderNeedsPanel(w.needs)
          : `<div class="rw-section muted">当前场景未配置昼夜生理节律与需求衰减。</div>`) +
        `<div class="rw-section">
          <div class="kv-grid">
            <span class="k">班次排期</span><span>${esc(w.shift_label_zh ?? "常规全天")}</span>
            <span class="k">当前考勤</span><span>${esc(attendanceLabelZh(w.attendance))}</span>
            <span class="k">所在房间</span><span>${curRoom ? `${esc(curRoom.name_zh)} (${((curRoom.work_speed_permille ?? 1000) / 1000).toFixed(2)}×)` : "走廊 / 户外"}</span>
          </div>
        </div>`;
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
            <span class="k">考勤状态</span><span>${esc(attendanceLabelZh(w.attendance))}${w.shift_label_zh ? ` · ${esc(w.shift_label_zh)}` : ""}</span>
            <span class="k">接单状态</span><span>${w.active ? "正常接新任务" : "停领新任务（安全收尾中）"}</span>
            <span class="k">当前位置</span><span class="mono">(${w.pos.x}, ${w.pos.y}) · ${esc(w.id)}</span>
            <span class="k">当前 Toil</span><span>${esc(w.step_zh ?? "空闲待命")}</span>
            <span class="k">携带样品</span><span class="mono">${w.carried_sample ? esc(w.carried_sample) : "无"}</span>
            <span class="k">携带耗材</span><span class="mono">${mats ? esc(mats) : "无"}</span>
            <span class="k">携带工具</span><span class="mono">${w.carried_tool ? esc(w.carried_tool) : "无"}</span>
          </div>
        </div>
        <div class="rw-section">
          <div class="rw-section-heading">工作偏好 (左键 1→2→3→4→空 · 右键 反向)</div>
          <div class="kv-grid">
            ${workerCats
              .map((cat) => {
                const val = w.preferences[cat.key] ?? 0;
                return `<span class="k">${cat.label}</span>
                  <span>
                    <button type="button" class="work-prio-btn work-prio-${val} ins-pref-btn" data-cat="${cat.key}" data-cur="${val}" title="左键 1→2→3→4→空，右键 空→4→3→2→1">${val === 0 ? "" : val}</button>
                  </span>`;
              })
              .join("")}
          </div>
        </div>
      `;
    }

    const canRemoveWorker =
      view.god_mode &&
      (view.affordances?.entity_affordances?.[w.id]?.some(
        (a) => a.action_key === "remove_worker" && a.allowed
      ) ??
        view.workers.length > 1);

    gizmosHtml = `
      <button id="ins-toggle-worker" data-active="${w.active ? "false" : "true"}" class="gizmo-btn ${w.active ? "gizmo-warn" : "gizmo-active"}" type="button">
        <span class="gizmo-icon">${svgIcon(w.active ? "pause" : "play", 22)}</span>
        <span class="gizmo-label">${w.active ? "停领新任务" : "恢复接单"}</span>
      </button>
      ${
        w.is_slacking
          ? `<button id="ins-nudge-worker" class="gizmo-btn gizmo-warn" type="button">
              <span class="gizmo-icon">${svgIcon("nudge", 22)}</span>
              <span class="gizmo-label">督促返岗<br/>Nudge</span>
            </button>`
          : ""
      }
      ${
        w.carried_sample
          ? `<button class="gizmo-btn" data-jump-kind="sample" data-jump-id="${esc(w.carried_sample)}" type="button">
              <span class="gizmo-icon">${svgIcon("vial", 22)}</span>
              <span class="gizmo-label">查看样品<br/>${esc(w.carried_sample)}</span>
            </button>`
          : ""
      }
      ${
        canRemoveWorker
          ? `<button id="ins-remove-worker" class="gizmo-btn gizmo-danger" type="button" title="移除该研究员">
              <span class="gizmo-icon">${svgIcon("demolish", 22)}</span>
              <span class="gizmo-label">调离人员</span>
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
    } else if (activeTab === "needs") {
      container.innerHTML = `<div class="rw-section muted">清洁工具无生理需求状态。</div>`;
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
    } else if (activeTab === "needs") {
      container.innerHTML = `<div class="rw-section muted">实验委托单无生理需求；请前往「概览」或「预占与等待」。</div>`;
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
            <span class="k">优先级</span><span class="rw-seg-group" id="ins-order-priority">
              ${(
                [
                  { k: "urgent", l: "紧急" },
                  { k: "high", l: "高" },
                  { k: "normal", l: "普通" },
                  { k: "low", l: "低" }
                ] as const
              )
                .map(
                  (p) =>
                    `<button type="button" class="rw-seg-btn ${ord.priority === p.k ? "active" : ""}" data-order-prio="${p.k}" ${ord.completed ? "disabled" : ""}>${p.l}</button>`
                )
                .join("")}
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
    gizmoEl.querySelector("#ins-demolish-station")?.addEventListener("click", () => {
      onCommand({ kind: "demolish_station", station_id: selected.id });
    });
  } else if (selected.kind === "worker") {
    gizmoEl.querySelector("#ins-toggle-worker")?.addEventListener("click", (ev) => {
      const active = (ev.currentTarget as HTMLElement).dataset.active === "true";
      onCommand({ kind: "set_worker_active", worker_id: selected.id, active });
    });
    gizmoEl.querySelector("#ins-nudge-worker")?.addEventListener("click", () => {
      onCommand({ kind: "nudge_worker", worker_id: selected.id });
    });
    gizmoEl.querySelector("#ins-remove-worker")?.addEventListener("click", () => {
      onCommand({ kind: "remove_worker", worker_id: selected.id });
    });
    container.querySelectorAll<HTMLButtonElement>(".ins-pref-btn").forEach((btn) => {
      const nextLeft = (cur: number): number => (cur === 0 ? 1 : cur >= 4 ? 0 : cur + 1);
      const nextRight = (cur: number): number => (cur === 0 ? 4 : cur <= 1 ? 0 : cur - 1);
      btn.addEventListener("click", () => {
        const category = btn.dataset.cat as WorkCategory;
        const cur = Number(btn.dataset.cur ?? "0");
        onCommand({
          kind: "set_worker_preference",
          worker_id: selected.id,
          category,
          rank: nextLeft(cur)
        });
      });
      btn.addEventListener("contextmenu", (ev) => {
        ev.preventDefault();
        const category = btn.dataset.cat as WorkCategory;
        const cur = Number(btn.dataset.cur ?? "0");
        onCommand({
          kind: "set_worker_preference",
          worker_id: selected.id,
          category,
          rank: nextRight(cur)
        });
      });
    });
  } else if (selected.kind === "tool") {
    gizmoEl.querySelector("#ins-toggle-tool")?.addEventListener("click", (ev) => {
      const accepting = (ev.currentTarget as HTMLElement).dataset.accepting === "true";
      onCommand({ kind: "set_tool_accepting", tool_id: selected.id, accepting });
    });
  } else if (selected.kind === "order") {
    container.querySelectorAll<HTMLButtonElement>("[data-order-prio]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const priority = btn.dataset.orderPrio as OrderPriority;
        onCommand({ kind: "set_order_priority", order_id: selected.id, priority });
      });
    });
    gizmoEl.querySelector("#ins-cancel-order")?.addEventListener("click", () => {
      onCommand({ kind: "cancel_order", order_id: selected.id });
    });
  }
}
