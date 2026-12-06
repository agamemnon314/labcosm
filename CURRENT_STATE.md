# CURRENT_STATE

- 当前里程碑：**M1（已完成），进入 M2/M3 完整验收与验证**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. 完成 Rust workspace（`Cargo.toml`, `Cargo.lock`）与三 crate：`sim-core`、`sim-cli`、`sim-wasm`。
2. 完成确定性 DES 内核：整数毫秒 `SimTime`、强类型不可重用 ID、纯 Rust SHA-256 canonical hash、全序事件堆、确定性 BFS 寻路（含单源距离表优化）、原子多资源预占 `try_reserve_all`、物料守恒账本、人机解耦作业与单槽输出、故障暂停/generation 失效、完整快照与分支比较。
3. 生成全套 7 个场景与命令夹具，并通过 `sim-cli validate` 全部校验。
4. 构建 WASM（`web/pkg/`）和静态 Web 应用（`web/dist/`），并通过 Node WASM 与 native CLI 哈希一致性测试（`npm --prefix web run test` 4/4 通过）。

## 最近验证命令与结果
- `cargo fmt --all -- --check`：通过
- `cargo clippy --workspace --all-targets --locked -- -D warnings`：通过（0 警告）
- `cargo test --workspace --locked`：6/6 通过（含 `T01` 手算时刻与精确人员/设备分项毫秒守恒、`T04`、`T05/T03`、`T10`）
- `npm --prefix web run check` & `test` & `build`：均通过，4/4 WASM parity 与故障拦截测试通过

## 下一项可执行任务
- **M2 / M3**：补充并运行 `T02`–`T12` 与 `T18` 完整集成验收测试（含无效场景拒绝、缺料与补料恢复、`AddOrder` 收样口径、下游全关阻塞与恢复、清洁工具争夺、停用人员、故障 `generation` 失效与 `after_settle` 同刻边界），更新 `TASKS.md` 并提交 M2/M3 检查点。
