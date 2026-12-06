import { renderColonistPortraitSvg, svgIcon } from "./icons.js";
import { LabRenderer } from "./renderer.js";
import {
  ALL_WORK_CATEGORIES_ZH,
  BUILTIN_SCENARIOS,
  SHIFT_TEMPLATES,
  STORYTELLER_PRESETS,
  applyStorytellerPreset,
  buildPreviewWorldView,
  buildStandingPoliciesForMode,
  createRandomWorker,
  deleteCustomScenario,
  formatDurationHumanZh,
  groupOrdersIntoBatches,
  incidentSummaryZh,
  loadCustomScenarios,
  materializeOrderBatches,
  priorityLabelZh,
  randomChineseResearcherName,
  saveCustomScenario,
  stationKindLabelZh,
  storytellerEmblemSvg,
  workerDefToView,
  type CustomScenarioEntry,
  type StorytellerPresetId
} from "./scenario-preview.js";
import type {
  OrderPriority,
  ScenarioData,
  ScenarioValidationReport,
  ScheduledIncidentDef,
  StationKind,
  TimeAssignment,
  WorkCategory,
  WorldView
} from "./world-client.js";

export type StudioPage = "scenario" | "storyteller" | "pawns";

const SCHEDULE_CYCLE: Array<{ key: TimeAssignment; short: string; label: string }> = [
  { key: "work", short: "工", label: "工作" },
  { key: "joy", short: "休", label: "休息" },
  { key: "sleep", short: "睡", label: "睡眠" },
  { key: "anything", short: "由", label: "自由" }
];

const SOP_STATION_KINDS: StationKind[] = [
  "buffer_prep",
  "prep",
  "centrifuge",
  "chromatography",
  "tff",
  "analytics",
  "archive"
];

function esc(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export class ScenarioStudio {
  private openState = false;
  private page: StudioPage = "scenario";
  private editMode = false;
  private floatMenuOpen = false;
  private draft: ScenarioData | null = null;
  private report: ScenarioValidationReport = { valid: true, diagnostics: [] };
  private activeSourceId = "pd_campus_v3";
  private customScenarios: CustomScenarioEntry[] = [];
  private selectedStageIdx = 0;
  private selectedWorkerIdx = 0;
  private activeScheduleBrush: TimeAssignment = "work";
  private selectedStoryteller: StorytellerPresetId = "linmo";
  private startInGodMode = false;
  private miniRenderer: LabRenderer | null = null;

  constructor(
    private readonly root: HTMLElement,
    private readonly validateFn: (json: string) => ScenarioValidationReport,
    private readonly tryValidView: (json: string) => WorldView | null,
    private readonly onLaunch: (scenarioJson: string, startInGodMode: boolean) => void,
    private readonly onEnterBlueprint: (draft: ScenarioData, focusWorkerIdx?: number) => void,
    private readonly onFetchBuiltin: (scenarioId: string) => Promise<string>,
    private readonly onClose: () => void,
    private readonly onNotify: (msg: string, isError?: boolean) => void
  ) {}

  public isOpen(): boolean {
    return this.openState;
  }

  public getDraft(): ScenarioData | null {
    return this.draft;
  }

  public open(initialScenarioJson: string, initialPage: StudioPage = "scenario"): void {
    const parsed = JSON.parse(initialScenarioJson) as ScenarioData;
    this.draft = JSON.parse(JSON.stringify(parsed)) as ScenarioData;
    this.activeSourceId = parsed.scenario_id;
    this.customScenarios = loadCustomScenarios();
    this.page = initialPage;
    this.editMode = false;
    this.floatMenuOpen = false;
    this.selectedStageIdx = 0;
    this.selectedWorkerIdx = 0;
    this.selectedStoryteller =
      (parsed.scheduled_incidents?.length ?? 0) > 0
        ? (parsed.procurement_lead_time_ms ?? 0) > 0
          ? "zhoulan"
          : "chengong"
        : "linmo";
    this.startInGodMode = false;
    this.openState = true;
    this.root.classList.remove("hidden");
    this.revalidateAndRender();
  }

  public returnFromBlueprint(updatedDraft: ScenarioData, targetPage?: StudioPage): void {
    this.draft = JSON.parse(JSON.stringify(updatedDraft)) as ScenarioData;
    if (targetPage) this.page = targetPage;
    this.openState = true;
    this.editMode = true;
    this.root.classList.remove("hidden");
    this.revalidateAndRender();
  }

  public close(): void {
    this.openState = false;
    this.floatMenuOpen = false;
    this.root.classList.add("hidden");
    this.root.innerHTML = "";
    this.miniRenderer = null;
  }

  private revalidateAndRender(): void {
    if (!this.draft) return;
    this.report = this.validateFn(JSON.stringify(this.draft));
    this.render();
  }

  private render(): void {
    if (!this.openState || !this.draft) return;
    const d = this.draft;

    const pageTitle =
      this.page === "scenario"
        ? "新实验立项 · 第一步：选择与定制实验剧本"
        : this.page === "storyteller"
          ? "新实验立项 · 第二步：运行规程与外部干扰"
          : "新实验立项 · 第三步：遴选初始科研团队";

    this.root.innerHTML = `
      <div class="rw-frame rw-page-shell">
        <div class="rw-win-titlebar">
          <span>${pageTitle}</span>
          <div class="rw-win-title-right">
            <div class="rw-step-pills">
              <button type="button" class="rw-seg-btn st-nav-page ${this.page === "scenario" ? "active" : ""}" data-page="scenario">1. 剧本设定</button>
              <button type="button" class="rw-seg-btn st-nav-page ${this.page === "storyteller" ? "active" : ""}" data-page="storyteller">2. 运行规程</button>
              <button type="button" class="rw-seg-btn st-nav-page ${this.page === "pawns" ? "active" : ""}" data-page="pawns">3. 科研团队</button>
            </div>
            <button id="st-btn-close" class="rw-close-btn" type="button" title="返回当前实验室">×</button>
          </div>
        </div>

        <div class="rw-page-body">
          ${
            this.page === "scenario"
              ? this.renderScenarioPage(d)
              : this.page === "storyteller"
                ? this.renderStorytellerPage(d)
                : this.renderPawnsPage(d)
          }
        </div>

        <div class="rw-bottom-nav">
          <div class="rw-bottom-left">
            ${
              this.page === "scenario"
                ? `<button id="st-btn-back" class="rw-btn" type="button">返回实验室</button>`
                : `<button id="st-btn-prev" class="rw-btn" type="button">上一步</button>`
            }
          </div>
          <div class="rw-bottom-mid">
            <span class="rw-chip ${this.report.valid ? "rw-chip-ok" : "rw-chip-danger"}">
              ${this.report.valid ? "剧本校验通过" : `待修正 ${this.report.diagnostics.length} 处问题`}
            </span>
            <input id="st-file-import" type="file" accept=".json,application/json" style="display:none;" />
            <button id="st-btn-file-import" class="rw-btn" type="button">导入剧本文件</button>
            <button id="st-btn-file-export" class="rw-btn" type="button">导出剧本文件</button>
          </div>
          <div class="rw-bottom-right">
            ${
              this.page !== "pawns"
                ? `<button id="st-btn-launch-quick" class="rw-btn" type="button" ${this.report.valid ? "" : "disabled"}>直接开局</button>
                   <button id="st-btn-next" class="rw-btn rw-btn-primary" type="button">下一步</button>`
                : `<button id="st-btn-launch" class="rw-btn rw-btn-primary" type="button" ${this.report.valid ? "" : "disabled"}>开始实验</button>`
            }
          </div>
        </div>
      </div>
    `;

    this.bindEvents(d);
    if (this.page === "scenario") {
      this.paintMiniMapCanvas(d);
    }
  }

  private renderScenarioPage(d: ScenarioData): string {
    const batches = groupOrdersIntoBatches(d.initial_orders);
    const incidents = d.scheduled_incidents ?? [];
    const curRecipe = d.recipes[0];
    const selStage = curRecipe?.stages[this.selectedStageIdx] ?? curRecipe?.stages[0];

    return `
      <div class="rw-scen-cols">
        <aside class="rw-scen-left">
          <div class="rw-panel-block rw-scen-list-box">
            <h4>标准内置剧本 (${BUILTIN_SCENARIOS.length})</h4>
            <div class="rw-scen-list">
              ${BUILTIN_SCENARIOS.map(
                (b) => `<button type="button" class="rw-scen-item st-pick-builtin ${this.activeSourceId === b.id ? "active" : ""}" data-id="${b.id}">
                  <div class="rw-scen-item-title">${esc(b.title_zh)}</div>
                  <div class="rw-scen-item-sub">${esc(b.subtitle_zh)}</div>
                </button>`
              ).join("")}
            </div>
            ${
              this.customScenarios.length > 0
                ? `<h4 style="margin-top:10px;">本地自建剧本 (${this.customScenarios.length})</h4>
                   <div class="rw-scen-list">
                     ${this.customScenarios
                       .map(
                         (c) => `<div class="rw-scen-item-wrap">
                           <button type="button" class="rw-scen-item st-pick-custom ${this.activeSourceId === c.id ? "active" : ""}" data-id="${esc(c.id)}">
                             <div class="rw-scen-item-title">${esc(c.name_zh)}</div>
                             <div class="rw-scen-item-sub">保存于 ${esc(c.saved_at)}</div>
                           </button>
                           <button type="button" class="rw-close-btn st-del-custom" data-id="${esc(c.id)}" title="删除本地剧本">×</button>
                         </div>`
                       )
                       .join("")}
                   </div>`
                : ""
            }
          </div>

          <div class="rw-panel-block rw-scen-editor-controls">
            <div class="rw-edit-toggle-row">
              <button type="button" id="st-chk-edit-mode" class="rw-check-btn ${this.editMode ? "checked" : ""}">
                <span class="rw-check-box">${this.editMode ? "✓" : ""}</span>
                <span>编辑模式（修改剧本规则与部件）</span>
              </button>
            </div>
            <div class="action-row" style="margin-top:8px;position:relative;">
              <button type="button" id="st-btn-add-part" class="rw-btn ${this.editMode ? "rw-btn-primary" : ""}" ${this.editMode ? "" : "disabled"}>+ 添加规则部件</button>
              <button type="button" id="st-btn-save-local" class="rw-btn">存为本地剧本</button>
              ${
                this.floatMenuOpen && this.editMode
                  ? `<div id="st-float-menu" class="rw-float-menu rw-frame">
                      <button type="button" class="rw-float-item st-add-part-opt" data-kind="fault">突发事件：预定设备故障</button>
                      <button type="button" class="rw-float-item st-add-part-opt" data-kind="arrive_order">突发事件：临床紧急插单</button>
                      <button type="button" class="rw-float-item st-add-part-opt" data-kind="supply">突发事件：冷链试剂补给</button>
                      <button type="button" class="rw-float-item st-add-part-opt" data-kind="material">开局物资：新增耗材品类</button>
                      <button type="button" class="rw-float-item st-add-part-opt" data-kind="order_batch">初始任务：新增一批次委托</button>
                    </div>`
                  : ""
              }
            </div>
          </div>
        </aside>

        <main class="rw-scen-right">
          <div class="rw-scen-sheet">
            ${
              this.editMode
                ? `<div class="kv-grid">
                    <span class="k">剧本标题</span>
                    <span><input id="st-meta-name" class="rw-input" value="${esc(d.name_zh)}" style="width:100%;font-weight:700;"/></span>
                    <span class="k">实验简报</span>
                    <span><input id="st-meta-desc" class="rw-input" value="${esc(d.description_zh)}" style="width:100%;"/></span>
                  </div>`
                : `<h2 class="rw-scen-hero-title">${esc(d.name_zh)}</h2>
                   <p class="rw-scen-hero-desc">${esc(d.description_zh)}</p>`
            }
            ${
              !this.report.valid
                ? `<div class="fault-box" style="margin-top:8px;">
                    <strong>开局校验提示：</strong> ${esc(this.report.diagnostics[0]?.message_zh ?? "请完善配置")}
                    <div class="muted">${esc(this.report.diagnostics[0]?.hint_zh ?? "")}</div>
                  </div>`
                : ""
            }
          </div>

          <div class="rw-scenpart-list">
            <!-- ScenPart 1: 园区场地与建筑蓝图 -->
            <div class="rw-scenpart-card">
              <div class="rw-scenpart-head">
                <span class="rw-chip">场地底图</span>
                <strong>园区建筑规划与实景设备布局</strong>
              </div>
              <div class="rw-scenpart-body rw-map-part-body">
                <div class="rw-minimap-frame">
                  <canvas id="st-minimap-canvas"></canvas>
                </div>
                <div class="rw-map-part-meta">
                  <div class="kv-grid">
                    <span class="k">园区尺度</span><span class="mono">${d.map.width} × ${d.map.height} 格</span>
                    <span class="k">工艺与设施</span><span>${d.stations.length} 台套设备</span>
                    <span class="k">开局编组</span><span>${d.workers.length} 名科研人员 · ${d.initial_orders.length} 份实验委托</span>
                  </div>
                  <div class="action-row" style="margin-top:10px;">
                    <button id="st-btn-enter-blueprint" class="rw-btn rw-btn-primary" type="button">
                      ${svgIcon("architect", 13)}<span>进入实景蓝图测绘</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>

            <!-- ScenPart 2: 作息与历法 -->
            <div class="rw-scenpart-card">
              <div class="rw-scenpart-head">
                <span class="rw-chip">作息制度</span>
                <strong>跨天排班历法与洁净度工效</strong>
              </div>
              <div class="rw-scenpart-body">
                <div class="action-row" style="margin-top:0;align-items:center;flex-wrap:wrap;">
                  <button type="button" id="st-btn-toggle-day" class="rw-seg-btn ${d.day_cycle ? "active" : ""}" ${this.editMode ? "" : "disabled"}>
                    ${d.day_cycle ? "启用跨天昼夜与生理需求" : "连续无休稳态运行"}
                  </button>
                  ${
                    d.day_cycle
                      ? `<span class="muted">开局时刻: <strong class="mono">${String(d.day_cycle.start_hour).padStart(2, "0")}:00</strong></span>
                         ${
                           this.editMode
                             ? `<button type="button" class="rw-mini-btn st-dayhr-step" data-delta="-1">-1时</button>
                                <button type="button" class="rw-mini-btn st-dayhr-step" data-delta="1">+1时</button>`
                             : ""
                         }
                         <span class="muted">时间流速:</span>
                         <div class="rw-seg-group">
                           ${[30, 60, 90]
                             .map(
                               (sec) =>
                                 `<button type="button" class="rw-seg-btn st-hour-sec ${Math.round(d.day_cycle!.ms_per_game_hour / 1000) === sec ? "active" : ""}" data-sec="${sec}" ${this.editMode ? "" : "disabled"}>1游戏时=${sec}秒</button>`
                             )
                             .join("")}
                         </div>`
                      : ""
                  }
                </div>
              </div>
            </div>

            <!-- ScenPart 3: 开局科研队伍 -->
            <div class="rw-scenpart-card">
              <div class="rw-scenpart-head">
                <span class="rw-chip">人员编制</span>
                <strong>初始科研团队 (${d.workers.length} 名)</strong>
              </div>
              <div class="rw-scenpart-body">
                <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
                  <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                    ${d.workers.map((w) => `<span class="rw-chip">${esc(w.name_zh)}</span>`).join("")}
                  </div>
                  <div class="action-row" style="margin-top:0;">
                    ${
                      this.editMode
                        ? `<button type="button" id="st-w-dec" class="rw-mini-btn" ${d.workers.length <= 1 ? "disabled" : ""}>-1人</button>
                           <button type="button" id="st-w-inc" class="rw-mini-btn">+1人</button>`
                        : ""
                    }
                    <button type="button" id="st-btn-goto-pawns" class="rw-btn">调配团队成员与分工</button>
                  </div>
                </div>
              </div>
            </div>

            <!-- ScenPart 4: 开局物资与洗消工具 -->
            <div class="rw-scenpart-card">
              <div class="rw-scenpart-head">
                <span class="rw-chip">开局物资</span>
                <strong>库房起始试剂耗材与共享洗消工具</strong>
              </div>
              <div class="rw-scenpart-body">
                <div class="rw-thing-grid">
                  ${d.materials
                    .map(
                      (m, idx) => `<div class="rw-thing-row">
                        <span class="rw-thing-name">
                          ${svgIcon("kit", 12)}
                          ${
                            this.editMode
                              ? `<input class="rw-input st-mat-name" data-idx="${idx}" value="${esc(m.name_zh)}" style="width:130px;"/>`
                              : `<strong>${esc(m.name_zh)}</strong>`
                          }
                        </span>
                        <span class="mono"><strong>${m.initial_stock}</strong> ${esc(m.unit_zh)}</span>
                        ${
                          this.editMode
                            ? `<span class="rw-step-btns">
                                <button type="button" class="rw-mini-btn st-mat-step" data-idx="${idx}" data-delta="-5">-5</button>
                                <button type="button" class="rw-mini-btn st-mat-step" data-idx="${idx}" data-delta="-1">-1</button>
                                <button type="button" class="rw-mini-btn st-mat-step" data-idx="${idx}" data-delta="1">+1</button>
                                <button type="button" class="rw-mini-btn st-mat-step" data-idx="${idx}" data-delta="5">+5</button>
                                ${d.materials.length > 1 ? `<button type="button" class="rw-mini-btn st-mat-del" data-idx="${idx}">删</button>` : ""}
                              </span>`
                            : ""
                        }
                      </div>`
                    )
                    .join("")}
                </div>
                <div class="muted" style="margin-top:6px;">
                  配套共享洗消工具：${d.tools.map((t) => `${esc(t.name_zh)}（停靠于 ${esc(d.stations.find((s) => s.id === t.dock_station_id)?.name_zh ?? t.dock_station_id)}）`).join(" · ")}
                </div>
              </div>
            </div>

            <!-- ScenPart 5: 工艺规程 SOP -->
            ${
              curRecipe
                ? `<div class="rw-scenpart-card">
                    <div class="rw-scenpart-head">
                      <span class="rw-chip">工艺规程</span>
                      <strong>${esc(curRecipe.name_zh)}（共 ${curRecipe.stages.length} 道工序）</strong>
                    </div>
                    <div class="rw-scenpart-body">
                      <div class="rw-sop-strip">
                        ${curRecipe.stages
                          .map((stg, idx) => {
                            const secText = stg.auto_ms
                              ? `${Math.round(stg.manual_ms / 1000)}+${Math.round(stg.auto_ms / 1000)}秒`
                              : `${Math.round(stg.manual_ms / 1000)}秒`;
                            return `<button type="button" class="rw-seg-btn st-pick-stage ${idx === this.selectedStageIdx ? "active" : ""}" data-idx="${idx}">
                              ${idx + 1}. ${esc(stg.name_zh)} (${secText})
                            </button>`;
                          })
                          .join("")}
                        ${
                          this.editMode
                            ? `<button type="button" id="st-btn-add-stage" class="rw-mini-btn">+ 新增工序</button>`
                            : ""
                        }
                      </div>
                      ${
                        this.editMode && selStage
                          ? `<div class="rw-stage-editor">
                              <div class="action-row" style="margin-top:0;align-items:center;flex-wrap:wrap;">
                                <span class="muted">工序名称:</span>
                                <input id="st-stg-name" class="rw-input" value="${esc(selStage.name_zh)}" style="width:110px;"/>
                                <span class="muted">人工时长(秒):</span>
                                <input id="st-stg-man" class="rw-input mono" type="number" min="1" value="${Math.round(selStage.manual_ms / 1000)}" style="width:58px;"/>
                                <span class="muted">机器自转(秒):</span>
                                <input id="st-stg-auto" class="rw-input mono" type="number" min="0" value="${Math.round((selStage.auto_ms ?? 0) / 1000)}" style="width:58px;"/>
                                ${
                                  curRecipe.stages.length > 1
                                    ? `<button type="button" id="st-stg-del" class="rw-btn rw-btn-danger">删除此工序</button>`
                                    : ""
                                }
                              </div>
                              <div class="rw-seg-group" style="margin-top:6px;">
                                ${SOP_STATION_KINDS.map(
                                  (sk) =>
                                    `<button type="button" class="rw-seg-btn st-stg-kind ${selStage.station_kind === sk ? "active" : ""}" data-sk="${sk}">${stationKindLabelZh(sk)}</button>`
                                ).join("")}
                              </div>
                            </div>`
                          : ""
                      }
                    </div>
                  </div>`
                : ""
            }

            <!-- ScenPart 6: 初始待办委托批次 -->
            <div class="rw-scenpart-card">
              <div class="rw-scenpart-head">
                <span class="rw-chip">初始任务</span>
                <strong>开局待办实验委托（共 ${d.initial_orders.length} 份）</strong>
              </div>
              <div class="rw-scenpart-body">
                ${
                  batches.length === 0
                    ? `<div class="muted">尚未配置开局委托单。</div>`
                    : `<div class="rw-thing-grid">
                        ${batches
                          .map((b, bIdx) => {
                            const rName = d.recipes.find((r) => r.id === b.recipe_id)?.name_zh ?? b.recipe_id;
                            return `<div class="rw-thing-row">
                              <span><strong>${esc(rName)}</strong> · <span class="rw-chip">${priorityLabelZh(b.priority)}</span></span>
                              <span class="mono"><strong>${b.count}</strong> 份</span>
                              ${
                                this.editMode
                                  ? `<span class="rw-step-btns">
                                      ${(["low", "normal", "high", "urgent"] as OrderPriority[])
                                        .map(
                                          (p) =>
                                            `<button type="button" class="rw-mini-btn st-batch-prio ${b.priority === p ? "active-toggle" : ""}" data-bidx="${bIdx}" data-prio="${p}">${priorityLabelZh(p)}</button>`
                                        )
                                        .join("")}
                                      <button type="button" class="rw-mini-btn st-batch-step" data-bidx="${bIdx}" data-delta="-1">-1</button>
                                      <button type="button" class="rw-mini-btn st-batch-step" data-bidx="${bIdx}" data-delta="1">+1</button>
                                    </span>`
                                  : ""
                              }
                            </div>`;
                          })
                          .join("")}
                      </div>`
                }
              </div>
            </div>

            <!-- ScenPart 7..N: 独立突发事件部件卡 (ScenPart_CreateIncident) -->
            ${incidents
              .map(
                (inc, iIdx) => `<div class="rw-scenpart-card">
                  <div class="rw-scenpart-head">
                    <span class="rw-chip rw-chip-warn">突发事件 #${iIdx + 1}</span>
                    <strong>${esc(incidentSummaryZh(inc, d.stations, d.materials))}</strong>
                    ${
                      this.editMode
                        ? `<button type="button" class="rw-close-btn st-inc-del" data-idx="${iIdx}" title="移除该规则部件">×</button>`
                        : ""
                    }
                  </div>
                  ${
                    this.editMode
                      ? `<div class="rw-scenpart-body">
                          <div class="action-row" style="margin-top:0;align-items:center;flex-wrap:wrap;">
                            <span class="muted">触发时刻（开局后分钟数）:</span>
                            <button type="button" class="rw-mini-btn st-inc-time" data-idx="${iIdx}" data-delta="-60000">-1分</button>
                            <span class="mono">${formatDurationHumanZh(inc.at_ms)}</span>
                            <button type="button" class="rw-mini-btn st-inc-time" data-idx="${iIdx}" data-delta="60000">+1分</button>
                            ${
                              inc.kind === "inject_station_fault"
                                ? `<button type="button" class="rw-seg-btn st-inc-repair" data-idx="${iIdx}">${inc.auto_repair_after_ms ? "45秒自检修复" : "需人工抢修"}</button>`
                                : inc.kind === "supply_delivery"
                                  ? `<button type="button" class="rw-mini-btn st-inc-qty" data-idx="${iIdx}" data-delta="-2">-2份</button>
                                     <button type="button" class="rw-mini-btn st-inc-qty" data-idx="${iIdx}" data-delta="2">+2份</button>`
                                  : ""
                            }
                          </div>
                        </div>`
                      : ""
                  }
                </div>`
              )
              .join("")}
          </div>
        </main>
      </div>
    `;
  }

  private renderStorytellerPage(d: ScenarioData): string {
    const activePreset =
      STORYTELLER_PRESETS.find((p) => p.id === this.selectedStoryteller) ?? STORYTELLER_PRESETS[0]!;
    const leadSec = Math.round((d.procurement_lead_time_ms ?? 0) / 1000);
    const hasAutoRestock = (d.standing_policies?.auto_restock ?? []).length > 0;
    const hasFullAuto = hasAutoRestock && (d.standing_policies?.backlog_standby ?? []).length > 0;
    const policyMode = hasFullAuto ? "full_auto" : hasAutoRestock ? "restock_only" : "none";

    return `
      <div class="rw-storyteller-cols">
        <div class="rw-storyteller-list">
          ${STORYTELLER_PRESETS.map(
            (p) => `<button type="button" class="rw-storyteller-card st-pick-story ${this.selectedStoryteller === p.id ? "active" : ""}" data-id="${p.id}">
              <div class="rw-story-emblem">${storytellerEmblemSvg(p.id)}</div>
              <div class="rw-story-text">
                <div class="rw-story-title">${esc(p.name_zh)}</div>
                <div class="rw-story-sub">${esc(p.subtitle_zh)}</div>
              </div>
            </button>`
          ).join("")}
        </div>

        <div class="rw-story-detail rw-panel-block">
          <div style="display:flex;align-items:center;gap:12px;margin-bottom:10px;">
            ${storytellerEmblemSvg(activePreset.id)}
            <div>
              <h3 style="margin:0;color:var(--rw-amber-bright);">${esc(activePreset.name_zh)}</h3>
              <div class="muted">${esc(activePreset.subtitle_zh)}</div>
            </div>
          </div>
          <p style="margin:0 0 12px 0;line-height:1.55;">${esc(activePreset.summary_zh)}</p>

          <div class="rw-section-heading">供应链采购交期</div>
          <div class="rw-seg-group" style="margin-bottom:12px;">
            ${[
              { s: 0, l: "即时入库" },
              { s: 15, l: "冷链 15 秒" },
              { s: 30, l: "加急 30 秒" },
              { s: 60, l: "常规 60 秒" }
            ]
              .map(
                (opt) =>
                  `<button type="button" class="rw-seg-btn st-lead-opt ${leadSec === opt.s ? "active" : ""}" data-sec="${opt.s}">${opt.l}</button>`
              )
              .join("")}
          </div>

          <div class="rw-section-heading">开局预置运营策略条例</div>
          <div class="rw-seg-group" style="margin-bottom:12px;">
            <button type="button" class="rw-seg-btn st-pol-mode ${policyMode === "none" ? "active" : ""}" data-mode="none">不预置（手动或外接智能体控局）</button>
            <button type="button" class="rw-seg-btn st-pol-mode ${policyMode === "restock_only" ? "active" : ""}" data-mode="restock_only">仅开启自动安全库存补料</button>
            <button type="button" class="rw-seg-btn st-pol-mode ${policyMode === "full_auto" ? "active" : ""}" data-mode="full_auto">全自动防断料 + 积压扩能</button>
          </div>

          <div class="rw-section-heading">已挂载开局突发事件 (${(d.scheduled_incidents ?? []).length})</div>
          ${
            (d.scheduled_incidents ?? []).length === 0
              ? `<div class="muted">当前运行规程下无预设突发意外，全流程严格遵循工艺排程运行。</div>`
              : `<ul class="rw-clean-ul">
                  ${(d.scheduled_incidents ?? [])
                    .map((inc) => `<li>${esc(incidentSummaryZh(inc, d.stations, d.materials))}</li>`)
                    .join("")}
                </ul>`
          }

          <div class="rw-section-heading" style="margin-top:12px;">对局权限属性</div>
          ${
            this.startInGodMode
              ? `<div class="rw-chip rw-chip-warn">开发者沙盒模式 · 开局即解锁实地扩建、物资空投与故障调试</div>`
              : `<div class="rw-chip rw-chip-ok">标准运营对局 · 公平策略规则与可比交付计时</div>`
          }
        </div>
      </div>
    `;
  }

  private renderPawnsPage(d: ScenarioData): string {
    const idx = Math.min(this.selectedWorkerIdx, Math.max(0, d.workers.length - 1));
    const selW = d.workers[idx];
    const usedCats = new Set<WorkCategory>(["cleaning"]);
    for (const r of d.recipes) {
      for (const s of r.stages) usedCats.add(s.category);
    }

    const activeBrushLabel =
      SCHEDULE_CYCLE.find((c) => c.key === this.activeScheduleBrush)?.label ?? "工作";

    return `
      <div class="rw-pawn-cols">
        <!-- Left Column: Roster + Team Skills Coverage -->
        <div class="rw-pawn-col-left">
          <div class="rw-panel-block" style="flex:1 1 auto;min-height:0;display:flex;flex-direction:column;">
            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
              <h4 style="margin:0;border:none;">在编团队 (${d.workers.length})</h4>
              <button id="st-pawn-reroll-team" class="rw-mini-btn" type="button">重抽全队</button>
            </div>
            <div class="rw-pawn-roster">
              ${d.workers
                .map(
                  (w, wIdx) => `<button type="button" class="rw-pawn-row st-pick-pawn ${wIdx === idx ? "active" : ""}" data-idx="${wIdx}">
                    <span class="rw-pawn-mini-face">${renderColonistPortraitSvg(workerDefToView(w))}</span>
                    <span class="rw-pawn-meta">
                      <strong>${esc(w.name_zh)}</strong>
                      <small class="muted">${esc(w.shift_label_zh ?? "常规班")}</small>
                    </span>
                  </button>`
                )
                .join("")}
            </div>
            <div class="action-row" style="margin-top:8px;">
              <button id="st-pawn-add" class="rw-btn rw-btn-primary" type="button">+ 增募人员</button>
              <button id="st-pawn-del" class="rw-btn rw-btn-danger" type="button" ${d.workers.length <= 1 ? "disabled" : ""}>裁撤</button>
            </div>
          </div>

          <div class="rw-panel-block rw-team-skills-box">
            <h4>团队工种覆盖检查</h4>
            <div class="rw-coverage-grid">
              ${ALL_WORK_CATEGORIES_ZH.filter((c) => usedCats.has(c.k))
                .map((c) => {
                  const count = d.workers.filter((w) => (w.preferences[c.k] ?? 0) > 0).length;
                  return `<div class="rw-cov-item ${count === 0 ? "miss" : ""}">
                    <span>${c.l}</span>
                    <strong class="mono">${count}人</strong>
                  </div>`;
                })
                .join("")}
            </div>
          </div>
        </div>

        <!-- Center Column: Colonist Dossier & 24h Schedule -->
        <div class="rw-pawn-col-mid rw-panel-block">
          ${
            selW
              ? `<div class="rw-dossier-head">
                  <div class="rw-dossier-portrait">
                    ${renderColonistPortraitSvg(workerDefToView(selW))}
                  </div>
                  <div style="flex:1 1 auto;">
                    <div class="action-row" style="margin-top:0;">
                      <input id="st-pawn-name" class="rw-input" value="${esc(selW.name_zh)}" style="width:130px;font-weight:700;" />
                      <button id="st-pawn-reroll-one" class="rw-btn" type="button">随机换人</button>
                    </div>
                    <div class="muted" style="margin-top:6px;">
                      初始站位: <span class="mono">(${selW.start_pos.x}, ${selW.start_pos.y})</span>
                      · <button id="st-btn-pick-worker-bp" class="rw-mini-btn" type="button">实景地图重选位置</button>
                    </div>
                  </div>
                </div>

                <div class="rw-section-heading" style="margin-top:10px;">班次模板</div>
                <div class="rw-seg-group">
                  ${SHIFT_TEMPLATES.map(
                    (sh) =>
                      `<button type="button" class="rw-seg-btn st-pawn-shift ${(selW.shift_label_zh ?? "") === (sh.label_zh.split(" ")[0] ?? "") ? "active" : ""}" data-shift="${sh.id}">${sh.label_zh}</button>`
                  ).join("")}
                </div>

                <div class="rw-section-heading" style="margin-top:10px;">移动步态速度</div>
                <div class="rw-seg-group">
                  ${[
                    { ms: 800, l: "敏捷 (0.8秒/格)" },
                    { ms: 1000, l: "标准 (1.0秒/格)" },
                    { ms: 1150, l: "沉稳 (1.15秒/格)" }
                  ]
                    .map(
                      (sp) =>
                        `<button type="button" class="rw-seg-btn st-pawn-speed ${selW.walk_ms_per_tile === sp.ms ? "active" : ""}" data-ms="${sp.ms}">${sp.l}</button>`
                    )
                    .join("")}
                </div>

                <div class="rw-section-heading" style="margin-top:12px;">24小时作息涂抹（当前画刷：${activeBrushLabel}）</div>
                <div class="rw-seg-group" style="margin-bottom:6px;">
                  ${SCHEDULE_CYCLE.map(
                    (c) =>
                      `<button type="button" class="rw-seg-btn st-pawn-brush ${this.activeScheduleBrush === c.key ? "active" : ""}" data-brush="${c.key}">${c.label} (${c.short})</button>`
                  ).join("")}
                </div>
                <div class="rw-mini-sched-strip">
                  ${Array.from({ length: 24 }, (_, h) => {
                    const slot = selW.initial_schedule?.[h] ?? (h >= 8 && h < 17 ? "work" : "anything");
                    const meta = SCHEDULE_CYCLE.find((c) => c.key === slot) ?? SCHEDULE_CYCLE[0]!;
                    return `<button type="button" class="sched-cell sched-${slot} st-pawn-hour" data-hr="${h}" title="${String(h).padStart(2, "0")}:00 ${meta.label}">${String(h).padStart(2, "0")}${meta.short}</button>`;
                  }).join("")}
                </div>`
              : `<div class="muted">请从左侧选择科研人员</div>`
          }
        </div>

        <!-- Right Column: RimWorld Skills & Work Priority Bars -->
        <div class="rw-pawn-col-right rw-panel-block">
          <h4>专业分工擅长度与工种优先级 (左键 1→2→3→4→停用)</h4>
          ${
            selW
              ? `<div class="rw-skill-list">
                  ${ALL_WORK_CATEGORIES_ZH.map((c) => {
                    const prio = selW.preferences[c.k] ?? 0;
                    const barPct = prio === 1 ? 95 : prio === 2 ? 75 : prio === 3 ? 52 : prio === 4 ? 32 : 8;
                    const skillLabel =
                      prio === 1 ? "核心主责" : prio === 2 ? "熟练协同" : prio === 3 ? "常规支援" : prio === 4 ? "应急补位" : "禁止指派";
                    return `<div class="rw-skill-row">
                      <span class="rw-skill-name">${c.l}</span>
                      <div class="rw-skill-bar-track">
                        <div class="rw-skill-bar-fill ${prio === 0 ? "off" : ""}" style="width:${barPct}%;"></div>
                        <span class="rw-skill-bar-text">${skillLabel}</span>
                      </div>
                      <button type="button" class="work-prio-btn work-prio-${prio} st-pawn-prio" data-cat="${c.k}" data-cur="${prio}" title="点击切换 1→2→3→4→空">${prio === 0 ? "" : prio}</button>
                    </div>`;
                  }).join("")}
                </div>`
              : ""
          }
          <p class="muted" style="margin-top:10px;font-size:10.5px;">
            提示：优先级数字越小越先响应调度（1 为最高优先），空白表示该研究员不主动承接该类任务。确保左侧「团队工种覆盖检查」无红色缺岗项可避免产线阻塞。
          </p>
        </div>
      </div>
    `;
  }

  private paintMiniMapCanvas(d: ScenarioData): void {
    const canvas = this.root.querySelector<HTMLCanvasElement>("#st-minimap-canvas");
    if (!canvas) return;
    canvas.width = 336;
    canvas.height = 192;
    const previewView = buildPreviewWorldView(d, this.report.valid ? this.tryValidView : undefined);
    this.miniRenderer = new LabRenderer(canvas);
    this.miniRenderer.altOverlay = false;
    this.miniRenderer.blueprintDiagnostics = this.report.diagnostics;
    this.miniRenderer.centerMap(previewView);
    this.miniRenderer.render(previewView, null, 0);
  }

  private bindEvents(d: ScenarioData): void {
    // Top bar & bottom nav
    this.root.querySelector("#st-btn-close")?.addEventListener("click", () => {
      this.close();
      this.onClose();
    });
    this.root.querySelector("#st-btn-back")?.addEventListener("click", () => {
      this.close();
      this.onClose();
    });
    this.root.querySelector("#st-btn-prev")?.addEventListener("click", () => {
      this.page = this.page === "pawns" ? "storyteller" : "scenario";
      this.render();
    });
    this.root.querySelector("#st-btn-next")?.addEventListener("click", () => {
      this.page = this.page === "scenario" ? "storyteller" : "pawns";
      this.render();
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-nav-page").forEach((btn) => {
      btn.addEventListener("click", () => {
        this.page = btn.dataset.page as StudioPage;
        this.floatMenuOpen = false;
        this.render();
      });
    });

    const launchNow = () => {
      if (!this.report.valid) return;
      const json = JSON.stringify(d, null, 2);
      const god = this.startInGodMode;
      this.close();
      this.onLaunch(json, god);
    };
    this.root.querySelector("#st-btn-launch")?.addEventListener("click", launchNow);
    this.root.querySelector("#st-btn-launch-quick")?.addEventListener("click", launchNow);

    // File import / export (native picker & blob download)
    const fileInput = this.root.querySelector<HTMLInputElement>("#st-file-import");
    this.root.querySelector("#st-btn-file-import")?.addEventListener("click", () => fileInput?.click());
    fileInput?.addEventListener("change", async () => {
      const file = fileInput.files?.[0];
      if (!file) return;
      try {
        const text = await file.text();
        const parsed = JSON.parse(text) as ScenarioData;
        if (!parsed.map || !Array.isArray(parsed.stations) || !Array.isArray(parsed.workers)) {
          throw new Error("文件缺少标准剧本结构");
        }
        this.draft = parsed;
        this.activeSourceId = parsed.scenario_id;
        this.revalidateAndRender();
        this.onNotify(`已导入剧本文件「${parsed.name_zh}」`);
      } catch (err) {
        this.onNotify(`读取剧本文件失败：${String(err)}`, true);
      }
    });

    this.root.querySelector("#st-btn-file-export")?.addEventListener("click", () => {
      const blob = new Blob([JSON.stringify(d, null, 2)], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${d.scenario_id || "custom_lab"}.scenario.json`;
      a.click();
      URL.revokeObjectURL(url);
      this.onNotify(`已导出剧本「${d.name_zh}」`);
    });

    // Page 1 bindings
    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-builtin").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const id = btn.dataset.id!;
        try {
          const text = await this.onFetchBuiltin(id);
          this.draft = JSON.parse(text) as ScenarioData;
          this.activeSourceId = id;
          this.selectedStageIdx = 0;
          this.selectedWorkerIdx = 0;
          this.floatMenuOpen = false;
          this.revalidateAndRender();
        } catch (err) {
          this.onNotify(`加载剧本失败：${String(err)}`, true);
        }
      });
    });

    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-custom").forEach((btn) => {
      btn.addEventListener("click", () => {
        const entry = this.customScenarios.find((c) => c.id === btn.dataset.id);
        if (!entry) return;
        this.draft = JSON.parse(entry.json) as ScenarioData;
        this.activeSourceId = entry.id;
        this.floatMenuOpen = false;
        this.revalidateAndRender();
      });
    });

    this.root.querySelectorAll<HTMLButtonElement>(".st-del-custom").forEach((btn) => {
      btn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        this.customScenarios = deleteCustomScenario(btn.dataset.id!);
        this.render();
      });
    });

    this.root.querySelector("#st-chk-edit-mode")?.addEventListener("click", () => {
      this.editMode = !this.editMode;
      this.floatMenuOpen = false;
      this.render();
    });

    this.root.querySelector("#st-btn-add-part")?.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (!this.editMode) return;
      this.floatMenuOpen = !this.floatMenuOpen;
      this.render();
    });

    this.root.querySelector("#st-btn-save-local")?.addEventListener("click", () => {
      const savedCopy = JSON.parse(JSON.stringify(d)) as ScenarioData;
      if (BUILTIN_SCENARIOS.some((b) => b.id === savedCopy.scenario_id)) {
        savedCopy.scenario_id = `${savedCopy.scenario_id}_custom_${Date.now() % 10000}`;
        if (!savedCopy.name_zh.includes("自建")) {
          savedCopy.name_zh = `${savedCopy.name_zh}（自建）`;
        }
      }
      this.draft = savedCopy;
      this.activeSourceId = savedCopy.scenario_id;
      this.customScenarios = saveCustomScenario(savedCopy);
      this.revalidateAndRender();
      this.onNotify(`已将「${savedCopy.name_zh}」保存至本地剧本库`);
    });

    this.root.querySelectorAll<HTMLButtonElement>(".st-add-part-opt").forEach((btn) => {
      btn.addEventListener("click", () => {
        const kind = btn.dataset.kind!;
        this.floatMenuOpen = false;
        d.scheduled_incidents = d.scheduled_incidents ?? [];
        if (kind === "fault") {
          const st =
            d.stations.find((s) => s.kind === "chromatography" || s.kind === "analytics") ??
            d.stations.find((s) => s.kind !== "storage" && s.kind !== "archive");
          if (st) {
            d.scheduled_incidents.push({
              kind: "inject_station_fault",
              at_ms: 180_000,
              station_id: st.id,
              auto_repair_after_ms: 45_000,
              reason_zh: "预定工艺设备故障测试"
            });
          }
        } else if (kind === "arrive_order") {
          const recId = d.recipes[0]?.id;
          if (recId) {
            d.scheduled_incidents.push({
              kind: "arrive_order",
              at_ms: 240_000,
              order_code: `EMG-${d.scheduled_incidents.length + 1}`,
              recipe_id: recId,
              priority: "urgent"
            });
          }
        } else if (kind === "supply") {
          const mat = d.materials[0];
          if (mat) {
            d.scheduled_incidents.push({
              kind: "supply_delivery",
              at_ms: 300_000,
              material_id: mat.id,
              quantity: 4
            });
          }
        } else if (kind === "material") {
          d.materials.push({
            id: `reagent_${d.materials.length + 1}`,
            name_zh: `补充试剂 ${d.materials.length + 1}`,
            unit_zh: "份",
            initial_stock: 6
          });
        } else if (kind === "order_batch") {
          const recId = d.recipes[0]?.id;
          if (recId) {
            d.initial_orders.push({
              order_code: `ORD-${String(d.initial_orders.length + 1).padStart(3, "0")}`,
              recipe_id: recId,
              priority: "high"
            });
          }
        }
        this.revalidateAndRender();
      });
    });

    this.root.querySelector<HTMLInputElement>("#st-meta-name")?.addEventListener("change", (ev) => {
      d.name_zh = (ev.currentTarget as HTMLInputElement).value.trim() || d.name_zh;
      this.revalidateAndRender();
    });
    this.root.querySelector<HTMLInputElement>("#st-meta-desc")?.addEventListener("change", (ev) => {
      d.description_zh = (ev.currentTarget as HTMLInputElement).value;
      this.revalidateAndRender();
    });

    this.root.querySelector("#st-btn-enter-blueprint")?.addEventListener("click", () => {
      this.close();
      this.onEnterBlueprint(d);
    });
    this.root.querySelector("#st-btn-goto-pawns")?.addEventListener("click", () => {
      this.page = "pawns";
      this.render();
    });

    this.root.querySelector("#st-btn-toggle-day")?.addEventListener("click", () => {
      d.day_cycle = d.day_cycle ? null : { ms_per_game_hour: 60_000, start_hour: 8, apply_room_speed_effects: true };
      this.revalidateAndRender();
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-dayhr-step").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (!d.day_cycle) return;
        d.day_cycle.start_hour = (d.day_cycle.start_hour + Number(btn.dataset.delta) + 24) % 24;
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-hour-sec").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (!d.day_cycle) return;
        d.day_cycle.ms_per_game_hour = Number(btn.dataset.sec) * 1000;
        this.revalidateAndRender();
      });
    });

    this.root.querySelector("#st-w-dec")?.addEventListener("click", () => {
      if (d.workers.length > 1) {
        d.workers.pop();
        this.revalidateAndRender();
      }
    });
    this.root.querySelector("#st-w-inc")?.addEventListener("click", () => {
      d.workers.push(createRandomWorker(d));
      this.revalidateAndRender();
    });

    this.root.querySelectorAll<HTMLInputElement>(".st-mat-name").forEach((el) => {
      el.addEventListener("change", () => {
        const m = d.materials[Number(el.dataset.idx)];
        if (m) m.name_zh = el.value.trim() || m.name_zh;
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-mat-step").forEach((btn) => {
      btn.addEventListener("click", () => {
        const m = d.materials[Number(btn.dataset.idx)];
        if (!m) return;
        m.initial_stock = Math.max(0, m.initial_stock + Number(btn.dataset.delta));
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-mat-del").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (d.materials.length > 1) {
          d.materials.splice(Number(btn.dataset.idx), 1);
          this.revalidateAndRender();
        }
      });
    });

    const curRecipe = d.recipes[0];
    if (curRecipe) {
      this.root.querySelectorAll<HTMLButtonElement>(".st-pick-stage").forEach((btn) => {
        btn.addEventListener("click", () => {
          this.selectedStageIdx = Number(btn.dataset.idx);
          this.render();
        });
      });
      this.root.querySelector("#st-btn-add-stage")?.addEventListener("click", () => {
        curRecipe.stages.push({
          name_zh: `扩展工序 ${curRecipe.stages.length + 1}`,
          category: "prep",
          station_kind: "prep",
          manual_ms: 10_000,
          auto_ms: 15_000,
          consumables: {}
        });
        this.selectedStageIdx = curRecipe.stages.length - 1;
        this.revalidateAndRender();
      });
      const selStg = curRecipe.stages[this.selectedStageIdx];
      if (selStg && this.editMode) {
        this.root.querySelector<HTMLInputElement>("#st-stg-name")?.addEventListener("change", (ev) => {
          selStg.name_zh = (ev.currentTarget as HTMLInputElement).value.trim() || selStg.name_zh;
          this.revalidateAndRender();
        });
        this.root.querySelector<HTMLInputElement>("#st-stg-man")?.addEventListener("change", (ev) => {
          selStg.manual_ms = Math.max(1, Number((ev.currentTarget as HTMLInputElement).value) || 1) * 1000;
          this.revalidateAndRender();
        });
        this.root.querySelector<HTMLInputElement>("#st-stg-auto")?.addEventListener("change", (ev) => {
          const sec = Math.max(0, Number((ev.currentTarget as HTMLInputElement).value) || 0);
          selStg.auto_ms = sec > 0 ? sec * 1000 : null;
          this.revalidateAndRender();
        });
        this.root.querySelector("#st-stg-del")?.addEventListener("click", () => {
          if (curRecipe.stages.length > 1) {
            curRecipe.stages.splice(this.selectedStageIdx, 1);
            this.selectedStageIdx = Math.max(0, this.selectedStageIdx - 1);
            this.revalidateAndRender();
          }
        });
        this.root.querySelectorAll<HTMLButtonElement>(".st-stg-kind").forEach((btn) => {
          btn.addEventListener("click", () => {
            const sk = btn.dataset.sk as StationKind;
            selStg.station_kind = sk;
            selStg.category = (sk === "analytics" ? "analytics" : sk === "archive" ? "archive" : sk) as WorkCategory;
            this.revalidateAndRender();
          });
        });
      }
    }

    this.root.querySelectorAll<HTMLButtonElement>(".st-batch-prio").forEach((btn) => {
      btn.addEventListener("click", () => {
        const batches = groupOrdersIntoBatches(d.initial_orders);
        const b = batches[Number(btn.dataset.bidx)];
        if (!b) return;
        b.priority = btn.dataset.prio as OrderPriority;
        d.initial_orders = materializeOrderBatches(batches);
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-batch-step").forEach((btn) => {
      btn.addEventListener("click", () => {
        const batches = groupOrdersIntoBatches(d.initial_orders);
        const b = batches[Number(btn.dataset.bidx)];
        if (!b) return;
        b.count = Math.max(0, b.count + Number(btn.dataset.delta));
        d.initial_orders = materializeOrderBatches(batches.filter((x) => x.count > 0));
        this.revalidateAndRender();
      });
    });

    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-del").forEach((btn) => {
      btn.addEventListener("click", () => {
        d.scheduled_incidents?.splice(Number(btn.dataset.idx), 1);
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-time").forEach((btn) => {
      btn.addEventListener("click", () => {
        const inc = d.scheduled_incidents?.[Number(btn.dataset.idx)];
        if (!inc) return;
        inc.at_ms = Math.max(60_000, inc.at_ms + Number(btn.dataset.delta));
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-repair").forEach((btn) => {
      btn.addEventListener("click", () => {
        const inc = d.scheduled_incidents?.[Number(btn.dataset.idx)] as ScheduledIncidentDef | undefined;
        if (inc?.kind === "inject_station_fault") {
          inc.auto_repair_after_ms = inc.auto_repair_after_ms ? null : 45_000;
          this.revalidateAndRender();
        }
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-inc-qty").forEach((btn) => {
      btn.addEventListener("click", () => {
        const inc = d.scheduled_incidents?.[Number(btn.dataset.idx)];
        if (inc?.kind === "supply_delivery") {
          inc.quantity = Math.max(1, inc.quantity + Number(btn.dataset.delta));
          this.revalidateAndRender();
        }
      });
    });

    // Page 2 bindings (Storyteller)
    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-story").forEach((btn) => {
      btn.addEventListener("click", () => {
        const pid = btn.dataset.id as StorytellerPresetId;
        this.selectedStoryteller = pid;
        const preset = STORYTELLER_PRESETS.find((x) => x.id === pid);
        this.startInGodMode = Boolean(preset?.starts_god_mode);
        applyStorytellerPreset(d, pid);
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-lead-opt").forEach((btn) => {
      btn.addEventListener("click", () => {
        const sec = Number(btn.dataset.sec);
        d.procurement_lead_time_ms = sec > 0 ? sec * 1000 : null;
        this.revalidateAndRender();
      });
    });
    this.root.querySelectorAll<HTMLButtonElement>(".st-pol-mode").forEach((btn) => {
      btn.addEventListener("click", () => {
        const mode = btn.dataset.mode as "none" | "restock_only" | "full_auto";
        d.standing_policies = buildStandingPoliciesForMode(d, mode, d.procurement_lead_time_ms ?? 0);
        this.revalidateAndRender();
      });
    });

    // Page 3 bindings (Pawns)
    this.root.querySelectorAll<HTMLButtonElement>(".st-pick-pawn").forEach((btn) => {
      btn.addEventListener("click", () => {
        this.selectedWorkerIdx = Number(btn.dataset.idx);
        this.render();
      });
    });
    this.root.querySelector("#st-pawn-reroll-team")?.addEventListener("click", () => {
      const count = d.workers.length;
      d.workers = [];
      for (let i = 0; i < count; i++) d.workers.push(createRandomWorker(d, i));
      this.selectedWorkerIdx = 0;
      this.revalidateAndRender();
    });
    this.root.querySelector("#st-pawn-add")?.addEventListener("click", () => {
      d.workers.push(createRandomWorker(d));
      this.selectedWorkerIdx = d.workers.length - 1;
      this.revalidateAndRender();
    });
    this.root.querySelector("#st-pawn-del")?.addEventListener("click", () => {
      if (d.workers.length > 1) {
        d.workers.splice(this.selectedWorkerIdx, 1);
        this.selectedWorkerIdx = Math.max(0, this.selectedWorkerIdx - 1);
        this.revalidateAndRender();
      }
    });

    const selW = d.workers[this.selectedWorkerIdx];
    if (selW) {
      this.root.querySelector<HTMLInputElement>("#st-pawn-name")?.addEventListener("change", (ev) => {
        selW.name_zh = (ev.currentTarget as HTMLInputElement).value.trim() || selW.name_zh;
        this.revalidateAndRender();
      });
      this.root.querySelector("#st-pawn-reroll-one")?.addEventListener("click", () => {
        const fresh = createRandomWorker(d, this.selectedWorkerIdx);
        fresh.id = selW.id;
        fresh.start_pos = selW.start_pos;
        fresh.name_zh = randomChineseResearcherName(new Set(d.workers.filter((w) => w.id !== selW.id).map((w) => w.name_zh)));
        d.workers[this.selectedWorkerIdx] = fresh;
        this.revalidateAndRender();
      });
      this.root.querySelector("#st-btn-pick-worker-bp")?.addEventListener("click", () => {
        const wIdx = this.selectedWorkerIdx;
        this.close();
        this.onEnterBlueprint(d, wIdx);
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-pawn-shift").forEach((btn) => {
        btn.addEventListener("click", () => {
          const sh = SHIFT_TEMPLATES.find((s) => s.id === btn.dataset.shift);
          if (!sh) return;
          selW.initial_schedule = [...sh.hours];
          selW.shift_label_zh = sh.label_zh.split(" ")[0] ?? "常规班";
          this.revalidateAndRender();
        });
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-pawn-speed").forEach((btn) => {
        btn.addEventListener("click", () => {
          selW.walk_ms_per_tile = Number(btn.dataset.ms);
          this.revalidateAndRender();
        });
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-pawn-brush").forEach((btn) => {
        btn.addEventListener("click", () => {
          this.activeScheduleBrush = btn.dataset.brush as TimeAssignment;
          this.render();
        });
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-pawn-hour").forEach((btn) => {
        btn.addEventListener("click", () => {
          const h = Number(btn.dataset.hr);
          if (!selW.initial_schedule || selW.initial_schedule.length !== 24) {
            selW.initial_schedule = [...SHIFT_TEMPLATES[0]!.hours];
          }
          selW.initial_schedule[h] = this.activeScheduleBrush;
          this.revalidateAndRender();
        });
      });
      this.root.querySelectorAll<HTMLButtonElement>(".st-pawn-prio").forEach((btn) => {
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
  }
}
