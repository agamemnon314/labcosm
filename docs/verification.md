# Labcosm 验收与实测记录

本页保存各版本的实测结果。当前检查命令见[开发指南](development.md)，旧结果仅适用于当时版本。

## 共享工位

[协议回归](../crates/sim-cli/tests/operations.rs)检查报告可见时间和非抢占、截止拍及终止、非法抽样和过期指令。用 `cargo test --locked -p sim-cli --test operations` 复验。这里验证宿主语义，外部策略的经营得分需要单独评测。

## 桌面与浏览器操作验收

UX 阶段分别记录用户在实际客户端的操作、关键画面、候选提交与持久化结果。最终阶段核对首次进入、手动处理、冷启动恢复、失败事务、维修、布局隔离、大场景查找及输入缩放。正式结果、证据文件摘要和独立评审在 [执行状态](ux/STATE.json) 与 [UX7 证据目录](ux/evidence/UX7/) 中。浏览器自动化作用于实际 WebGL2 界面；模型或无头轨迹不能验证鼠标命中、刷新恢复和画面可读性。


S20.9 在 Windows 上完成 243 项 Rust 测试、12 项网页测试与端到端检查，架构守卫检查 257 个文件，19 项架构守卫反例通过。5,000 拍实际完成 896 次归位，原版的 112 条事件属于输出堵塞的历史运行。复现命令、利用率分母及负载边界见[S20.9 阶段卡](stages/S20.9-acceptance.md)，远端检查见[验收 PR](https://github.com/agamemnon314/pd-world/pull/8)。

下列 Apple Silicon 数据保留为 S20.8 历史记录，其时间数据不适用于 S20.9 的持续加工负载。

---

## 一、`S20.5–S20.8 + UI4`（Physical World Core v1）全量实测汇总

实测平台：macOS (`darwin 25.5.0`, Apple Silicon)，Rust `1.100.1`，Node.js `24`，`wasm-bindgen 0.2.130`。

### 1. 工具链、架构守卫、Web/WASM 与全工作区测试

| 检查命令 | 实测结果 | 覆盖内容 |
| --- | --- | --- |
| `cargo fmt --all -- --check` | **通过** | 全工作区 Rust 代码格式校验 |
| `python3 scripts/check-architecture.py --enforce` | **通过** | `files=252 total_violations=0 (R1=0, R2=0, R3=0, R4=0)`（含 `snapshot.rs` `R3`、7 项新增 `R2` 单写者与原始字符串剥离） |
| `python3 scripts/research/test-physical-architecture.py` | **18/18 通过** | 物理/工作流边界隔离、单写者反例、原始字符串与字符字面量测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **通过** | 全工作区 0 警告（含 `clippy::too_many_lines` `<= 100` 行/函数） |
| `cargo clippy -p sim-wasm --target wasm32-unknown-unknown --all-targets --locked -- -D warnings` | **通过** | WASM 目标 0 警告 |
| `cargo test --workspace --locked` | **全绿通过** | 含 `sim-core` 单元测试（2/2）、`golden_behavior`（96 条确定性轨迹）、`s1`–`s20` 全部集成测试、`ui4_view_projection`（1/1）、`s20_6_rules_and_observation`（4/4）、`s20_7_physical_fuzz`（4/4）、`sim-app` 单元测试（14/14） |
| `cargo build -p sim-cli --locked` | **通过** | 无头 CLI 编译通过 |
| `npm --prefix web run build:wasm && build && check && test` | **12/12 通过** | `S1–S20` 原生 `sim-cli` vs `sim-wasm` 逐拍摘要/快照一致性、`WasmWorld` 纯物理/预设构造、`WorldClient` `submitAction` & `applyIntervention` 测试 |

### 2. NIBRT 多套件长程压测与模糊不变量实测（`S20.7`）

- **随机模糊与收敛回归**（`cargo test -p sim-core --test s20_7_physical_fuzz --locked`，`4/4` 通过）：
  - `s17_and_s20_multi_seed_physical_fuzz_preserves_invariants_and_replay`：`S17`、`S20` 纯物理多种子 400 拍随机操作、中途 `SNAPSHOT_SCHEMA_V7` 存读与 `replay_physical` 摘要逐位一致；
  - `nibrt_five_suite_dynamic_multi_seed_fuzz`：`80×50` NIBRT 五套件（30 工位、18 门、21 分区）纯物理与挂载 `WorkflowRuntime` 双模式多种子 500 拍随机动作/干预、中途存读、不变量/物料守恒与重放一致；
  - `nibrt_airlock_contention_storm_drains_cleanly_after_supply_restored`：36 人跨气闸风暴 + 断供 10 拍 + 复供后全部气闸队列完全排空；
  - `multi_waiter_passing_bay_triangle_does_not_deadlock`：`S20.7` 捕获并修复两处互锁气闸多排队者死锁后的最小三角排队回归。
- **高并发单世界吞吐基准**（`cargo run -p sim-core --example facility_stress_bench --release --locked`，40 人 × 30 台设备 × 210 样件 × 5,000 拍）：
  - 总运行时间（含每拍 `world.view()` + 外部动作调度 + `step_tick`）：`1565.19 ms`（`total_p50 = 303 µs`，`total_p95 = 352 µs`，`total_p99 = 440 µs`，`total_max = 1988 µs`）；
  - 纯内核 `world.step_tick()` 单拍耗时：`kernel_p50 = 89 µs`，`kernel_p95 = 105 µs`，`kernel_p99 = 138 µs`，`kernel_max = 317 µs`；
  - 5,000 拍累计 `physical_events = 112`，全部 210 件样件与试剂双分录守恒严格成立，周期 `validate_invariants()` 零违约。

### 3. 自动化 CI 与证据锁

- GitHub Actions 工作流 [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) 已落地跨端 rustfmt / clippy / wasm32 clippy / workspace test / `check-architecture.py --enforce` / `test-physical-architecture.py` / `web` build + check + parity test 与 `research/rimworld-1.7.5028.lock.json` 结构校验。
- 未包含在自动化无头测试内的边界：原生桌面/Chrome 人工目视交互截图、百万拍以上超长程事件日志归档截断、以及实际实验室物理/GMP 工艺校准。

---

## 二、分阶段测试与证据索引

| 阶段范围 | 测试入口与记录 |
| --- | --- |
| `S1–S10.3` 基础闭环、物料守恒、流水线与架构重置 | [`s1`](../crates/sim-core/tests/s1_manual_check.rs)–[`s10`](../crates/sim-core/tests/s10_two_station_pipeline.rs)、[`golden_behavior.rs`](../crates/sim-core/tests/golden_behavior.rs) |
| `S11–S12` GPR 图排程、批与 CIP、策略索引、协同与班次 | [`s11_1`](../crates/sim-core/tests/s11_1_task_graph_gpr.rs)–[`s12_shifts`](../crates/sim-core/tests/s12_shifts_and_flagship.rs)、[S11.5 基准](stages/S11.5-policy-and-readyset.md) |
| `S13–S16 + UI1–UI3` 5M1E 原型、洁净区、冷链/SOP、更衣疲劳与地图编辑器 | [`s13`](../crates/sim-core/tests/s13_catalog_and_multicell.rs)–[`s16`](../crates/sim-core/tests/s16_gowning_and_fatigue.rs)、[`maps/tests.rs`](../crates/sim-app/src/app/maps/tests.rs)、[UI3 阶段卡](stages/UI3-facility-map-editor.md) |
| `S17.0–S20.4` 独立物理世界、能力体系、维修、保护与互锁气闸 | [`s17_1`](../crates/sim-core/tests/s17_1_process.rs)–[`s17_8`](../crates/sim-core/tests/s17_8_release.rs)、[`s20_world`](../crates/sim-core/tests/s20_world.rs)、[`s20_edges`](../crates/sim-core/tests/s20_edges.rs)、[S17 评审](stages/S17-review.md)、[十卡验收](stages/S20-implementation-review.md) |
| `S20.5–S20.8 + UI4` 依赖反转、三层准入、局部观察、2.5D 诊断与模糊压测 | [`s20_6_rules_and_observation.rs`](../crates/sim-core/tests/s20_6_rules_and_observation.rs)、[`ui4_view_projection.rs`](../crates/sim-core/tests/ui4_view_projection.rs)、[`s20_7_physical_fuzz.rs`](../crates/sim-core/tests/s20_7_physical_fuzz.rs)、[`facility_stress_bench.rs`](../crates/sim-core/examples/facility_stress_bench.rs) |

---

## 三、历史基线归档（2026-12-08 `S1–S10.3` 原记录）

- 当时基线 `Rust 57/57`、`files=93 total_violations=0`、`Web 8/8` 与 `pathfinding_bench`（`36×22` `6.96 us/tick`、`64×40` `44.92 us/tick`、`128×80` `97.81 us/tick`）的原始实测数值继续保留于 git 历史与 [S10.3 阶段规格](stages/S10.3-architecture-reset.md)。
