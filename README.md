# PD Lab World v0.2

基于离散事件仿真（DES）与 RimWorld / Factorio 机制启发的工艺开发（PD）实验室模拟世界。同一套 Rust 规则内核（`sim-core`）同时驱动无界面命令行（`sim-cli`）与浏览器 WASM 客户端（`sim-wasm` + TypeScript/Canvas 2D）。

> 工程规格与阶段验收计划保留在 [PD_LAB_RUST_CODEX_PLAN.md](PD_LAB_RUST_CODEX_PLAN.md) 与 [TASKS.md](TASKS.md)；当前环境说明见 [ENVIRONMENT.md](ENVIRONMENT.md)。

## 仓库结构

- `crates/sim-core`：纯 Rust 确定性离散事件世界内核（整数模拟毫秒、强类型不可重用 ID、纯 Rust SHA-256 canonical hash、4 邻接确定性 BFS、原子多资源预占 `try_reserve_all`、物料守恒账本、完整快照与分支对比）
- `crates/sim-cli`：命令行校验、运行、命令重放、快照验证、分支比较与性能基准工具
- `crates/sim-wasm`：`wasm-bindgen`（`=0.2.130`）薄绑定层（JSON 字符串边界 + JS 安全整数时间检查）
- `web/`：TypeScript + Canvas 2D 中文游戏式客户端（顶部殖民者状态栏、`Work 1-4` 工作优先级矩阵、`[Alt]` 预占连线与背压箭头透视、单槽输出 `[1/1]` 与状态灯、Gizmo 指令按钮、快照与双分支对比）
- `scenarios/`：`single_order`、`pd_baseline`、`blocked_analysis`、`cleaning_contention`、`fault_recovery`、`analysis_capacity_controlled`、`stress_synthetic`
- `fixtures/commands/`：`fault_recovery.json`、`branch_a.json`、`branch_b.json`
- `docs/`：架构决策（`adr/`）、机制研究与来源台账（`research/`）、时间与业务规格（`spec/`）、验收报告（[docs/verification.md](docs/verification.md)）、性能基准（[docs/benchmarks.md](docs/benchmarks.md)）与已知限制（[docs/known-limitations.md](docs/known-limitations.md)）

## 环境前提

- Rust `1.100.1`（含 `rustfmt`、`clippy`、`wasm32-unknown-unknown` target，见 [rust-toolchain.toml](rust-toolchain.toml)）
- `wasm-bindgen-cli` `0.2.130`（与 `Cargo.toml` 中 `wasm-bindgen = "=0.2.130"` 严格一致）
- Node.js `>= 24` / npm `>= 11` / Python `>= 3.10`

### 本机便携工具链（Windows）
若工具安装在上级 `..\..\tools\pd-world`，请使用仓库内置包装脚本执行下述任意命令（如 `.\scripts\dev-run.cmd cargo test --workspace --locked`），或先双击 `.\dev.cmd` 打开预配置终端。macOS / Linux 或系统全局已安装工具时直接运行对应命令即可。

## 快速验证、构建与运行

### 1. 代码检查与测试
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check -p sim-wasm --target wasm32-unknown-unknown --locked
```

### 2. CLI 无界面推演、重放、快照与分支比较
```bash
cargo run -p sim-cli --release --locked -- validate scenarios/pd_baseline.json
cargo run -p sim-cli --release --locked -- run scenarios/pd_baseline.json --until-ms 86400000 --out artifacts/baseline.json
cargo run -p sim-cli --release --locked -- run scenarios/blocked_analysis.json --until-ms 7200000 --out artifacts/checkpoint.json --snapshot-out artifacts/world.snapshot.json
cargo run -p sim-cli --release --locked -- replay scenarios/pd_baseline.json fixtures/commands/fault_recovery.json --until-ms 86400000 --out artifacts/replay.json
cargo run -p sim-cli --release --locked -- verify-snapshot artifacts/world.snapshot.json
cargo run -p sim-cli --release --locked -- compare artifacts/world.snapshot.json fixtures/commands/branch_a.json fixtures/commands/branch_b.json --until-ms 86400000 --out artifacts/comparison.json
cargo run -p sim-cli --release --locked -- benchmark --out artifacts/benchmarks.json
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
- `web/dist/` 为自包含静态构建产物，运行时不请求外部 CDN、字体或远程 API。
- 静态服务器须为 `.wasm` 返回 `application/wasm` MIME 类型（Python 3.10+ 标准 `http.server` 默认支持），不要为演示放宽浏览器安全策略。
- 若需检验 WASM 失效拦截逻辑，可访问 `http://127.0.0.1:8000/?wasm_url=./pkg/missing.wasm`，界面将显式弹出阻塞错误提示，绝不切换回假数据或 JS 仿真。
