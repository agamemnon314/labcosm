import { svgIcon } from "./icons.js";
import type {
  AutoRestockRule,
  BacklogStandbyRule,
  DirtyCleaningBoostRule,
  SimCommand,
  StandingPolicySet,
  StationKind,
  WorldView
} from "./world-client.js";

interface NormalizedStandingPolicySet {
  auto_restock: AutoRestockRule[];
  backlog_standby: BacklogStandbyRule[];
  dirty_cleaning_boost: DirtyCleaningBoostRule;
}

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function defaultPolicyDraft(view: WorldView): NormalizedStandingPolicySet {
  const cur: StandingPolicySet = view.standing_policies ?? {};
  const curAutoRestock = cur.auto_restock ?? [];
  const curBacklogStandby = cur.backlog_standby ?? [];
  const matRules: AutoRestockRule[] = view.materials.map((m) => {
    const existing = curAutoRestock.find((r) => r.material_id === m.material_id);
    if (existing) return { ...existing };
    return {
      material_id: m.material_id,
      enabled: false,
      trigger_at_or_below: 2,
      order_qty: 4,
      lead_time_ms: 0,
      max_pending: 2
    };
  });

  const multiKinds: StationKind[] = [];
  const counts = new Map<StationKind, number>();
  for (const st of view.stations) {
    if (
      st.kind === "buffer_prep" ||
      st.kind === "prep" ||
      st.kind === "centrifuge" ||
      st.kind === "chromatography" ||
      st.kind === "tff" ||
      st.kind === "analytics"
    ) {
      counts.set(st.kind, (counts.get(st.kind) ?? 0) + 1);
    }
  }
  for (const [k, c] of counts.entries()) {
    if (c >= 2 || view.stations.some((s) => s.kind === k && s.availability === "standby")) {
      multiKinds.push(k);
    }
  }

  const standbyRules: BacklogStandbyRule[] = multiKinds.map((kind) => {
    const existing = curBacklogStandby.find((r) => r.station_kind === kind);
    if (existing) return { ...existing };
    return {
      station_kind: kind,
      enabled: false,
      activate_at_backlog: 2,
      drain_at_or_below: 0
    };
  });

  return {
    auto_restock: matRules,
    backlog_standby: standbyRules,
    dirty_cleaning_boost: {
      enabled: Boolean(cur.dirty_cleaning_boost?.enabled),
      trigger_dirty_count: cur.dirty_cleaning_boost?.trigger_dirty_count || 2
    }
  };
}

function stationKindLabel(kind: StationKind): string {
  switch (kind) {
    case "buffer_prep":
      return "配液安全柜";
    case "prep":
      return "样品制备台";
    case "centrifuge":
      return "高速离心机";
    case "chromatography":
      return "层析系统";
    case "tff":
      return "超滤系统";
    case "analytics":
      return "分析仪";
    default:
      return kind;
  }
}

export function renderPoliciesDrawer(
  body: HTMLElement,
  view: WorldView,
  onCommand: (cmd: SimCommand) => void
): void {
  const sc = view.scorecard;
  const draft = defaultPolicyDraft(view);
  const pendingTotal = Object.values(view.pending_deliveries ?? {}).reduce((a, b) => a + b, 0);

  body.innerHTML = `
    <div class="drawer-columns">
      <div class="rw-panel-block">
        <h4>人机同权净运营计分卡 (Agent Scorecard)</h4>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:8px;">
          ${
            sc.god_mode_tainted
              ? `<span class="rw-chip rw-chip-warn">导演沙盒干预局 (God Mode Tainted)</span>`
              : `<span class="rw-chip rw-chip-ok">纯净运营模式 (Pure Policy · 人机同权基准)</span>`
          }
          <span class="muted mono">在途请购单: ${pendingTotal}</span>
        </div>
        <div class="kv-grid">
          <span class="k">委托完成</span><span class="mono"><strong>${sc.completed_orders} / ${sc.total_orders}</strong> (阻塞 ${sc.blocked_orders})</span>
          <span class="k">平均交付</span><span class="mono">${sc.mean_completed_cycle_ms !== null ? `${Math.round(sc.mean_completed_cycle_ms / 1000)} s` : "-"}</span>
          <span class="k">员工摸鱼</span><span class="mono">${sc.total_worker_slack_count} 次</span>
          <span class="k">待洁台数</span><span class="mono">${sc.pending_dirty_stations} 台</span>
        </div>
        <div class="action-row" style="margin-top:10px;">
          <button id="pol-btn-preset" class="rw-btn rw-btn-primary" type="button">
            ${svgIcon("policy", 13)}<span>一键启用全自动防断料与扩能策略</span>
          </button>
        </div>
        <p class="muted" style="margin:8px 0 0 0;font-size:10.5px;">
          此处的常驻策略在纯运营模式及 CLI AI 智能体会话中完全同权可用，会在每次调度边界按确定性规则自动触发执行。
        </p>
      </div>

      <div class="rw-panel-block">
        <h4>声明式常驻策略规则 (Standing Policies · 借鉴 RimWorld Policy/Bill)</h4>
        <div class="rw-section-heading">1. 安全库存自动请购 (Auto-Restock)</div>
        ${
          draft.auto_restock.length === 0
            ? `<div class="muted">当前场景无耗材品类。</div>`
            : `<table class="data-table" style="margin-bottom:8px;">
                <thead><tr><th>物料</th><th>开关</th><th>触发 &lt;=</th><th>请购 +</th><th>交期(s)</th></tr></thead>
                <tbody>
                  ${draft.auto_restock
                    .map((r, idx) => {
                      const mat = view.materials.find((m) => m.material_id === r.material_id);
                      return `<tr>
                        <td>${esc(mat?.name_zh ?? r.material_id)}<br/><small class="muted mono">余 ${mat?.shelf_reservable ?? 0}</small></td>
                        <td>
                          <button type="button" class="rw-seg-btn pol-restock-toggle ${r.enabled ? "active" : ""}" data-idx="${idx}">
                            ${r.enabled ? "启用" : "停用"}
                          </button>
                        </td>
                        <td><input class="rw-input mono pol-restock-trig" data-idx="${idx}" type="number" min="0" value="${r.trigger_at_or_below}" style="width:52px;"/></td>
                        <td><input class="rw-input mono pol-restock-qty" data-idx="${idx}" type="number" min="1" value="${r.order_qty}" style="width:52px;"/></td>
                        <td><input class="rw-input mono pol-restock-lead" data-idx="${idx}" type="number" min="0" value="${Math.round(r.lead_time_ms / 1000)}" style="width:52px;"/></td>
                      </tr>`;
                    })
                    .join("")}
                </tbody>
              </table>`
        }

        <div class="rw-section-heading">2. 工序积压备用机自动启停 (Backlog Standby)</div>
        ${
          draft.backlog_standby.length === 0
            ? `<div class="muted" style="margin-bottom:8px;">当前无多机备用工艺节点。</div>`
            : `<table class="data-table" style="margin-bottom:8px;">
                <thead><tr><th>设备类</th><th>开关</th><th>积压唤醒 &gt;=</th><th>空闲停接 &lt;=</th></tr></thead>
                <tbody>
                  ${draft.backlog_standby
                    .map(
                      (r, idx) => `<tr>
                        <td>${esc(stationKindLabel(r.station_kind))}</td>
                        <td>
                          <button type="button" class="rw-seg-btn pol-standby-toggle ${r.enabled ? "active" : ""}" data-idx="${idx}">
                            ${r.enabled ? "启用" : "停用"}
                          </button>
                        </td>
                        <td><input class="rw-input mono pol-sb-act" data-idx="${idx}" type="number" min="1" value="${r.activate_at_backlog}" style="width:54px;"/></td>
                        <td><input class="rw-input mono pol-sb-drain" data-idx="${idx}" type="number" min="0" value="${r.drain_at_or_below}" style="width:54px;"/></td>
                      </tr>`
                    )
                    .join("")}
                </tbody>
              </table>`
        }

        <div class="action-row" style="justify-content:space-between;align-items:center;">
          <div style="display:flex;align-items:center;gap:6px;">
            <span class="muted">脏台积压清洁优先:</span>
            <button type="button" id="pol-clean-toggle" class="rw-seg-btn ${draft.dirty_cleaning_boost.enabled ? "active" : ""}">
              ${draft.dirty_cleaning_boost.enabled ? "启用" : "停用"}
            </button>
            <input id="pol-clean-cnt" class="rw-input mono" type="number" min="1" value="${draft.dirty_cleaning_boost.trigger_dirty_count}" style="width:48px;" title="触发待洁设备台数"/>
          </div>
          <button id="pol-btn-save" class="rw-btn rw-btn-primary" type="button">保存并生效策略</button>
        </div>
      </div>
    </div>
  `;

  body.querySelectorAll<HTMLButtonElement>(".pol-restock-toggle").forEach((btn) => {
    btn.addEventListener("click", () => {
      const i = Number(btn.dataset.idx);
      const r = draft.auto_restock[i];
      if (!r) return;
      r.enabled = !r.enabled;
      btn.classList.toggle("active", r.enabled);
      btn.textContent = r.enabled ? "启用" : "停用";
    });
  });

  body.querySelectorAll<HTMLButtonElement>(".pol-standby-toggle").forEach((btn) => {
    btn.addEventListener("click", () => {
      const i = Number(btn.dataset.idx);
      const r = draft.backlog_standby[i];
      if (!r) return;
      r.enabled = !r.enabled;
      btn.classList.toggle("active", r.enabled);
      btn.textContent = r.enabled ? "启用" : "停用";
    });
  });

  const cleanBtn = body.querySelector<HTMLButtonElement>("#pol-clean-toggle");
  cleanBtn?.addEventListener("click", () => {
    draft.dirty_cleaning_boost.enabled = !draft.dirty_cleaning_boost.enabled;
    cleanBtn.classList.toggle("active", draft.dirty_cleaning_boost.enabled);
    cleanBtn.textContent = draft.dirty_cleaning_boost.enabled ? "启用" : "停用";
  });

  body.querySelector("#pol-btn-save")?.addEventListener("click", () => {
    body.querySelectorAll<HTMLInputElement>(".pol-restock-trig").forEach((el) => {
      const i = Number(el.dataset.idx);
      if (draft.auto_restock[i]) draft.auto_restock[i]!.trigger_at_or_below = Math.max(0, Number(el.value) || 0);
    });
    body.querySelectorAll<HTMLInputElement>(".pol-restock-qty").forEach((el) => {
      const i = Number(el.dataset.idx);
      if (draft.auto_restock[i]) draft.auto_restock[i]!.order_qty = Math.max(1, Number(el.value) || 1);
    });
    body.querySelectorAll<HTMLInputElement>(".pol-restock-lead").forEach((el) => {
      const i = Number(el.dataset.idx);
      if (draft.auto_restock[i]) draft.auto_restock[i]!.lead_time_ms = Math.max(0, Number(el.value) || 0) * 1000;
    });
    body.querySelectorAll<HTMLInputElement>(".pol-sb-act").forEach((el) => {
      const i = Number(el.dataset.idx);
      if (draft.backlog_standby[i]) draft.backlog_standby[i]!.activate_at_backlog = Math.max(1, Number(el.value) || 1);
    });
    body.querySelectorAll<HTMLInputElement>(".pol-sb-drain").forEach((el) => {
      const i = Number(el.dataset.idx);
      if (draft.backlog_standby[i]) draft.backlog_standby[i]!.drain_at_or_below = Math.max(0, Number(el.value) || 0);
    });
    const cleanCntEl = body.querySelector<HTMLInputElement>("#pol-clean-cnt");
    if (cleanCntEl) {
      draft.dirty_cleaning_boost.trigger_dirty_count = Math.max(1, Number(cleanCntEl.value) || 1);
    }
    onCommand({ kind: "set_standing_policies", policies: draft });
  });

  body.querySelector("#pol-btn-preset")?.addEventListener("click", () => {
    for (const r of draft.auto_restock) {
      r.enabled = true;
      r.trigger_at_or_below = Math.max(2, r.trigger_at_or_below);
      r.order_qty = Math.max(4, r.order_qty);
    }
    for (const r of draft.backlog_standby) {
      r.enabled = true;
      r.activate_at_backlog = 1;
      r.drain_at_or_below = 0;
    }
    draft.dirty_cleaning_boost.enabled = true;
    draft.dirty_cleaning_boost.trigger_dirty_count = 1;
    onCommand({ kind: "set_standing_policies", policies: draft });
  });
}
