# PD Lab World — 验收与测试矩阵 (`T01`–`T27`)

本文档记录 `PD_LAB_RUST_CODEX_PLAN.md` 的 20 项基线验收（`T01`–`T20`）、v0.3 架构扩建验收（`T21`–`T23`）以及 v0.4 策略与人机同权验收（`T24`–`T27`）实测结果。所有既有基线场景的 canonical hash 在 v0.4 下保持 100% 不变。

## 1. 验收矩阵 (`T01`–`T27`) 证据表

| 编号 | 验证场景 / 性质 | 实际验证方式与位置 | 结果 |
|---|---|---|---|
| T01 | 单订单手算时刻与工时守恒 | `crates/sim-core/tests/acceptance_t01_t19.rs::t01_single_order_hand_calculated_timestamps`（验证 `0/4000/9000/19000/26000/32000/37000/38000 ms` 及精确毫秒分项） | **通过** |
| T02 | 缺料（4 份耗材最多完成 4 单）、`AddOrder` 收样与补料恢复 | `t02_pd_baseline_shortage_add_order_and_restock_recovery` + `sim-cli run scenarios/pd_baseline.json --until-ms 86400000` | **通过** |
| T03 | 多人争抢同一份最后耗材/样品 | `t05_and_t03_single_slot_capacity_and_multi_worker_contention` | **通过** |
| T04 | 多资源原子预占 `try_reserve_all` 失败回滚 | `t04_atomic_multi_resource_reservation_rollback` | **通过** |
| T05 | 单槽设备容量严格 `<= 1` | `t05_and_t03_single_slot_capacity_and_multi_worker_contention` | **通过** |
| T06 | 下游分析仪全停导致上游输出占满阻塞与人员空闲 | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` | **通过** |
| T07 | 下游恢复后仅在物理取样后原设备变脏，归还工具后才恢复 `Clean` | `t06_and_t07_blocked_analysis_cascade_and_recovery_cleaning_order` | **通过** |
| T08 | 共享清洁工具从借出到归还全过程互斥 | `t08_cleaning_tool_exclusivity_under_contention` | **通过** |
| T09 | 停用人员先安全完成已承诺任务再停止 | `t09_worker_deactivation_finishes_committed_assignment_safely` | **通过** |
| T10 | 人员停领不中断无人值守自动运行设备 | `t10_worker_deactivation_does_not_stop_unattended_auto_run` | **通过** |
| T11 | 故障暂停、剩余工时核算、`OperationId + generation` 失效旧事件 | `t11_fault_pause_remaining_work_and_stale_generation_invalidation` | **通过** |
| T12 | `after_settle` 同刻完成/派工/外部停工边界 | `t12_after_settle_same_timestamp_boundary` | **通过** |
| T13 | 任意分块 `advance_to` 与 1000 次 `view()` 不改终态 hash | `t13_chunked_advance_and_1000_views_invariant` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T14 | 5 类进行中状态快照恢复 | `t14_mid_action_snapshot_and_restore_five_states` | **通过** |
| T15 | 外部命令日志重放（含同刻多命令与被拒命令） | `t15_command_log_replay_with_same_ts_and_rejections` | **通过** |
| T16 | native (`sim-cli`) 与 WASM (`sim-wasm`) 同输入产生完全一致 canonical hash | `web/tests/wasm-parity.test.mjs`（覆盖 `single_order`、`pd_baseline`、`blocked_analysis`、`pd_campus_v3`、`replay_scenario_json`、`compare_branches_json`） | **通过** |
| T17 | 损坏存档事务式校验失败且不破坏原世界 | `t17_corrupted_snapshots_fail_without_mutating_live_world` + `web/tests/wasm-parity.test.mjs` | **通过** |
| T18 | 寻路避墙与设备、样品位置唯一、物料守恒 | `spatial::tests::bfs_avoids_walls_and_footprints_deterministically` + `t18_seeded_generative_command_sequence_preserves_invariants` + `m2_invalid_scenarios_are_rejected` | **通过** |
| T19 | 分支隔离与共同快照/同终点公平比较 | `t19_branch_isolation_and_controlled_capacity_comparison` | **通过** |
| T20 | Web 真实 WASM 交互与缺失 WASM 显式报错 | `web/tests/world-client.test.mjs` + `web/scripts/e2e-verify.mjs` | **通过** |
| T21 | Architect 扩建围合房间识别、洁净评分与工速修正（`1050`/`850`）与 `PATH_BLOCKED` 安全检查 | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t21_architect_room_enclosure_role_detection_and_path_safety` | **通过** |
| T22 | 多日跨天日程排班、门禁/打卡机考勤上下班、安全交接在手实验 | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t22_multiday_timetable_clock_in_out_and_safe_sample_handoff` | **通过** |
| T23 | 整数生理需求累积分块不变量、过劳自发摸鱼、快照往返与 `NudgeWorker` 督促返岗 | `crates/sim-core/tests/acceptance_v03_t21_t23.rs::t23_think_tree_needs_involuntary_slack_nudge_and_chunk_hash_parity` | **通过** |
| T24 | 三环权限隔离（`AgentPolicy` 拒绝造物/故障注入/开关上帝模式）、`DirectorGodMode` 解锁与 `god_mode_tainted` 传染不可擦除性 | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t24_authority_ring_isolation_blocks_cheats_and_marks_god_mode_tainted` | **通过** |
| T25 | 声明式常驻策略（带交付提前期的自动请购、积压备用机启停、脏台提权）+ Storyteller 预定事件流任意分块哈希一致（`T13`） | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t25_standing_policies_and_scheduled_incidents_chunk_invariant` | **通过** |
| T26 | `Scenario::validate_report` 静态诊断与 `God Mode` 扩建导出再加载（`export_as_scenario`）哈希闭环 | `crates/sim-core/tests/acceptance_v04_t24_t27.rs::t26_scenario_validation_report_and_god_mode_export_loop` | **通过** |
| T27 | 外部 AI 智能体会话回放（`agent_campus_v3_demo.json`，8/8 完工且 `tainted=false`）在 CLI 与 WASM 间哈希完全一致 | `scripts/demo-heuristic-agent.mjs` + `web/tests/wasm-parity.test.mjs` | **通过** |

## 2. 最新全量构建与浏览器走查实测记录 (v0.4)

1. **Rust 内核与纯原生桌面端静态与单元测试**：
   - `cargo fmt --all -- --check`：通过（退出码 0）
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`：通过（0 警告）
   - `cargo test --workspace --locked`：通过，共 28/28（`sim-core` 单元测试 2/2 + `acceptance_t01_t19` 17/17 + `acceptance_v03_t21_t23` 3/3 + `acceptance_v04_t24_t27` 3/3 + `sim-desktop` 单元测试 3/3）
   - `cargo build --release -p sim-desktop --bin pd-world --locked` + `pd-world.exe --smoke-screenshot`：通过（退出码 0），实机 OpenGL 渲染输出玩法主界面、三步立项向导与全屏实景 `蓝图测绘模式` 三张截图并完成视觉检查。
2. **AI Agent JSON-Lines 会话与 WASM / E2E 对齐**：
   - `node scripts/demo-heuristic-agent.mjs`：通过，`pd_campus_v3` 完成 `8/8` 委托且 `tainted=false`（`t=2280000ms`，`sim-cli replay` 校验一致）
   - `npm --prefix web run check`、`npm --prefix web run build`：退出码 0
   - `npm --prefix web test`：5/5 通过（含 `T27` `pd_campus_v3` `agent_campus_v3_demo.json` CLI vs `sim-wasm` 哈希一致）
   - `npm --prefix web run test:e2e`：通过
   - 全前端代码（`web/index.html` + `web/src/*`，共 15 文件）：`0` 个 `<select>`、`0` 个 emoji、`0` 个外部静态资源 URL
3. **真实浏览器实机走查（`http://127.0.0.1:8000/`，`1440×900`，`BROWSER_HOST_FACTS` 已核实）**：
   - 纯净运营模式检查：默认隐藏 `[data-drawer="architect"]` 与 `#god-mode-banner`；选中配液柜后检查器不渲染作弊按钮；`策略 Policies` 抽屉支持单行开关/编辑阈值与保存生效（`0` 报错）。
   - `剧本工坊 Scenario Studio`：6 页签（`1.基础历法`..`6.委托事件`）+ 交互地图画布 + 实时诊断 `校验通过 · 可直接开局` 完整渲染（`0` `<select>`）。
   - `God Mode` 切换与恢复：切换开启显示 `#god-mode-banner`、解锁 `[GOD] 建造 Architect` 与 `[GOD] 现场增派研究员`（人数 `5 → 6`）及 `[GOD]` 设备作弊 Gizmos；点击 `退出上帝模式` 恢复隐藏。
   - `观战 AI 运营回放`：载入 `agent_campus_v3_demo.json` 以 `10×` 推进至 `3/5` 策略动作，正确拦截日志中的越权作弊试探，`#god-mode-banner` 保持隐藏且 `Agent Scorecard` 显示 `纯净运营模式 (Pure Policy · 人机同权基准)`。
