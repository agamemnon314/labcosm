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
4. **纯原生 Windows 桌面端 `pd-world.exe`（`crates/sim-desktop`，零浏览器 / 零 HTTP 服务）**：
   - 基于 `eframe/egui` `0.29.1` + OpenGL `glow` + Windows CJK 系统字体（`Deng.ttf` / `msyh.ttc` / `simhei.ttf`）与 Win32 文件对话框直接链接 `sim-core` 编译出独立 `pd-world.exe`（位于仓库根且已列入 `.gitignore`）。
   - 完整实现 RimWorld 风格 HUD（资源读数、科研人员头像栏、4 页签检查器与 Gizmos、`AlertsStack`、`Policies/Architect/Work/Schedule/Bills/Flow/Saves/Log` 8 大功能抽屉、`Esc` 系统菜单）、3 步立项向导、`ScenPart` + 实时底图预览、全屏实景 `蓝图测绘模式` 及 `10×` AI 策略回放。
5. **全套自动化与双端实机验收**：
   - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`（28/28，含 `sim-core` 25/25 与 `sim-desktop` 3/3）、`node scripts/demo-heuristic-agent.mjs`、`npm --prefix web run check`、`build`、`test`（5/5，含 `T27`）、`test:e2e` 全部通过。
   - 原生桌面端通过 `pd-world.exe --smoke-screenshot` 实机 OpenGL 渲染并视觉复核全部 3 张高清截图（玩法主界面、`1. 剧本设定` 向导、全屏实景 `蓝图测绘模式`）。
   - Web 端 `http://127.0.0.1:8000/` 在 `1440×900` 实机浏览器完成三步立项流、`实地蓝图测绘`、`Policies`、`God Mode` 与 `10×` AI 回放验收。

## 后续工作（本轮之外）
- 仓库根许可证（`LICENSE`）待项目负责人决策后补充；
- 可选扩展基于当前 `agent-session` 协议的 LLM / RL 智能体自动调参评测对比基准（Agent Arena）。
