# PD World — 验收与实测记录（当前阶段 S1）

> `legacy-v0.4`（引擎 `0.3.0`）历史基线的 `T01`–`T27` 记录已随代码封存至标签 `legacy-v0.4`；当前主干为全新从零重建线，仅宣称已实际实现的阶段与已实测通过的验证项。

## 2026-12-07：S0 + S1 实测记录

### 1. S1 手算预期与反例测试（`crates/sim-core/tests/s1_manual_check.rs`，6/6 通过）

| 测试用例 | 核对目标 | 实测结果 |
| --- | --- | --- |
| `s1_01_hand_calculated_5_tick_timeline_and_no_double_completion` | `t=0` 启动、`t=4` 余 `1` 未完、`t=5` 唯一完成并释放人与设备、`t=20` 仍为 `1` | **通过** |
| `s1_02_duplicate_start_while_running_is_rejected_without_resetting_progress` | `t=2` 重复发送 `StartManualCheck` 返回 `Rejected(WorkerBusy)` 且不重置进度，仍于 `t=5` 完成 | **通过** |
| `s1_03_invalid_station_worker_duration_and_backward_time_never_mutate_world` | 非法 `WorkerId(99)` / `StationId(99)` / `duration_ticks=0` / 倒退推进均拒绝且世界零变更 | **通过** |
| `s1_04_paused_real_time_does_not_advance_and_views_have_zero_side_effects` | 暂停下 `advance_real_time(120.0, 5)` 推进 `0` tick；100 次 `view()` 零副作用；取消暂停 5s 完结 | **通过** |
| `s1_05_chunked_and_step_tick_match_single_advance_to` | 整段 `advance_to(5)`、分块 `2→4→5` 与逐 Tick `step_tick()` × 5 全状态与摘要一致 | **通过** |
| `s1_06_changing_scenario_duration_to_7_completes_at_t7_without_code_changes` | 解析 `scenarios/s1_manual_check.json` 仅改时长为 `7`（`t=6` 未完、`t=7` 完成），防写死通过 | **通过** |

### 2. 工具链、跨端构建与无头对齐校验

| 检查命令 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | **通过**（退出码 0） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **通过**（0 警告） |
| `cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings` | **通过**（0 警告） |
| `cargo test --workspace --locked` | **通过**（`sim-core` 6/6，其余 crate 编译并运行 0 失败） |
| `cargo build --release --locked -p sim-cli -p sim-app` | **通过** |
| `npm --prefix web run build:wasm` / `check` / `build` | **通过**（同时输出 `sim_wasm` 与 `sim_app` WebGL2 WASM，并随包打入 `simhei.ttf`） |
| `npm --prefix web test` | **3/3 通过**（`sim-cli` vs `sim-wasm` 在 `t=4/5/20` 与 `duration=7` 一致；`WasmLoadError` 显式报错；`WorldClient` 闭环） |
| `npm --prefix web run test:e2e` | **通过**（静态 HTTP MIME + 零外链/零 `<select>` + S1 `WorldClient` 全流程） |
| `python scripts/research/verify-rimworld-1.7-local.py` | **通过**（`RimWorld 1.7.5028 rev893`：`Assembly-CSharp.dll` + 13 反编译 `.cs` + 1 官方 `Source` + 2 XML `Defs` 全匹配） |

### 3. 原生桌面与浏览器 WebGL2 实机视觉交互验收

- **原生桌面 OpenGL (`pd-world.exe --smoke-screenshot`)**：退出码 `0`；输出中段运行截图（`t=3 tick`、`设备检查台-01` 进度 `3/5`、`容量占用: 1/1 · W1 / J1`、中文字体与右侧日志完整渲染）。
- **浏览器 WebGL2 (`http://127.0.0.1:8000/?v=s1_clean`)**：经浏览器子代理与 `BROWSER_HOST_FACTS` 实测，`<canvas id="pd-canvas">`（`1280×800`）正常渲染，点击 `开始检查 (Start)` 后实时推进到 `t=5` 唯一完成、释放人与设备，点击 `研究员陈澄` 切换检查器显示 `空闲 (无当前 Job)`、`完成记录 (1): J1 | W1 -> S1 | t=[0, 5)`，且 `t=10 tick` 时保持 `已完成检查: 1`，全程无控制台/页面报错。
