# PD Lab World — 验收与测试记录

本文档记录 [初始工程计划](archive/PD_LAB_RUST_CODEX_PLAN.md)的基线验收（`T01`–`T20`）、历史 v0.3 架构扩建验收（`T21`–`T23`）以及历史 v0.4 策略与人机同权验收（`T24`–`T27`），并保留当前基础重构的实测结果。验收编号继续沿用；旧里程碑的 hash 和快照兼容结论不自动适用于当前引擎。

## 2026-12-07：源码核对与人员运行时基础重构

当前引擎语义版本为 **0.3.0**，快照格式升级为 **`pd-world-snapshot-v2`**，命令日志格式保留 **`pd-world-command-log-v1`**。机制变化会改变 canonical hash；旧引擎日志及旧快照明确拒绝，没有提供只改版本字符串的迁移方式。`foundation_contracts` 中的版本边界测试覆盖该行为。

本轮完整核对的是 **RimWorld 1.0** 源码提交 `d5bbfd741a46452bbfbec3a38b11a122f766f057`，不是先前提及的 1.7。源码证据与 PD 改编边界见[来源登记](research/source-register.md)、[源码核对记录](research/rimworld-source-audit.md)及[架构映射](research/rimworld-architecture-mapping.md)。以下结果来自本轮 Linux 构建与测试。

| 验证 | 结果 |
| --- | --- |
| `cargo test --workspace --locked --offline` | **112/112 通过**：`sim-core` 105 项，`sim-app` 7 项 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 通过 |
| `cargo clippy -p sim-app -p sim-wasm --lib --target wasm32-unknown-unknown --locked --offline -- -D warnings` | 通过 |
| release `sim-cli` 构建 | 通过 |
| `npm --prefix web run build:wasm` | `sim-wasm` 与共享 `sim-app` 均构建成功 |
| `npm --prefix web run check` | 通过 |
| `npm --prefix web test` | **9/9 通过**，覆盖 native/WASM 状态与时长一致性、队列、中断、重放和快照 |
| `npm --prefix web run build` | 通过 |
| `npm --prefix web run test:e2e` | **5 项编译后 WorldClient WASM 工作流**和静态 HTTP/MIME/离线资源检查通过 |
| `python scripts/research/verify-rimworld-reference.py --source-dir /path/to/RW-Decompile` | 本地参考检出验证通过：固定 HEAD 与 **28 个文件**的字节数、SHA-256、Git blob ID、HEAD tree 一致；没有下载或导入源码到发布物 |

### 基础行为的新增与修订覆盖

| 契约 | 当前测试证据 |
| --- | --- |
| 条件、顺序与动态优先节点实际递归执行，候选失败后继续，同分稳定，人员 ID 不决定活动 | `crates/sim-core/tests/think_tree_runtime.rs` |
| 人员工作提供器和可选中央匹配具有明确选择边界；旧版本显式拒绝；房间默认中性 | `crates/sim-core/tests/foundation_contracts.rs` |
| FIFO 队列不预占资源，替换/追加/清空与当前承诺分离，中断安全释放或延期收尾 | `crates/sim-core/tests/job_queues.rs`、`crates/sim-core/tests/worker_autonomy.rs`、native/WASM 队列与中断测试 |
| 同一 JobDriver 游标驱动动作执行；设备、产物与人员预约归属及清理守恒 | `crates/sim-core/src/world/job_drivers/tests.rs`、原子预约与基线验收测试 |
| 状态转换前结算、活动执行期间恢复、取消保留已获效果、跨日程加班积分、观察无副作用 | `crates/sim-core/tests/needs_runtime.rs`、`crates/sim-core/tests/needs_hooks.rs` |
| 行进中施工重排不瞬移、不失去到达事件，旧事件不会推进新动作，恢复与分块一致 | `crates/sim-core/tests/navigation_runtime.rs` |
| 完成事件必须匹配身份、代次与精确时刻；缺失当前事件拒绝恢复；故障修复按剩余工作续时 | `crates/sim-core/tests/event_contracts.rs` |
| 显式房间工速和不足一秒的合法工序保持正确时长及 native/WASM 一致 | Job runtime 单元测试、`web/tests/wasm-parity.test.mjs` |

房间速度默认 `1000/1000`。T21 中的 `1050/850` 是测试场景明确选择的 PD 参数；T23 已改为合法休闲、过程恢复及返岗验证，不再以低娱乐强制摸鱼作为期望行为。三种选工模式共用需求、日程和资源准入，不保留以旧 hash 为目的的 Greedy 例外。

### 命令夹具与完整运营演示

以下四份命令夹具均已通过实际运行重新生成，保留真实命令结果，而不是只更改版本或 hash：`fixtures/commands/agent_campus_v3_demo.json`、`branch_a.json`、`branch_b.json`、`fault_recovery.json`。

当前启发式运营演示包含 **3 次 `RequestWorkerReturn`**；在 **`2280000 ms`** 达到 **8/8 订单完成、脏设备 0、`lab_settled_and_clean=true`、`god_mode_tainted=false`**。对应演示的 CLI/WASM 重放一致性由 T27 覆盖，最终状态 hash 为：

```text
sha256:v1:e9d39a1c86942d0cc4c0a32341d9cd37d7e7292d586193e29a1b5e4664589221
```

本轮没有进行原生窗口或真实浏览器 WebGL2 的界面视觉走查。`test:e2e` 的覆盖范围是静态 HTTP 资源和 Node 中的编译后 WorldClient/WASM 工作流，不构成图形渲染验收。下方实机图形界面记录均为历史证据。

<details>
<summary>历史：2026-12-07 早期人员自治补丁，重构前的测试与兼容对照</summary>

早期补丁见 [ADR-0003](adr/0003-worker-autonomy-and-dispatch.md)。当时记录为 **47/47 Rust 测试、6/6 Web 测试通过**，并以 commit `38ed551dcd650971d3310f2673046629e2834336` 的独立 worktree 进行兼容对照：

- 8 个旧场景各在 `0`、`123456`、`2880000 ms` 采集，24/24 场景 hash、状态 hash 与 summary 一致。
- 24/24 旧快照恢复通过；8 个场景从 `123456 ms` 旧快照续跑至 `2880000 ms` 的终态 hash 一致。
- 当时保留旧 `NudgeWorker` 夹具，另用临时日志验证 2 次 `RequestWorkerReturn`，演示终态 hash 为 `sha256:v1:eff9563fba9167da4018d96e705ed9fa071ee326ac69018905e65643a6e0bc1b`。

这些结果只说明重构前补丁的状态。当前 0.3.0 已改变人员决策、需求积分、执行和事件机制，升级快照格式并重生成命令夹具，**不承诺上述旧 hash 或旧快照兼容**。

</details>

## 1. 当前验收矩阵（`T01`–`T27`）

下表的通过结果属于当前 0.3.0 测试集。历史编号和文件名继续保留，涉及行为变更的验收内容按本轮契约更新。

| 编号 | 验证场景 / 性质 | 实际验证方式与位置 | 结果 |
|---|---|---|---|
| T01 | 单订单手算时刻与工时守恒 | `crates/sim-core/tests/acceptance_t01_t19.rs::t01_single_order_hand_calculated_timestamps`（验证 `0/4000/9000/19000/26000/32000/37000/38000 ms` 及精确毫秒分项） | **通过** |
| T02 | 缺料（4 份耗材最多完成 4 单）、`AddOrder` 收样与补料恢复 | `t02_pd_baseline_shortage_add_order_and_restock_recovery` | **通过** |
| T03 | 多人争抢同一份最后耗材/样品 | `t05_and_t03_single_slot_capacity_and_multi_worker_contention` | **通过** |
| T04 | 多资源原子预占 `try_reserve_all` 失败回滚 | `t04_atomic_multi_resource_reservation_rollback` | **通过** |
| T05 | 单槽设备容量严格 `<= 1` | `t05_and_t03_single_slot_capacity_and_multi_worker_contention` | **通过** |
| T06 | 下游分析仪全停导致上游输出占满阻塞与人员空闲 | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` | **通过** |
| T07 | 下游恢复后仅在物理取样后原设备变脏，归还工具后才恢复 `Clean` | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` | **通过** |
| T08 | 共享清洁工具从借出到归还全过程互斥 | `t08_cleaning_tool_exclusivity_under_contention` | **通过** |
| T09 | 停用人员先安全完成已承诺任务再停止 | `t09_worker_deactivation_finishes_committed_assignment_safely` | **通过** |
| T10 | 人员停领不中断无人值守自动运行设备 | `t10_worker_deactivation_does_not_stop_unattended_auto_run` | **通过** |
| T11 | 故障暂停、剩余工时核算、操作身份/代次/完成时刻校验 | `t11_fault_pause_remaining_work_and_stale_generation_invalidation` + `event_contracts.rs` | **通过** |
| T12 | `after_settle` 同刻完成/派工/外部停工边界 | `t12_after_settle_same_timestamp_boundary` | **通过** |
| T13 | 任意分块 `advance_to` 与 1000 次 `view()` 不改终态 hash | `t13_chunked_advance_and_1000_views_invariant` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T14 | 当前 snapshot-v2 的 5 类进行中状态恢复 | `t14_mid_action_snapshot_and_restore_five_states` | **通过** |
| T15 | 外部命令日志重放（含同刻多命令与被拒命令） | `t15_command_log_replay_with_same_ts_and_rejections` | **通过** |
| T16 | native (`sim-cli`) 与 WASM (`sim-wasm`) 同输入产生完全一致 canonical hash | `web/tests/wasm-parity.test.mjs`（覆盖 `single_order`、`pd_baseline`、`blocked_analysis`、`pd_campus_v3`、`replay_scenario_json`、`compare_branches_json`） | **通过** |
| T17 | 损坏存档事务式校验失败且不破坏原世界 | `t17_corrupted_snapshots_fail_without_mutating_live_world` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T18 | 寻路避墙与设备、样品位置唯一、物料守恒 | `spatial::tests::bfs_avoids_walls_and_footprints_deterministically` + `t18_seeded_generative_command_sequence_preserves_invariants` + `m2_invalid_scenarios_are_rejected` | **通过** |
| T19 | 分支隔离与共同快照/同终点公平比较 | `t19_branch_isolation_and_controlled_capacity_comparison` | **通过** |
| T20 | Web 真实 WASM 交互与缺失 WASM 显式报错 | `web/tests/world-client.test.mjs` + `web/scripts/e2e-verify.mjs` | **通过** |
| T21 | Architect 扩建围合房间识别、洁净评分、场景显式配置的 `1050/850` 工速修正与 `PATH_BLOCKED` 安全检查；默认工速仍为 `1000/1000` | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t21_architect_room_enclosure_role_detection_and_path_safety` | **通过** |
| T22 | 多日跨天日程排班、门禁/打卡机考勤上下班、安全交接在手实验 | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t22_multiday_timetable_clock_in_out_and_safe_sample_handoff` | **通过** |
| T23 | 合法休闲、执行过程中的部分恢复、返岗保留已获效果、快照往返与需求累积分块不变量 | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t23_valid_recreation_partial_recovery_return_and_chunk_hash_parity` | **通过** |
| T24 | 三环权限隔离（`AgentPolicy` 拒绝造物/故障注入/开关上帝模式）、`DirectorGodMode` 解锁与 `god_mode_tainted` 传染不可擦除性 | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t24_authority_ring_isolation_blocks_cheats_and_marks_god_mode_tainted` | **通过** |
| T25 | 声明式常驻策略（带交付提前期的自动请购、积压备用机启停、脏台提权）与预定事件流任意分块哈希一致；未宣称实现自适应 Storyteller | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t25_standing_policies_and_scheduled_incidents_chunk_invariant` | **通过** |
| T26 | `Scenario::validate_report` 静态诊断与 `God Mode` 扩建导出再加载（`export_as_scenario`）哈希闭环 | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t26_scenario_validation_report_and_god_mode_export_loop` | **通过** |
| T27 | 当前重生成的 AI 会话夹具 `agent_campus_v3_demo.json` 完成 8/8 订单，CLI 与 WASM 重放哈希一致 | `scripts/demo-heuristic-agent.mjs` + `web/tests/wasm-parity.test.mjs` | **通过** |

## 2. v0.4 全量构建与双端同源实机走查历史记录

以下为 2026-12-06 的历史基线记录（commit `dc393446`），并非当前基础重构的视觉验收、测试数量或兼容结论。当前验证以本文第一节为准。

<details>
<summary>展开历史原生 OpenGL 与浏览器 WebGL2 走查记录</summary>

1. **Rust 内核与统一客户端静态与单元测试（原生 + `wasm32`）**：
   - `cargo fmt --all -- --check`：通过（退出码 0）
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`：通过（0 警告）
   - `cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings`：通过（0 警告）
   - `cargo test --workspace --locked`：通过，共 28/28（`sim-core` 单元测试 2/2 + `acceptance_t01_t19` 17/17 + `acceptance_v03_t21_t23` 3/3 + `acceptance_v04_t24_t27` 3/3 + `sim-app` 单元测试 3/3）
   - `cargo build --release -p sim-app --bin pd-world --locked` + `pd-world.exe --smoke-screenshot`：通过（退出码 0），实机 OpenGL 渲染输出玩法主界面、三步立项向导与全屏实景 `蓝图测绘模式` 并完成视觉检查。
2. **AI Agent JSON-Lines 会话与 WASM / E2E 对齐**：
   - `npm --prefix web run build:wasm`：同时编译产出 `web/pkg/sim_wasm.*` 与 `web/pkg_app/sim_app.*`，退出码 0
   - `npm --prefix web run check`、`npm --prefix web run build`：退出码 0（随包打包 `cjk-ui.ttf`）
   - `npm --prefix web test`：5/5 通过（含 `T27` `pd_campus_v3` `agent_campus_v3_demo.json` CLI vs `sim-wasm` 哈希一致）
   - `npm --prefix web run test:e2e`：通过（校验 `/pkg_app/sim_app.js`、`/pkg_app/sim_app_bg.wasm`、`/fonts/cjk-ui.ttf`、零 `<select>`、零外部 URL，并跑通 4 步 `WorldClient` E2E）
3. **真实浏览器 WebGL2 实机走查（`http://127.0.0.1:8000/?v=unified_rust`，`BROWSER_HOST_FACTS` 已核实）**：
   - 页面正常加载 `/pkg_app/sim_app_bg.wasm` 与 `/fonts/cjk-ui.ttf`，`<canvas id="pd-canvas">` 可见且渲染与原生 OpenGL `pd-world.exe` 完全同源一致的洁净室实验室、`BSC-II`/设备矢量图、小人与头像、`Policies` 抽屉与中文排版；`#wasm-fatal-overlay` 保持隐藏，0 控制台/页面报错。

</details>
