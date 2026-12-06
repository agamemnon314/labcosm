# PD Lab World v0.4

基于离散事件仿真（DES）与 RimWorld / Factorio 机制启发的工艺开发（PD）实验室模拟世界。同一套 Rust 世界内核（`sim-core`）与**同一套跨平台 Rust 客户端（`crates/sim-app`，`eframe/egui` + OpenGL / WebGL2）**通过薄平台适配层（`platform/{native, web}`）统一驱动 **Windows / macOS / Linux 原生桌面应用（`pd-world`）** 与 **浏览器 WebGL2 WASM 客户端（`web/pkg_app/sim_app`）**，不再维护多套重复 UI；同时提供无界面命令行（`sim-cli`）、外接智能体会话协议（`sim-cli agent-session`）及专用于 Node/WASM 对齐测试的 `sim-wasm` 无头 SDK。

> 工程规格与阶段验收计划保留在 [PD_LAB_RUST_CODEX_PLAN.md](PD_LAB_RUST_CODEX_PLAN.md) 与 [TASKS.md](TASKS.md)；RimWorld Clean-Room 架构映射见 [docs/research/rimworld-architecture-mapping.md](docs/research/rimworld-architecture-mapping.md)。

## v0.4 核心新增特性（模拟 · 策略 · 剧本编辑 · 上帝模式分离 + 人机同权 Agent 接口）

- **三环权限严格隔离（Ring 0 模拟 / Ring 1 运营策略 / Ring 2 导演与剧本编辑）**：
  - 默认以**纯净运营模式（`AuthorityLevel::AgentPolicy`）**开局，人类与外部 AI 智能体处于 100% 同等动作权限集合（`LegalActionSpace`），局内默认隐藏作弊型 `Architect` 建造与 `[GOD]` 故障注入/瞬时拆改控件；
  - 仅在菜单显式打开 **God Mode（`SetGodMode`）** 时才解锁 `[GOD] 建造 Architect`、空投物料（`DirectorGrantMaterial`）、增派/移除人员（`SpawnWorker`/`RemoveWorker`）、故障注入与导出再创作，并打上不可擦除的 `god_mode_tainted` 标记。
- **声明式常驻策略 + Storyteller 预定突发事件流**（`crates/sim-core/src/policy.rs`）：支持自动安全库存请购（含可选到货提前期 `procurement_lead_time_ms` / `MaterialDelivered`）、工序积压备用机自动启停（`BacklogStandbyRule`）、脏台清洁提权（`DirtyCleaningBoostRule`）与可编排剧本事件流（`ScheduledIncidentDef`）。
- **RimWorld 原生三步剧本立项流 + 全屏实景蓝图测绘**（[crates/sim-app/src/wizard.rs](crates/sim-app/src/wizard.rs)、[crates/sim-app/src/blueprint.rs](crates/sim-app/src/blueprint.rs)）：按 `Page_SelectScenario / Page_ScenarioEditor`（`Listing_ScenEdit` `ScenPart` 模块卡 + `编辑模式` + 浮动规则菜单 + 实时实景微缩底图） → `Page_SelectStoryteller`（4 组运行规程与交期预设） → `Page_ConfigureStartingPawns`（三栏团员编制、24h 排班与团队工种覆盖检查）顺序立项；支持一键进入全屏主画布进行建筑与设备实时测绘校验，桌面端与浏览器共用同一套 Rust 实现。
- **同源人机智能体协议与双端 AI 观战回放**（`crates/sim-cli/src/main.rs`、[crates/sim-app/src/replay.rs](crates/sim-app/src/replay.rs)）：新增 `sim-cli agent-session` JSON-Lines 交互模式（`observe` / `legal_actions` / `act` / `step_next_event` / `step_until` / `fork_rollout` / `export_log`），附带可跑通 `pd_campus_v3` `8/8` 委托的启发式策略演示脚本 `scripts/demo-heuristic-agent.mjs` 与应用内 **AI Demo 回放（10×）**。

## v0.3 基础核心特性（保留并 100% 兼容 v0.2）

- **可扩建房间拓扑与 RimWorld `RoomStats` 修正**（`crates/sim-core/src/rooms.rs`）：支持通过即时建造（`PaintTiles` / `PlaceStation` / `DemolishStation`）打通、砌墙隔断与利用东侧预留扩建区（`Outdoor`，`x >= 34`）；围绕 `door`/`wall`/`outdoor` 自动进行 4 邻接洪泛围合检测，划分 `sterile_lab`（`1.05×` 工速加成）、`dirty_lab` / `contaminated_lab`（`0.85×` 污染降速）等房间角色并实时检验寻路安全（拒绝困住人员或阻断在行路径的施工）。
- **14 类 `StationKind` 与 6 步单抗 PD 工艺链 + 园区生活考勤设施**：支持配液制备（`BufferPrep`）、样品制备（`Prep`）、离心收获（`Centrifuge`）、层析纯化（`Chromatography`）、超滤换液（`Tff`）、分析检测（`Analytics`）、归档（`Archive`），以及门禁（`CampusGate`）、考勤打卡机（`Timeclock`）、员工餐厅（`Cafeteria`）、休息角（`Lounge`）、独立卫生间（`Restroom`）。
- **跨天昼夜周期、24h 排班表与生理需求/摸鱼行为树**（`crates/sim-core/src/think_tree.rs`）：采用固定点整数累计器维持任意推进分块哈希一致（`T13`）；`ThinkNode_PrioritySorter` 基于 `Schedule`（`Work` / `Joy` / `Sleep` / `Anything`）及 `Food / Rest / Joy / Bladder` 四维需求驱动打卡上下班安全交接、用餐、如厕、茶歇与低娱乐度工时摸鱼（支持玩家通过 `NudgeWorker` 督促返岗）。
- **RimWorld 原生风全屏游戏 HUD**：顶部研究员肖像与微需求条、左上多物料读数、左下 `需求与环境` 子页与 Gizmos、右侧实时可点击 `AlertsStack`、`1×/3×/10×/30×` 速度控制、房间洁净透视开关、`Architect` 蓝图与 `R` 旋转朝向、以及 `24h Schedule` 笔刷与整行复制粘贴面板。

## 仓库结构

- `crates/sim-core`：纯 Rust 确定性离散事件世界内核（整数模拟毫秒、不可重用 ID、纯 Rust SHA-256 canonical hash、4 邻接 BFS、原子多资源预占 `try_reserve_all`、物料守恒账本、房间围合拓扑与昼夜行为树、完整快照与分支对比）
- `crates/sim-app`：统一跨平台客户端（`eframe/egui` `0.29.1` + OpenGL `glow` / WebGL2），直接链接 `sim-core`，包含全套 HUD（`hud.rs`）、矢量材质与小人肖像（`sprites.rs`、`lab_props.rs`、`canvas.rs`）、三步立项向导（`wizard.rs`）、实景蓝图测绘（`blueprint.rs`）与策略回放（`replay.rs`）；通过薄平台适配层 `platform/{mod.rs, native.rs, web.rs}` 统一对接 Windows（Win32 文件框 + 系统字体）、macOS（`osascript` + 系统字体）、Linux（`zenity`/`kdialog` + 系统字体）和浏览器（`localStorage` + `<input type="file">` / Blob 下载 + `cjk-ui.ttf`）。
- `crates/sim-cli`：命令行校验、运行、命令重放、快照验证、分支比较与性能基准工具
- `crates/sim-wasm`：面向 Node/WASM 自动化一致性测试（`T13/T16/T17/T19/T20/T27`）的无头 `wasm-bindgen`（`=0.2.130`）绑定层
- `web/`：极薄的浏览器 WebGL2 宿主壳（`index.html`、`src/main.ts`、`src/styles.css` 加载 `web/pkg_app/sim_app` 与 `./fonts/cjk-ui.ttf`），以及保留用于自动化无头一致性测试的 `web/src/world-client.ts`（已清理全部 13 个重复前端 UI/Canvas 渲染模块）
- `scenarios/`：`pd_campus_v3`（默认）、`pd_baseline`、`single_order`、`blocked_analysis`、`cleaning_contention`、`fault_recovery`、`analysis_capacity_controlled`、`stress_synthetic`
- `fixtures/commands/`：`fault_recovery.json`、`branch_a.json`、`branch_b.json`、`agent_campus_v3_demo.json`
- `docs/`：架构决策（`adr/`）、机制研究与来源台账（`research/`）、时间与业务规格（`spec/`）、验收报告（[docs/verification.md](docs/verification.md)）、性能基准（[docs/benchmarks.md](docs/benchmarks.md)）与已知限制（[docs/known-limitations.md](docs/known-limitations.md)）

## 环境前提

- Rust `1.100.1`（含 `rustfmt`、`clippy`、`wasm32-unknown-unknown` target，见 [rust-toolchain.toml](rust-toolchain.toml)）
- `wasm-bindgen-cli` `0.2.130`（与 `Cargo.toml` 中 `wasm-bindgen = "=0.2.130"` 严格一致）
- Node.js `>= 24` / npm `>= 11` / Python `>= 3.10`

### 本机便携工具链（Windows）
若工具安装在上级 `..\..\tools\pd-world`，请使用仓库内置包装脚本执行下述任意命令（如 `.\scripts\dev-run.cmd cargo test --workspace --locked`）。macOS / Linux 或系统全局已安装工具时直接运行对应命令即可。

## 快速验证、构建与运行

### 0. 纯原生桌面版直连启动（零浏览器 / 零服务器 EXE）
项目根目录可直接使用或重新构建独立 Windows 可执行文件 [`pd-world.exe`](pd-world.exe)：
- **直接双击启动**：双击仓库根目录 `pd-world.exe`，直接打开 OpenGL 原生桌面窗口开玩（无需浏览器、无需 Python HTTP 服务、无需任何外置静态文件）。
- **源码编译或直接运行 Release**：
```bash
cargo run --release -p sim-app --bin pd-world --locked
# 或重新构建 Release 二进制：
cargo build --release -p sim-app --bin pd-world --locked
```
- 所有内置标准剧本与 AI 演示决策轨迹均通过 `include_str!` 编译进可执行文件内；在向导中点击「存为本地剧本」会保存在 `saved_scenarios/`（已加入 `.gitignore`）。

### 1. 代码检查与测试
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check -p sim-wasm --target wasm32-unknown-unknown --locked
cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings
```

### 2. CLI 无界面推演、重放、快照与分支比较
```bash
cargo run -p sim-cli --release --locked -- validate scenarios/pd_campus_v3.json
cargo run -p sim-cli --release --locked -- run scenarios/pd_campus_v3.json --until-ms 2880000 --out artifacts/campus_v3.json
cargo run -p sim-cli --release --locked -- run scenarios/pd_baseline.json --until-ms 86400000 --out artifacts/baseline.json
cargo run -p sim-cli --release --locked -- run scenarios/blocked_analysis.json --until-ms 7200000 --out artifacts/checkpoint.json --snapshot-out artifacts/world.snapshot.json
cargo run -p sim-cli --release --locked -- replay scenarios/pd_baseline.json fixtures/commands/fault_recovery.json --until-ms 86400000 --out artifacts/replay.json
cargo run -p sim-cli --release --locked -- verify-snapshot artifacts/world.snapshot.json
cargo run -p sim-cli --release --locked -- compare artifacts/world.snapshot.json fixtures/commands/branch_a.json fixtures/commands/branch_b.json --until-ms 86400000 --out artifacts/comparison.json
cargo run -p sim-cli --release --locked -- benchmark --out artifacts/benchmarks.json

# AI 智能体会话（JSON-Lines 标准输入输出）与启发式策略 Demo
cargo build --release --bin sim-cli --locked
node scripts/demo-heuristic-agent.mjs
cargo run -p sim-cli --release --locked -- agent-session scenarios/pd_campus_v3.json --record-out artifacts/agent_log.json
```

### 3. 构建 WASM 与静态 Web 客户端并本地运行
```bash
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run check
npm --prefix web run test
npm --prefix web run build
npm --prefix web run test:e2e
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```
启动后在浏览器访问 `http://127.0.0.1:8000/`（不支持直接双击 `file://` 打开 HTML）。

## 部署与安全边界说明
- `web/dist/` 为自包含静态构建产物（包含 `pkg_app/sim_app_bg.wasm` 与打包字体 `fonts/cjk-ui.ttf`），运行时不请求外部 CDN、字体或远程 API。
- 静态服务器须为 `.wasm` 返回 `application/wasm` MIME 类型（Python 3.10+ 标准 `http.server` 默认支持），不要为演示放宽浏览器安全策略。
- 浏览器宿主在 WebGL2/WASM 初始化或运行时异常时会通过 `#wasm-fatal-overlay` 显式报错阻断，headless `WorldClient` 缺失 WASM 时亦会在 `tests/world-client.test.mjs` 中抛出显式 `WasmLoadError`，绝不切换回假数据或 JS 仿真。
