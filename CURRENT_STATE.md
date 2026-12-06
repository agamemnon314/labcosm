# CURRENT_STATE

- 当前版本：**v0.4（模拟 · 运营策略 · 剧本编辑 · 上帝模式三环分离 + 人机同权 AI Agent 会话与轨迹回放）**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. **三环权限架构与策略引擎（v0.4，100% 兼容 v0.2/v0.3 既有哈希）**：
   - 新增 [crates/sim-core/src/policy.rs](crates/sim-core/src/policy.rs)：`StandingPolicySet`（安全库存自动请购含可选 `procurement_lead_time_ms` 到货延迟、工序积压备用机自动启停、脏台优先清洁）、`ScheduledIncidentDef`（预定故障/急单/补给事件流）、`Scenario::validate_report` 与 `World::export_as_scenario`。
   - 新增 [crates/sim-core/src/agent.rs](crates/sim-core/src/agent.rs)：`CommandDomain`、`AuthorityLevel::{AgentPolicy, DirectorGodMode}`、`LegalActionSpace`（`entity_affordances` + `global_actions`）、`AgentScorecard`，通过 `World::apply_command_checked` 严格隔离纯运营动作与导演作弊动作，并将任何导演介入标记为 `god_mode_tainted`。
2. **CLI Agent 会话、WASM 校验导出与启发式 AI Demo**：
   - [crates/sim-cli/src/main.rs](crates/sim-cli/src/main.rs)：新增 `sim-cli agent-session <scenario.json>` JSON-Lines 交互协议，附带 [scripts/demo-heuristic-agent.mjs](scripts/demo-heuristic-agent.mjs) 跑通 `pd_campus_v3`（`8/8` 完工且 `tainted=false`）并导出 `fixtures/commands/agent_campus_v3_demo.json`。
   - [crates/sim-wasm/src/lib.rs](crates/sim-wasm/src/lib.rs)：暴露 `validate_scenario_json`、`apply_ui_command_json`、`legal_actions_json`、`export_scenario_json`。
3. **RimWorld 原生三步剧本立项流 + 全屏实景蓝图测绘 + 游戏化 HUD**：
   - 新增 [web/src/scenario-preview.ts](web/src/scenario-preview.ts)、[web/src/blueprint-editor.ts](web/src/blueprint-editor.ts)，重写 [web/src/scenario-studio.ts](web/src/scenario-studio.ts) 实现真正的三步立项流（`剧本设定` `ScenPart` 部件栈 + `编辑模式` + `LabRenderer` 真实微缩预览 → `运行规程` 叙事者卡片 → `科研团队` 三栏配置与工种覆盖检查）与全屏实景主画布蓝图测绘模式；清理 `policies-drawer.ts` / `inspector.ts` / `architect.ts` / `controls.ts` 内全部英文开发调试字样与 `ms` 原始数值。
4. **全套自动化与真机浏览器验收**：
   - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`（25/25，含 `T01`–`T26`）、`node scripts/demo-heuristic-agent.mjs`、`npm --prefix web run check`、`build`、`test`（5/5，含 `T27`）、`test:e2e` 全部通过。
   - `http://127.0.0.1:8000/` 在 `1440×900` 实机浏览器完成三步立项流（`Page 1`、`Page 2`、`Page 3` 2×12 作息网格）、全屏实景 `实地蓝图测绘`（含房间洁净度叠加、画布选中改配、工具坞切换）、`Policies` 条例配置、`God Mode` 增派与 `10×` 智能体回放验收（`0` 报错、`0` `<select>`、`0` `<textarea>`）。

## 后续工作（本轮之外）
- 仓库根许可证（`LICENSE`）待项目负责人决策后补充；
- 可选扩展基于当前 `agent-session` 协议的 LLM / RL 智能体自动调参评测对比基准（Agent Arena）。
