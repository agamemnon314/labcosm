import { svgIcon } from "./icons.js";
import type {
  InitialOrderDef,
  OrderPriority,
  Orientation,
  RecipeDef,
  ScenarioData,
  ScheduledIncidentDef,
  StationAvailability,
  StationDef,
  StationKind,
  StationView,
  TimeAssignment,
  WorkCategory,
  WorkerDef,
  WorkerView,
  WorldView
} from "./world-client.js";

export interface BuiltinScenarioMeta {
  id: string;
  title_zh: string;
  subtitle_zh: string;
}

export const BUILTIN_SCENARIOS: BuiltinScenarioMeta[] = [
  { id: "pd_campus_v3", title_zh: "生物医药研发园区", subtitle_zh: "42×24 完整园区 · 5 人跨班次考勤 · 6 步单抗工艺" },
  { id: "pd_baseline", title_zh: "标准 PD 工艺室", subtitle_zh: "31×20 经典六室布局 · 3 人小组 · 6 份委托基线" },
  { id: "blocked_analysis", title_zh: "下游分析阻塞演练", subtitle_zh: "分析仪停机致上游满槽背压 · 排查与疏通对照" },
  { id: "fault_recovery", title_zh: "设备突发故障演练", subtitle_zh: "层析运行中故障停机 · 抢修恢复与工时继承" },
  { id: "cleaning_contention", title_zh: "共享洗消竞争演练", subtitle_zh: "多台设备争抢单一清洁套件 · 洗消瓶颈调控" },
  { id: "analysis_capacity_controlled", title_zh: "双分析仪扩容对照", subtitle_zh: "主备分析仪启停控制 · 并行通量收益对比" },
  { id: "single_order", title_zh: "单批次全流程验证", subtitle_zh: "单人单样品标准工艺基准 · 精确时序核验" }
];

export interface CustomScenarioEntry {
  id: string;
  name_zh: string;
  saved_at: string;
  json: string;
}

const CUSTOM_SCENARIO_KEY = "pd_world_custom_scenarios_v1";

export function loadCustomScenarios(): CustomScenarioEntry[] {
  try {
    const raw = window.localStorage.getItem(CUSTOM_SCENARIO_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as CustomScenarioEntry[]) : [];
  } catch {
    return [];
  }
}

export function saveCustomScenario(data: ScenarioData): CustomScenarioEntry[] {
  const list = loadCustomScenarios().filter((e) => e.id !== data.scenario_id);
  const entry: CustomScenarioEntry = {
    id: data.scenario_id,
    name_zh: data.name_zh || data.scenario_id,
    saved_at: new Date().toISOString().slice(0, 16).replace("T", " "),
    json: JSON.stringify(data)
  };
  const next = [entry, ...list].slice(0, 16);
  try {
    window.localStorage.setItem(CUSTOM_SCENARIO_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota issues gracefully.
  }
  return next;
}

export function deleteCustomScenario(id: string): CustomScenarioEntry[] {
  const next = loadCustomScenarios().filter((e) => e.id !== id);
  try {
    window.localStorage.setItem(CUSTOM_SCENARIO_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage errors gracefully.
  }
  return next;
}

export function stationKindLabelZh(kind: StationKind): string {
  switch (kind) {
    case "storage":
      return "冷链物料库";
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
      return "UPLC 分析仪";
    case "archive":
      return "超低温留样柜";
    case "tool_dock":
      return "CIP 洗消站";
    case "campus_gate":
      return "园区门禁";
    case "timeclock":
      return "考勤打卡机";
    case "cafeteria":
      return "员工餐厅";
    case "lounge":
      return "咖啡休息角";
    case "restroom":
      return "独立卫生间";
  }
}

export function availabilityLabelZh(av: StationAvailability): string {
  switch (av) {
    case "active":
      return "就绪运行";
    case "standby":
      return "冷备待命";
    case "draining":
      return "排空停接";
  }
}

export function priorityLabelZh(p: OrderPriority): string {
  switch (p) {
    case "low":
      return "低优";
    case "normal":
      return "常规";
    case "high":
      return "高优";
    case "urgent":
      return "加急";
  }
}

export function formatDurationHumanZh(ms: number): string {
  const sec = Math.max(0, Math.round(ms / 1000));
  if (sec < 60) return `${sec} 秒`;
  const min = Math.floor(sec / 60);
  const rem = sec % 60;
  return rem === 0 ? `${min} 分钟` : `${min} 分 ${rem} 秒`;
}

export function formatAssignmentLabelZh(raw: string | null): string {
  if (!raw) return "无";
  const m = raw.match(/AssignmentId\((\d+)\)/);
  if (m) return `派工单 #${m[1]}`;
  return raw;
}

export function detectStationOrientation(st: StationDef): Orientation {
  if (st.footprint.length === 0) return "south";
  let minX = st.footprint[0]!.x;
  let maxX = minX;
  let minY = st.footprint[0]!.y;
  let maxY = minY;
  for (const p of st.footprint) {
    if (p.x < minX) minX = p.x;
    if (p.x > maxX) maxX = p.x;
    if (p.y < minY) minY = p.y;
    if (p.y > maxY) maxY = p.y;
  }
  if (st.entry_pos.y < minY) return "north";
  if (st.entry_pos.y > maxY) return "south";
  if (st.entry_pos.x > maxX) return "east";
  if (st.entry_pos.x < minX) return "west";
  return "south";
}

export interface OrderBatch {
  recipe_id: string;
  priority: OrderPriority;
  count: number;
}

export function groupOrdersIntoBatches(orders: InitialOrderDef[]): OrderBatch[] {
  const map = new Map<string, OrderBatch>();
  for (const o of orders) {
    const key = `${o.recipe_id}::${o.priority}`;
    const existing = map.get(key);
    if (existing) {
      existing.count += 1;
    } else {
      map.set(key, { recipe_id: o.recipe_id, priority: o.priority, count: 1 });
    }
  }
  return [...map.values()];
}

export function materializeOrderBatches(batches: OrderBatch[]): InitialOrderDef[] {
  const out: InitialOrderDef[] = [];
  let seq = 1;
  for (const b of batches) {
    for (let i = 0; i < b.count; i++) {
      out.push({
        order_code: `ORD-${String(seq).padStart(3, "0")}`,
        recipe_id: b.recipe_id,
        priority: b.priority
      });
      seq += 1;
    }
  }
  return out;
}

export const ALL_WORK_CATEGORIES_ZH: Array<{ k: WorkCategory; l: string }> = [
  { k: "buffer_prep", l: "配液制备" },
  { k: "prep", l: "样品制备" },
  { k: "centrifuge", l: "离心澄清" },
  { k: "chromatography", l: "层析纯化" },
  { k: "tff", l: "超滤换液" },
  { k: "analytics", l: "分析检测" },
  { k: "archive", l: "留样归档" },
  { k: "cleaning", l: "设备洗消" }
];

export const SHIFT_TEMPLATES: Array<{
  id: string;
  label_zh: string;
  hours: TimeAssignment[];
}> = [
  {
    id: "early",
    label_zh: "早班 (08-17)",
    hours: Array.from({ length: 24 }, (_, h) =>
      h < 7 ? "sleep" : h >= 8 && h < 12 ? "work" : h === 12 ? "joy" : h >= 13 && h < 17 ? "work" : h >= 17 && h < 22 ? "anything" : "sleep"
    )
  },
  {
    id: "mid",
    label_zh: "中班 (12-21)",
    hours: Array.from({ length: 24 }, (_, h) =>
      h < 9 ? "sleep" : h >= 12 && h < 16 ? "work" : h === 16 ? "joy" : h >= 17 && h < 21 ? "work" : h >= 21 ? "anything" : "anything"
    )
  },
  {
    id: "late",
    label_zh: "晚班 (16-01)",
    hours: Array.from({ length: 24 }, (_, h) =>
      h >= 2 && h < 11 ? "sleep" : h >= 16 && h < 20 ? "work" : h === 20 ? "joy" : h >= 21 || h === 0 ? "work" : "anything"
    )
  },
  {
    id: "flex",
    label_zh: "机动全时",
    hours: Array.from({ length: 24 }, (_, h) =>
      h < 6 || h >= 23 ? "sleep" : h >= 8 && h < 20 ? "work" : "anything"
    )
  }
];

const RANDOM_SURNAMES = ["林", "陈", "沈", "苏", "许", "顾", "周", "顾", "叶", "温", "唐", "陆", "韩", "傅"];
const RANDOM_GIVEN = ["然", "澄", "墨", "微", "言", "知", "清", "衡", "岚", "宁", "轩", "遥", "安", "行"];

export function randomChineseResearcherName(usedNames: Set<string>): string {
  for (let i = 0; i < 40; i++) {
    const s = RANDOM_SURNAMES[Math.floor(Math.random() * RANDOM_SURNAMES.length)]!;
    const g = RANDOM_GIVEN[Math.floor(Math.random() * RANDOM_GIVEN.length)]!;
    const candidate = `${s}${g}`;
    if (!usedNames.has(candidate)) return candidate;
  }
  return `研究员 ${usedNames.size + 1}`;
}

export function createRandomWorker(draft: ScenarioData, idxSeed?: number): WorkerDef {
  const usedNames = new Set(draft.workers.map((w) => w.name_zh));
  const usedIds = new Set(draft.workers.map((w) => w.id));
  const num = (idxSeed ?? draft.workers.length) + 1;
  let id = `w-staff-${num}`;
  while (usedIds.has(id)) id = `w-staff-${Math.floor(Math.random() * 9000) + 100}`;

  const anchor =
    draft.stations.find((s) => s.kind === "timeclock")?.entry_pos ??
    draft.stations.find((s) => s.kind === "storage")?.entry_pos ??
    draft.workers[0]?.start_pos ?? { x: 4, y: 4 };

  const shift = SHIFT_TEMPLATES[num % SHIFT_TEMPLATES.length]!;
  const prefs: Partial<Record<WorkCategory, number>> = {
    buffer_prep: Math.random() > 0.25 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    prep: Math.random() > 0.2 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    centrifuge: Math.random() > 0.3 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    chromatography: Math.random() > 0.25 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    tff: Math.random() > 0.35 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    analytics: Math.random() > 0.3 ? ((Math.floor(Math.random() * 3) + 1) as number) : 0,
    archive: ((Math.floor(Math.random() * 3) + 2) as number),
    cleaning: ((Math.floor(Math.random() * 3) + 1) as number)
  };
  // Ensure at least 3 capabilities
  if (Object.values(prefs).filter((v) => (v ?? 0) > 0).length < 3) {
    prefs.prep = 1;
    prefs.chromatography = 2;
    prefs.cleaning = 2;
  }

  return {
    id,
    name_zh: randomChineseResearcherName(usedNames),
    start_pos: { ...anchor },
    walk_ms_per_tile: [800, 1000, 1150][Math.floor(Math.random() * 3)]!,
    initially_active: true,
    preferences: prefs,
    initial_schedule: [...shift.hours],
    shift_label_zh: shift.label_zh.split(" ")[0] ?? "机动班"
  };
}

export type StorytellerPresetId = "linmo" | "zhoulan" | "chengong" | "sandbox";

export interface StorytellerPresetDef {
  id: StorytellerPresetId;
  name_zh: string;
  subtitle_zh: string;
  summary_zh: string;
  lead_time_ms: number;
  policy_mode: "none" | "restock_only" | "full_auto";
  starts_god_mode: boolean;
}

export const STORYTELLER_PRESETS: StorytellerPresetDef[] = [
  {
    id: "linmo",
    name_zh: "林墨 · 标准稳态验证",
    subtitle_zh: "平稳基线 · 无突发事故",
    summary_zh: "严格按照标准作业规程（SOP）有序推进实验，无预定设备故障与临时插单，适合工艺通量验证与受控对标。",
    lead_time_ms: 0,
    policy_mode: "none",
    starts_god_mode: false
  },
  {
    id: "zhoulan",
    name_zh: "周岚 · 临床申报冲刺",
    subtitle_zh: "15秒采购交期 · 急单增援",
    summary_zh: "耗材请购存在 15 秒冷链配送交期，开局第 6 分钟临床项目组将紧急插单，建议配合安全库存预警采购条例。",
    lead_time_ms: 15_000,
    policy_mode: "restock_only",
    starts_god_mode: false
  },
  {
    id: "chengong",
    name_zh: "陈工 · 老旧产线大考",
    subtitle_zh: "高负荷故障考验 · 启用自动扩能",
    summary_zh: "连续高通量运行下关键纯化/分析设备将发生中途故障与脏污积压，必须及时唤醒备用机组与指派 CIP 洗消。",
    lead_time_ms: 15_000,
    policy_mode: "full_auto",
    starts_god_mode: false
  },
  {
    id: "sandbox",
    name_zh: "自由沙盒 · 实验室总工",
    subtitle_zh: "开局解锁即时扩建与物资空投",
    summary_zh: "开局即进入开发者导演视角，随时现场增建房室、调整设备布局、增派团队成员或触发故障极限测试（沙盒模式）。",
    lead_time_ms: 0,
    policy_mode: "none",
    starts_god_mode: true
  }
];

export function storytellerEmblemSvg(id: StorytellerPresetId): string {
  const stroke =
    id === "linmo" ? "#60a5fa" : id === "zhoulan" ? "#f59e0b" : id === "chengong" ? "#f87171" : "#a78bfa";
  const inner =
    id === "linmo"
      ? `<circle cx="24" cy="24" r="14" stroke="${stroke}" stroke-width="2" fill="#172433"/><path d="M17 25l5 5 10-11" stroke="#93c5fd" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>`
      : id === "zhoulan"
        ? `<polygon points="24,6 40,16 40,34 24,42 8,34 8,16" stroke="${stroke}" stroke-width="2" fill="#2a1f10"/><path d="M24 14v11l7 4" stroke="#fcd34d" stroke-width="2.4" stroke-linecap="round"/>`
        : id === "chengong"
          ? `<rect x="8" y="8" width="32" height="32" rx="4" stroke="${stroke}" stroke-width="2" fill="#2d1414"/><path d="M24 14v12M24 31v3" stroke="#fca5a5" stroke-width="2.8" stroke-linecap="round"/>`
          : `<polygon points="24,7 39,24 24,41 9,24" stroke="${stroke}" stroke-width="2" fill="#221933"/><circle cx="24" cy="24" r="5" fill="#ddd6fe"/>`;
  return `<svg width="44" height="44" viewBox="0 0 48 48" fill="none" xmlns="http://www.w3.org/2000/svg">${inner}</svg>`;
}

export function buildStandingPoliciesForMode(
  draft: ScenarioData,
  mode: "none" | "restock_only" | "full_auto",
  leadTimeMs: number
): ScenarioData["standing_policies"] {
  if (mode === "none") {
    return { auto_restock: [], backlog_standby: [], dirty_cleaning_boost: { enabled: false, trigger_dirty_count: 2 } };
  }
  const autoRestock = draft.materials.map((m) => ({
    material_id: m.id,
    enabled: true,
    trigger_at_or_below: 2,
    order_qty: 4,
    lead_time_ms: leadTimeMs,
    max_pending: 2
  }));
  if (mode === "restock_only") {
    return {
      auto_restock: autoRestock,
      backlog_standby: [],
      dirty_cleaning_boost: { enabled: false, trigger_dirty_count: 2 }
    };
  }
  const counts = new Map<StationKind, number>();
  for (const s of draft.stations) counts.set(s.kind, (counts.get(s.kind) ?? 0) + 1);
  const standbyKinds = (["buffer_prep", "prep", "centrifuge", "chromatography", "tff", "analytics"] as StationKind[]).filter(
    (k) => (counts.get(k) ?? 0) >= 2 || draft.stations.some((s) => s.kind === k && s.initial_availability === "standby")
  );
  return {
    auto_restock: autoRestock,
    backlog_standby: standbyKinds.map((station_kind) => ({
      station_kind,
      enabled: true,
      activate_at_backlog: 1,
      drain_at_or_below: 0
    })),
    dirty_cleaning_boost: { enabled: true, trigger_dirty_count: 1 }
  };
}

export function incidentSummaryZh(inc: ScheduledIncidentDef, stations: StationDef[], materials: ScenarioData["materials"]): string {
  const minStr = formatDurationHumanZh(inc.at_ms);
  if (inc.kind === "inject_station_fault") {
    const stName = stations.find((s) => s.id === inc.station_id)?.name_zh ?? inc.station_id;
    const repair = inc.auto_repair_after_ms
      ? `${formatDurationHumanZh(inc.auto_repair_after_ms)}后自动修复`
      : "需人工抢修";
    return `开局后 ${minStr} · ${stName} 突发故障（${repair}）`;
  }
  if (inc.kind === "arrive_order") {
    return `开局后 ${minStr} · 临床急单 ${inc.order_code}（${priorityLabelZh(inc.priority)}）`;
  }
  const matName = materials.find((m) => m.id === inc.material_id)?.name_zh ?? inc.material_id;
  return `开局后 ${minStr} · 冷链补给到货 ${matName} ×${inc.quantity}`;
}

export function applyStorytellerPreset(draft: ScenarioData, presetId: StorytellerPresetId): void {
  const preset = STORYTELLER_PRESETS.find((p) => p.id === presetId) ?? STORYTELLER_PRESETS[0]!;
  draft.procurement_lead_time_ms = preset.lead_time_ms > 0 ? preset.lead_time_ms : null;
  draft.standing_policies = buildStandingPoliciesForMode(draft, preset.policy_mode, preset.lead_time_ms);

  const incidents: ScheduledIncidentDef[] = [];
  if (presetId === "zhoulan") {
    const recId = draft.recipes[0]?.id;
    if (recId) {
      incidents.push({
        kind: "arrive_order",
        at_ms: 360_000,
        order_code: `EMG-01`,
        recipe_id: recId,
        priority: "urgent"
      });
    }
    const matId = draft.materials[0]?.id;
    if (matId) {
      incidents.push({
        kind: "supply_delivery",
        at_ms: 420_000,
        material_id: matId,
        quantity: 6
      });
    }
  } else if (presetId === "chengong") {
    const targetSt =
      draft.stations.find((s) => s.kind === "analytics" && s.initial_availability === "active") ??
      draft.stations.find((s) => s.kind === "chromatography") ??
      draft.stations.find((s) => s.kind !== "storage" && s.kind !== "archive");
    if (targetSt) {
      incidents.push({
        kind: "inject_station_fault",
        at_ms: 240_000,
        station_id: targetSt.id,
        auto_repair_after_ms: 45_000,
        reason_zh: "高频运行传感器漂移报警（45秒自检修复）"
      });
    }
  }
  draft.scheduled_incidents = incidents;
}

export function workerDefToView(w: WorkerDef): WorkerView {
  return {
    id: w.id,
    name_zh: w.name_zh,
    pos: { ...w.start_pos },
    motion: null,
    active: w.initially_active,
    preferences: { ...w.preferences },
    assignment_id: null,
    assignment_kind: null,
    step_zh: w.shift_label_zh ?? "待命",
    carried_sample: null,
    carried_materials: {},
    carried_tool: null,
    metrics: { idle_ms: 0, walking_ms: 0, manual_work_ms: 0, cleaning_ms: 0, waiting_fault_ms: 0 },
    step_kind: null,
    target_station_id: null,
    step_progress_permille: null,
    attendance: "on_duty",
    is_slacking: false,
    needs: null,
    schedule: w.initial_schedule ?? null,
    current_time_assignment: "work",
    shift_label_zh: w.shift_label_zh ?? null
  };
}

/** Synthesize a complete `WorldView` so `LabRenderer` can render any draft map even while mid-edit invalid. */
export function buildSyntheticWorldView(draft: ScenarioData): WorldView {
  const stations: StationView[] = draft.stations.map((s) => ({
    id: s.id,
    name_zh: s.name_zh,
    kind: s.kind,
    kind_zh: stationKindLabelZh(s.kind),
    footprint: s.footprint.map((p) => ({ ...p })),
    entry_pos: { ...s.entry_pos },
    availability: s.initial_availability,
    availability_zh: availabilityLabelZh(s.initial_availability),
    cleanliness_kind: "clean",
    cleanliness_zh: "已清洁",
    slot_kind: "empty",
    slot_zh: "空闲",
    sample_id: null,
    reserved_by: null,
    operation_id: null,
    operation_kind: null,
    operation_total_ms: null,
    operation_remaining_ms: null,
    faulted: false,
    fault_reason_zh: null,
    fault_repair_remaining_ms: null,
    archived_count: 0,
    archive_capacity: s.archive_capacity ?? null,
    metrics: {
      reserved_ms: 0,
      manual_work_ms: 0,
      auto_run_ms: 0,
      output_blocked_ms: 0,
      dirty_wait_ms: 0,
      cleaning_ms: 0,
      faulted_ms: 0
    },
    facility_capacity: s.facility_capacity ?? null,
    facility_occupants: [],
    room_id: null,
    work_speed_permille: 1000
  }));

  const workers: WorkerView[] = draft.workers.map(workerDefToView);

  return {
    scenario_id: draft.scenario_id,
    scenario_name_zh: draft.name_zh,
    scenario_hash: "",
    state_hash: "",
    now_ms: 0,
    map: {
      width: draft.map.width,
      height: draft.map.height,
      tiles: [...draft.map.tiles],
      rooms: draft.map.rooms.map((r) => ({ ...r }))
    },
    stations,
    workers,
    samples: [],
    orders: [],
    materials: draft.materials.map((m) => ({
      material_id: m.id,
      name_zh: m.name_zh,
      unit_zh: m.unit_zh,
      total_received: m.initial_stock,
      shelf_available_total: m.initial_stock,
      shelf_reserved: 0,
      shelf_reservable: m.initial_stock,
      issued_unconsumed: 0,
      consumed: 0,
      scrapped: 0
    })),
    tools: draft.tools.map((t) => ({
      id: t.id,
      name_zh: t.name_zh,
      dock_station_id: t.dock_station_id,
      accepting_reservations: t.initially_accepting,
      state_kind: "docked",
      state_zh: "已归位",
      holder_worker_id: null
    })),
    reservations: [],
    waiting_reasons: [],
    recent_events: [],
    summary: {
      total_orders: draft.initial_orders.length,
      completed_orders: 0,
      in_progress_orders: 0,
      blocked_orders: 0,
      all_orders_completed: false,
      lab_settled_and_clean: true,
      has_pending_effective_events: false,
      next_effective_event_ms: null,
      completed_order_durations_ms: [],
      avg_completed_order_duration_ms: null,
      events_processed_total: 0
    },
    calendar: draft.day_cycle
      ? {
          day_index: 1,
          hour_of_day: draft.day_cycle.start_hour,
          minute_of_hour: 0,
          phase_of_day: "day",
          ambient_light_permille: 1000,
          ms_per_game_hour: draft.day_cycle.ms_per_game_hour
        }
      : null,
    god_mode: false,
    god_mode_tainted: false,
    standing_policies: draft.standing_policies ?? {},
    pending_deliveries: {},
    scorecard: {
      now_ms: 0,
      completed_orders: 0,
      total_orders: draft.initial_orders.length,
      in_progress_orders: 0,
      blocked_orders: 0,
      mean_completed_cycle_ms: null,
      total_worker_slack_count: 0,
      pending_dirty_stations: 0,
      god_mode_tainted: false
    },
    affordances: {
      authority: "agent_policy",
      god_mode_active: false,
      god_mode_tainted: false,
      entity_affordances: {},
      available_recipe_ids: draft.recipes.map((r) => r.id),
      available_material_ids: draft.materials.map((m) => m.id),
      global_actions: []
    }
  };
}

export function buildPreviewWorldView(
  draft: ScenarioData,
  tryValidView?: (json: string) => WorldView | null
): WorldView {
  if (tryValidView) {
    try {
      const live = tryValidView(JSON.stringify(draft));
      if (live) return live;
    } catch {
      // Fallback to synthetic preview cleanly when draft is invalid mid-edit.
    }
  }
  return buildSyntheticWorldView(draft);
}

export { svgIcon };
