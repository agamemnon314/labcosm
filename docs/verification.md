# PD World — 验收与实测记录（当前阶段 S2）

> `legacy-v0.4`（引擎 `0.3.0`）历史基线的 `T01`–`T27` 记录已随代码封存至标签 `legacy-v0.4`；当前主干为全新从零重建线，仅宣称已实际实现的阶段与已实测通过的验证项。

## 2026-12-07：S0 + S1 + S2 实测记录

### 1. S1 手算预期与反例测试（`crates/sim-core/tests/s1_manual_check.rs`，6/6 通过）

| 测试用例 | 核对目标 | 实测结果 |
| --- | --- | --- |
| `s1_01_hand_calculated_5_tick_timeline_and_no_double_completion` | `t=0` 启动、`t=4` 余 `1` 未完、`t=5` 唯一完成并释放人与设备、`t=20` 仍为 `1` | **通过** |
| `s1_02_duplicate_start_while_running_is_rejected_without_resetting_progress` | `t=2` 重复发送 `StartManualCheck` 返回 `Rejected(WorkerBusy)` 且不重置进度，仍于 `t=5` 完成 | **通过** |
| `s1_03_invalid_station_worker_duration_and_backward_time_never_mutate_world` | 非法 `WorkerId(99)` / `StationId(99)` / `duration_ticks=0` / 倒退推进均拒绝且世界零变更 | **通过** |
| `s1_04_paused_real_time_does_not_advance_and_views_have_zero_side_effects` | 暂停下 `advance_real_time(120.0, 5)` 推进 `0` tick；100 次 `view()` 零副作用；取消暂停 5s 完结 | **通过** |
| `s1_05_chunked_and_step_tick_match_single_advance_to` | 整段 `advance_to(5)`、分块 `2→4→5` 与逐 Tick `step_tick()` × 5 全状态与摘要一致 | **通过** |
| `s1_06_changing_scenario_duration_to_7_completes_at_t7_without_code_changes` | 解析 `scenarios/s1_manual_check.json` 仅改时长为 `7`（`t=6` 未完、`t=7` 完成），防写死通过 | **通过** |

### 2. S2 手算预期与反例测试（`crates/sim-core/tests/s2_walk_to_station.rs`，5/5 通过）

| 测试用例 | 核对目标 | 实测结果 |
| --- | --- | --- |
| `s2_01_straight_3_step_walk_arrives_at_t3_and_completes_at_t8` | 直线 `(1,1)->(4,1)` 共 `3` 步于 `t=3` 抵达操作位并切入 `manual_check(5)`，`t=7` 仍余 `1`，`t=8` 唯一完成并释放人与设备，`t=20` 保持 `1` | **通过** |
| `s2_02_obstacle_detour_5_steps_never_crosses_obstacles_and_completes_at_t10` | 障碍 `(2,0)/(2,1)` 迫使走 `5` 步绕行路径，逐 Tick 校验绝不踩入障碍或设备占地，`t=5` 抵达、`t=9` 未完、`t=10` 唯一完成 | **通过** |
| `s2_03_station_footprint_is_impassable_forcing_4_step_detour_completing_at_t9` | 设备占地 `(2,1)` 正好拦在人 `(1,1)` 与操作位 `(3,1)` 之间，人员绕南走 `4` 步绝不穿透设备，于 `t=9` 完成 | **通过** |
| `s2_04_enclosed_unreachable_interaction_spot_is_rejected_with_zero_mutation_or_leaked_occupancy` | 围死操作位 `(4,1)` 返回 `Rejected(UnreachableInteractionPos)`，世界快照全相等、`occupied_by == None`、推进至 `t=20` 零穿墙/零占用 | **通过** |
| `s2_05_chunked_advance_step_tick_and_readonly_view_invariants_hold_mid_walk_and_mid_work` | 步行中段 `t=2` 连续 `50` 次只读 `view()` 零副作用；整段、分块 `2→5→8→10` 与 `10×step_tick()` 摘要完全一致 | **通过** |

### 3. 工具链、跨端构建与无头对齐校验

| 检查命令 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | **通过**（退出码 0） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **通过**（0 警告） |
| `cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings` | **通过**（0 警告） |
| `cargo test --workspace --locked` | **通过**（`11/11`：S1 6/6 + S2 5/5，0 失败） |
| `cargo build --release --locked -p sim-cli -p sim-app` | **通过** |
| `npm --prefix web run build:wasm` / `check` / `build` | **通过**（输出 `sim_wasm` 与 `sim_app` WebGL2 WASM，并随包打入 `simhei.ttf`） |
| `npm --prefix web test` | **5/5 通过**（S1 CLI vs WASM 一致；S2 直行 `t=8`、绕障 `t=10`、不可达拒绝 CLI vs WASM 一致；`WasmLoadError`；S1 & S2 `WorldClient`） |
| `npm --prefix web run test:e2e` | **通过**（静态 HTTP MIME + 4 场景 JSON + 零外链/零 `<select>` + S1/S2 `WorldClient` 闭环） |
| `python scripts/research/verify-rimworld-1.7-local.py` | **通过**（`RimWorld 1.7.5028 rev893`：`Assembly-CSharp.dll` + 20 反编译 `.cs` + 2 官方 `Source` + 4 XML `Defs` 全匹配） |

### 4. 原生桌面与浏览器 WebGL2 实机视觉交互验收

- **原生桌面 OpenGL (`pd-world.exe --smoke-screenshot`)**：退出码 `0`；在 `S2 绕障走向设备` 中段 `t=2` 截图，清晰可见 `(2,0)/(2,1)` 墙体、蓝色人员 `(2,2)`、蓝色 3 步剩余路径折线、`(4,0)` 设备内清晰标题 `"设备检查台-01"` 与 `"已预约"` 标识、右侧占用与日志。
- **浏览器 WebGL2 (`http://127.0.0.1:8000/?v=s2_walk`)**：经浏览器子代理与 `BROWSER_HOST_FACTS` 实测，`0` 控制台/页面报错；依次验证了直行完成后 `J1 | 步行 3 + 检查 5 | t=[0, 8)`、不可达预设红色拒绝 `命令被拒绝: 操作位 (4, 1) 从人员当前位置 (1, 1) 不可达` 且容量占用保持 `0/1`、绕障预设于 `t=5` 抵达操作位并最终在 `t=10` 完成检查（`t=12` 维持 `已完成检查: 1`）。
