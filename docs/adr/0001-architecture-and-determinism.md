# ADR-0001：架构边界、确定性内核与跨平台契约

- 状态：已采纳（M0 基线）；客户端架构由 [ADR-0002](0002-unified-client.md) 更新
- 日期：2026-12-06
- 关联文档：[PD_LAB_RUST_CODEX_PLAN.md](../archive/PD_LAB_RUST_CODEX_PLAN.md), [time-and-command-semantics.md](../spec/time-and-command-semantics.md)

## 背景

PD Lab World v0.2 要求同一套业务规则同时服务于无界面 CLI（native Windows/Linux/macOS）与浏览器游戏式界面（WASM），并支持：
- 任意推进分块一致；
- 进行中快照保存与事务式恢复；
- 命令日志逐条重放；
- 从同一快照分叉多条干预路线并做公平比较；
- native 与 WASM 产出完全相同的状态哈希（`canonical hash`）。

## 决策

### 1. 三 Crate 分层架构
- `crates/sim-core`：纯 Rust 离散事件内核（`#![forbid(unsafe_code)]`），不依赖文件系统、网络、系统时钟、DOM、Canvas 或 CLI 解析。仅依赖 `serde` 与 `serde_json`。
- `crates/sim-cli`：命令行运行器（`validate`、`run`、`replay`、`verify-snapshot`、`compare`、`benchmark`），负责文件 I/O、stderr 诊断与 stdout 机器可读 JSON 输出。
- `crates/sim-wasm`：`wasm-bindgen`（锁定 `=0.2.130`）薄绑定层，在 JS 边界使用 JSON 字符串与受约束的 JS 安全整数时间（`<= 9_007_199_254_740_991`），无第二套业务状态。

### 2. 确定性与无浮点核心
- 所有模拟时间采用 `SimTime(u64)` 整数毫秒；所有物料数量、网格坐标与时长均为整型。
- `sim-core` 中全面使用 `BTreeMap` / `BTreeSet` 与有序 `Vec`，禁止使用依赖随机 HashSeed 的 `HashMap` / `HashSet`，禁止使用 `DefaultHasher` 或墙钟时间。
- 路径寻路采用固定四邻接顺序 `[North, East, South, West]` 的确定性 BFS。

### 3. 纯 Rust Canonical Hash（`pd-world-canonical-v1`）
- 在 `sim-core::hash` 中实现零外部密码库依赖的 FIPS 180-4 SHA-256，并对标准 NIST 向量进行单元测试。
- `World::state_hash()` 对规范化序列化的 `CanonicalWorldState`（包含场景定义、时间、全部有序实体、ID 计数器、下一命令序号、事件队列、挂起派工标志、阻塞计时起始、累计基准统计）计算 `"sha256:v1:<hex>"`。
- 明确排除现实墙钟、展示日志裁剪（`audit_log` 独立保存）、性能计时与 UI 相机/插值坐标。

### 4. Web 前端零外网构建路线
- 采用无重框架的 TypeScript（`7.0.2`）+ HTML5 Canvas 2D。
- `wasm-bindgen --target web` 输出至 `web/pkg/`，并通过 `web/scripts/` 构建至自包含的离线静态目录 `web/dist/`（包含本地编译的 JS、WASM、CSS、场景 JSON 与命令夹具）。
- 若 WASM 加载失败，前端必须展示明确阻塞错误面板，严禁切回假数据或 JS 模拟。

### 5. 工具链与锁定
- Rust 工具链锁定 `1.100.1`（`rustfmt`、`clippy`、`rust-analyzer`、`wasm32-unknown-unknown`）。
- `wasm-bindgen` CLI 与 crate 严格锁定 `=0.2.130`。
- 通过 `Cargo.lock` 与 `web/package-lock.json` 锁定全量依赖版本。

## 后果
- `sim-core` 体积小、编译快、跨 native/wasm32 行为 100% 同构；
- 若未来需要支持不等代价地形，只需替换 `spatial.rs` 内的寻路算法为整数代价确定性 A*，不改变外部契约；
- 若未来引入随机数或更改状态序列化结构，必须显式升级 `canonical_hash_version` 与 `snapshot.schema_version`。
