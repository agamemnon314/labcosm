# PD Lab World v0.2 — 验收与测试矩阵 (`T01`–`T20`)

本文档记录 `PD_LAB_RUST_CODEX_PLAN.md` 第 11 节全部 20 项验收要求（`T01`–`T20`）与第 13 节构建命令的实测结果，严格区分“自动化实测通过”“浏览器实机走查已核实”和“沙箱限制未测项”。

## 1. 验收矩阵 (`T01`–`T20`) 证据表

| 编号 | 验证场景 / 性质 | 实际验证方式与位置 | 结果 |
|---|---|---|---|
| T01 | 单订单手算时刻与工时守恒 | `crates/sim-core/tests/acceptance_t01_t19.rs::t01_single_order_hand_calculated_timestamps`（验证 `0/4000/9000/19000/26000/32000/37000/38000 ms` 及 `w-1`/`prep-1` 精确毫秒分项） | **通过** |
| T02 | 缺料（4 份耗材最多完成 4 单）、`AddOrder` 收样与补料恢复 | `t02_pd_baseline_shortage_add_order_and_restock_recovery` + `sim-cli run scenarios/pd_baseline.json --until-ms 86400000`（`4/6` 完成，其余 2 单报 `MissingMaterial`） | **通过** |
| T03 | 多人争抢同一份最后耗材/样品 | `t05_and_t03_single_slot_capacity_and_multi_worker_contention`（3 人争 1 份耗材，仅 1 人领取，无双重领出） | **通过** |
| T04 | 多资源原子预占 `try_reserve_all` 失败回滚 | `t04_atomic_multi_resource_reservation_rollback`（站台 Standby 时，人员/货架耗材均零预占残留） | **通过** |
| T05 | 单槽设备容量严格 `<= 1` | `t05_and_t03_single_slot_capacity_and_multi_worker_contention` | **通过** |
| T06 | 下游分析仪全停导致上游输出占满阻塞与人员空闲 | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` + `sim-cli run scenarios/blocked_analysis.json --until-ms 7200000` | **通过** |
| T07 | 下游恢复后仅在物理取样后原设备变脏，归还工具后才恢复 `Clean` | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` | **通过** |
| T08 | 共享清洁工具从借出到归还全过程互斥 | `t08_cleaning_tool_exclusivity_under_contention`（`cleaning_contention.json` 全程最多 1 台清洁中/1 人持工具） | **通过** |
| T09 | 停用人员先安全完成已承诺任务再停止 | `t09_worker_deactivation_finishes_committed_assignment_safely` | **通过** |
| T10 | 人员停领不中断无人值守自动运行设备 | `t10_worker_deactivation_does_not_stop_unattended_auto_run` | **通过** |
| T11 | 故障暂停、剩余工时核算、`OperationId + generation` 失效旧事件 | `t11_fault_pause_remaining_work_and_stale_generation_invalidation` | **通过** |
| T12 | `after_settle` 同刻完成/派工/外部停工边界 | `t12_after_settle_same_timestamp_boundary` | **通过** |
| T13 | 任意分块 `advance_to` 与 1000 次 `view()` 不改终态 hash | `t13_chunked_advance_and_1000_views_invariant` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T14 | 行走、人工上机、自动运行、故障暂停、归还工具 5 类进行中状态快照恢复 | `t14_mid_action_snapshot_and_restore_five_states` | **通过** |
| T15 | 外部命令日志重放（含同刻多命令与被拒命令） | `t15_command_log_replay_with_same_ts_and_rejections` + `sim-cli replay scenarios/pd_baseline.json fixtures/commands/fault_recovery.json` | **通过** |
| T16 | native (`sim-cli`) 与 WASM (`sim-wasm`) 同输入产生完全一致 canonical hash | `web/tests/wasm-parity.test.mjs`（覆盖 `single_order`、`pd_baseline`、`blocked_analysis`、`replay_scenario_json`、`compare_branches_json`） | **通过** |
| T17 | 损坏存档事务式校验失败且不破坏原世界 | `t17_corrupted_snapshots_fail_without_mutating_live_world` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T18 | 寻路避墙与设备、样品位置唯一、物料守恒（含 80 步种子随机命令序列） | `spatial::tests::bfs_avoids_walls_and_footprints_deterministically` + `t18_seeded_generative_command_sequence_preserves_invariants` + `m2_invalid_scenarios_are_rejected` | **通过** |
| T19 | 分支隔离与共同快照/同终点公平比较（未完成单不计入平均完成时间） | `t19_branch_isolation_and_controlled_capacity_comparison` + `sim-cli compare` | **通过** |
| T20 | Web 真实 WASM 交互、样品置顶点击、RimWorld×Factorio HUD 与缺失 WASM 显式报错 | `web/tests/world-client.test.mjs` + `web/scripts/e2e-verify.mjs` + 真实浏览器子代理走查 (`http://127.0.0.1:8000/` 及 `?wasm_url=./pkg/missing.wasm`) | **通过** |

## 2. 构建与命令行实测记录

1. **基础静态与单元测试**：
   - `cargo fmt --all -- --check`：通过
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`：通过（0 警告）
   - `cargo test --workspace --locked`：通过（`sim-core` 单元测试 2/2 + `acceptance_t01_t19` 17/17，共 19/19）
   - `cargo check -p sim-wasm --target wasm32-unknown-unknown --locked`：通过
2. **CLI 目标命令 (`sim-cli --release --locked`)**：
   - `validate scenarios/pd_baseline.json` -> `scenario_hash = sha256:v1:8bc7f189a8b1ccb6d63a6555f417dbabd721e3d9857822bca4918cb5183f7b80`
   - `run scenarios/pd_baseline.json --until-ms 86400000 --out artifacts/baseline.json` -> `4/6` 完成，`final_state_hash = sha256:v1:d3f256e4e00026d0a0a6446282f76f7d664a0c45b9049b16aef7b0b4c9187548`
   - `run scenarios/blocked_analysis.json --until-ms 7200000 --out artifacts/checkpoint.json --snapshot-out artifacts/world.snapshot.json` -> 成功生成检查点快照
   - `replay scenarios/pd_baseline.json fixtures/commands/fault_recovery.json --until-ms 86400000 --out artifacts/replay.json` -> 全部 6 条命令（含同刻及 `CANCEL_UNSUPPORTED`）重放一致
   - `verify-snapshot artifacts/world.snapshot.json` -> 校验通过
   - `compare artifacts/world.snapshot.json fixtures/commands/branch_a.json fixtures/commands/branch_b.json --until-ms 86400000 --out artifacts/comparison.json` -> 退出码 0（双方均完成 6 单，启用双分析仪平均耗时 `7,861,358 ms`）
3. **Web 构建与 E2E**：
   - `npm --prefix web ci`、`build:wasm`、`check`、`test` (4/4)、`build`、`test:e2e`：全部退出码 0
4. **真实浏览器走查（`http://127.0.0.1:8000/`，`BROWSER_HOST_FACTS` 已核实）**：
   - 首轮（`1280x800`）、全屏六房间重绘复测（`1440x900`）与**原生桌面 RimWorld IMGUI HUD 改造后复测（`1440x900`）**均实机验证通过：
     - 确认全屏无缝画布（无顶栏、无常驻右侧边栏、零 emoji、全 SVG 游戏图标）、顶部居中透明间距殖民者肖像栏（`陈澄`、`林然`、`许言`）、左上资源读数与不推挤悬浮消息流、左下自动隐藏 Inspect Pane（`概览 / 预占与等待 / 统计分项`）+ 紧邻 `72×72` 正方形 Gizmos、右下时钟/连接倍速块/图例浮窗，以及贴底 34px 主管理标签栏在 `1440x900` 零重叠。
     - 实测点击 `准备台 01` 注入故障并手动修复、`Work 1-4` 左/右键双向优先级切换、`图例` 开关与 `?wasm_url=./pkg/missing.wasm` 阻断报错（`404`，无假数据）。
   - 宿主留存最新最终截图：`final_step_162.png`（`pd_baseline` `00:02:11.724` 活跃运行后暂停，选中 `准备台 01`，含 `[待清洁]`、S1/S2 上机状态与左下 Gizmos）。
   - **未测/受限项**：沙箱浏览器子代理不允许直接执行页面内 `window.eval` / `page.evaluate`，因此未能直接从浏览器脚本采样精确 `requestAnimationFrame` 帧率数字；界面交互与播放响应已通过实际操作观测正常。
