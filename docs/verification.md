# PD World — 验收与实测记录（当前阶段 `S1–S10 + S10.1 + S10.2 + S10.3`）

> `legacy-v0.4`（引擎 `0.3.0`）历史基线的 `T01`–`T27` 记录已随代码封存至标签 `legacy-v0.4`；当前主干仅宣称已实际实现的阶段与本轮实际运行通过的验证项。

## 2026-12-08：`S1–S10.3` 实测汇总（Rust `57/57` + 架构护栏 `0` 违规 + Web `8/8` + E2E）

### 1. 分阶段核心内核手算与反例测试（`cargo test --workspace --locked`，`57/57` 通过）

| 测试套件 | 用例数 | 核对核心边界 | 实测结果 |
| --- | --- | --- | --- |
| `sim-core` 单元测试 | **2/2** | `subtick_progress` 亚刻小数累积无副作用；`NavigationGrid` 连通性与最优路径长度与参考 BFS 全盘一致 | **通过** |
| [`golden_behavior.rs`](../crates/sim-core/tests/golden_behavior.rs) | **1/1（60 轨迹）** | `15` 个场景 × `4` 条轨迹（`1` 正常推进 + `3` 固定种子随机命令流 + `t=25/100` 快照重放对比）逐 Tick 匹配 `C0` 锁定的 [`behavior_digests.json`](../crates/sim-core/tests/golden/behavior_digests.json) | **通过** |
| [`s1_manual_check.rs`](../crates/sim-core/tests/s1_manual_check.rs) | **6/6** | `t=4/5/20` 边界、重复开始不重置、非法输入原子性、只读 `view()`、分块一致、`duration=7` | **通过** |
| [`s2_walk_to_station.rs`](../crates/sim-core/tests/s2_walk_to_station.rs) | **5/5** | 直行 `3t→8t`、障碍绕行 `5t→10t`、设备占地不可穿越 `4t→9t`、围死不可达零占用、纯度检查 | **通过** |
| [`s3_task_queue.rs`](../crates/sim-core/tests/s3_task_queue.rs) | **5/5** | 排队 `[0,3)+[3,8)`、忙碌入队不覆盖、Pending 零占槽、`3+3+5→11`、非法入队零变更 | **通过** |
| [`s4_cancel_job.rs`](../crates/sim-core/tests/s4_cancel_job.rs) | **5/5** | `t=2` 取消重开 + `t=3` 过期取消不误伤 + `t=5` 不复活、途中停步释放、完成后取消拒绝 | **通过** |
| [`s5_two_workers_reservation.rs`](../crates/sim-core/tests/s5_two_workers_reservation.rs) | **5/5** | `[0,4)+[4,8)` 互斥、同单争抢唯一成交、出发前预约、撤回等待、不可达零泄露 | **通过** |
| [`s6_autonomous_station.rs`](../crates/sim-core/tests/s6_autonomous_station.rs) | **5/5** | `[0,2)` 释放人、`[2,8)` 自动运行、启动期取消拦截自主段、自动段拒绝取消、第 2 人等待 | **通过** |
| [`s7_save_load_replay.rs`](../crates/sim-core/tests/s7_save_load_replay.rs) | **6/6** | 行走/人工/自主中段快照等价（`SNAPSHOT_SCHEMA_V2`）、损坏/错版本拒绝、命令重放、`s7_06` 7 类业务状态篡改快照原子拒绝 | **通过** |
| [`s8_sample_lifecycle.rs`](../crates/sim-core/tests/s8_sample_lifecycle.rs) | **5/5** | 唯一物理位置转移、输出位占位阻塞、携行取消安全归位、自主期取消强制卸载归位、中段快照 | **通过** |
| [`s9_reagent_consumables.rs`](../crates/sim-core/tests/s9_reagent_consumables.rs) | **5/5** | 有限试剂守恒、缺料阻塞与补料唤醒、装机前退库/装机后不退、`s9_05` checked 溢出拒绝 | **通过** |
| [`s10_two_station_pipeline.rs`](../crates/sim-core/tests/s10_two_station_pipeline.rs) | **7/7** | `A→B` 串行、下游背压级联、背压快照恢复、`s10_04/05` 下游取消上游安全卸载、`s10_06` 全员排队防死锁、`s10_07` `36×22` 多区迷宫 12 单全清 | **通过** |

> 以上所有仿真集成测试均在 `step_tick()` 末尾启用了 `debug_assert_eq!(self.validate_invariants(), Ok(()))`，并在 `S10.1` / `S10.2` 新增用例中逐 Tick 显式校验全套双向结构与守恒不变量。

### 2. 工具链、架构护栏与跨端无头对齐校验

| 检查命令 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | **通过**（退出码 0） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **通过**（0 警告，含全仓 `#![warn(clippy::too_many_lines)]` ≤ 100 行/函数） |
| `cargo clippy -p sim-core --all-targets --locked -- -D warnings -W clippy::too-many-lines` | **通过**（0 警告，含 `tests/` 与 `examples/`） |
| `cargo clippy -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings` | **通过**（0 警告） |
| `python scripts/check-architecture.py --enforce` | **通过**（`files=93 total_violations=0 (R1=0, R2=0, R3=0, R4=0)`） |
| `cargo test --workspace --locked` | **57/57 通过**（含 `golden_behavior` `60/60` 轨迹） |
| `cargo run -p sim-core --release --example pathfinding_bench` | **通过**（`36×22` 12 单 `6.96 us/tick`、`64×40` 样本仿真 `44.92 us/tick`、`128×80` `97.81 us/tick`、`WallMask` `0.64 ms/60f`，详情见 [S10.3 阶段规格](stages/S10.3-architecture-reset.md)） |
| `npm --prefix web run build:wasm` / `check` / `build` | **通过** |
| `npm --prefix web test` | **8/8 通过**（`S1–S10.2` `sim-cli` vs `sim-wasm` 摘要与拒绝一致 + `WasmLoadError` + `WorldClient`） |
| `npm --prefix web run test:e2e` | **通过**（静态 HTTP MIME + `S1–S10.2` 全部场景 JSON + 零外链 + `WorldClient` E2E 闭环） |
| `python scripts/research/verify-rimworld-1.7-local.py` | **通过**（`schema v2`：`1` 程序集 + `64` 反编译 `.cs` + `2` 官方 `Source` + `5` XML `Defs` + `21` 方法级行为证据全匹配） |
