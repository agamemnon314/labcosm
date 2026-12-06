# CURRENT_STATE

- 当前里程碑：**M0（已完成，即将进入 M1）**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. 检查工作区目录结构、`dev.cmd`、`ENVIRONMENT.md`、`rust-toolchain.toml` 与 git 状态（保护已有文件不变）。
2. 验证便携工具链：`rustc 1.100.1`、`cargo 1.100.1`、`rustfmt 1.11.0`、`clippy 0.1.100`、`wasm32-unknown-unknown`、`wasm-bindgen 0.2.130`、`node v24.23.0`、`npm 11.21.3`、`tsc 7.0.2`、`git 2.56.1`、`python3 3.13.14`。
3. 建立非交互执行包装脚本 [scripts/dev-run.cmd](scripts/dev-run.cmd)。
4. 冻结 M0 规格与治理文档：
   - [docs/research/source-register.md](docs/research/source-register.md)
   - [docs/adr/0001-architecture-and-determinism.md](docs/adr/0001-architecture-and-determinism.md)
   - [docs/spec/time-and-command-semantics.md](docs/spec/time-and-command-semantics.md)
   - [docs/spec/scope-and-scenarios.md](docs/spec/scope-and-scenarios.md)
   - [THIRD_PARTY.md](THIRD_PARTY.md)

## 最近决策
- 采用 3-crate 结构（`sim-core`、`sim-cli`、`sim-wasm`）+ 零框架 TypeScript/Canvas2D Web 客户端。
- 在 `sim-core` 内实现零依赖纯 Rust FIPS 180-4 SHA-256，用于 native 与 WASM 一致的 canonical hash（`sha256:v1:<hex>`）。
- 外部命令严格采用 `after_settle` 语义；重放逐条调用 `advance_to -> apply_command_now`。

## 已知问题 / 约束
- 本机无 MSVC，Rust 使用 `x86_64-pc-windows-gnu` 工具链；仅引入纯 Rust crates（`serde`、`serde_json`、`wasm-bindgen`），不引入需要原生 C/C++ 编译的依赖。
- 相邻目录无旧 `v0.1` 源码，M0–M6 完全依据 `PD_LAB_RUST_CODEX_PLAN.md` 独立实现。

## 下一项可执行任务
- 进入 **M1**：创建 Root `Cargo.toml` 与 `crates/{sim-core,sim-cli,sim-wasm}`，生成 `Cargo.lock`，实现时间/ID/SHA-256/事件堆/空间/资源/单订单纵向切片，并用 native CLI、wasm32 与最小 Web 页面验证手算时刻 `T01`。
