# v0.4 交付状态原始记录

- 当前版本：**v0.4（模拟 · 运营策略 · 剧本编辑 · 上帝模式三环分离 + 人机同权 AI Agent 会话与轨迹回放）**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. **三环权限架构与策略引擎（v0.4，100% 兼容 v0.2/v0.3 既有哈希）**：
   - 新增 [crates/sim-core/src/policy.rs](../../crates/sim-core/src/policy.rs)：`StandingPolicySet`（安全库存自动请购含可选 `procurement_lead_time_ms` 到货延迟、工序积压备用机自动启停、脏台优先清洁）、`ScheduledIncidentDef`（预定故障/急单/补给事件流）、`Scenario::validate_report` 与 `World::export_as_scenario`。
   - 新增 [crates/sim-core/src/agent.rs](../../crates/sim-core/src/agent.rs)：`CommandDomain`、`AuthorityLevel::{AgentPolicy, DirectorGodMode}`、`LegalActionSpace`（`entity_affordances` + `global_actions`）、`AgentScorecard`，通过 `World::apply_command_checked` 严格隔离纯运营动作与导演作弊动作，并将任何导演介入标记为 `god_mode_tainted`。
2. **CLI Agent 会话、WASM 校验导出与启发式 AI Demo**：
   - [crates/sim-cli/src/main.rs](../../crates/sim-cli/src/main.rs)：新增 `sim-cli agent-session <scenario.json>` JSON-Lines 交互协议，附带 [scripts/demo-heuristic-agent.mjs](../../scripts/demo-heuristic-agent.mjs) 跑通 `pd_campus_v3`（`8/8` 完工且 `tainted=false`）并导出 `fixtures/commands/agent_campus_v3_demo.json`。
   - [crates/sim-wasm/src/lib.rs](../../crates/sim-wasm/src/lib.rs)：暴露 `validate_scenario_json`、`apply_ui_command_json`、`legal_actions_json`、`export_scenario_json`。
3. **单一跨平台 Rust 客户端 + 薄平台对接层（`crates/sim-app` + `platform/{native, web}`）**：
   - 将桌面前端迁入 [crates/sim-app](../../crates/sim-app) 并抽离平台硬件/OS 抽象层 [crates/sim-app/src/platform](../../crates/sim-app/src/platform/mod.rs)（`native.rs` 覆盖 Windows / macOS / Linux 系统字体、本地 `saved_scenarios/` 与原生文件对话框；`web.rs` 覆盖浏览器 `localStorage`、`<input type="file">` 导入与 Blob 下载），使 Windows / macOS / Linux 原生 `pd-world` 与浏览器 WebGL2 WASM（`web/pkg_app/sim_app`）运行完全一致的 Rust `egui` UI、矢量材质、小人与肖像，彻底消除跨端双写。
   - 清理退休 `web/src/` 中全部 13 个重复 TypeScript UI/Canvas/Sprite 模块，仅保留极薄 WebGL2 宿主（[web/index.html](../../web/index.html)、[web/src/main.ts](../../web/src/main.ts)、[web/src/styles.css](../../web/src/styles.css)）以及专用于无头 WASM 一致性测试的 [web/src/world-client.ts](../../web/src/world-client.ts)（`crates/sim-wasm`）。
4. **全套自动化与跨平台实机验收**：
   - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings`、`cargo test --workspace --locked`（28/28，含 `sim-core` 25/25 与 `sim-app` 3/3）、`node scripts/demo-heuristic-agent.mjs`、`npm --prefix web run check`、`build`、`test`（5/5，含 `T27`）、`test:e2e` 全部通过。
   - 原生桌面端通过 `pd-world.exe --smoke-screenshot` 实机 OpenGL 渲染并视觉复核输出；浏览器端 `http://127.0.0.1:8000/?v=unified_rust` 实机验证 WebGL2 `sim-app` 画布、`simhei.ttf` 中文排版、`Policies` 点击交互与 0 控制台报错，双端视觉与功能 100% 同源一致。

## 后续工作（本轮之外）
- 仓库根许可证（`LICENSE`）待项目负责人决策后补充；
- 可选扩展基于当前 `agent-session` 协议的 LLM / RL 智能体自动调参评测对比基准（Agent Arena）。
