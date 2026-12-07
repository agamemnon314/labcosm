# PD World — 验收与实测记录（当前阶段 `S1–S6`）

> `legacy-v0.4`（引擎 `0.3.0`）历史基线的 `T01`–`T27` 记录已随代码封存至标签 `legacy-v0.4`；当前主干为全新从零重建线，仅宣称已实际实现的阶段与已实测通过的验证项。

## 2026-12-07：`S0 + S1 → S6` 实测汇总（Rust `31/31` + Node/WASM `7/7`）

### 1. 分阶段核心内核手算与反例测试（`cargo test --workspace --locked`，`31/31` 通过）

| 阶段测试文件 | 用例数 | 核对核心边界 | 实测结果 |
| --- | --- | --- | --- |
| [`s1_manual_check.rs`](../crates/sim-core/tests/s1_manual_check.rs) | **6/6** | `t=4/5/20` 边界、重复开始不重置、非法输入原子性、暂停/只读 `view()`、分块一致、`duration=7` 防写死 | **通过** |
| [`s2_walk_to_station.rs`](../crates/sim-core/tests/s2_walk_to_station.rs) | **5/5** | 直行 `3t→8t`、障碍绕行 `5t→10t`、设备占地不可穿越 `4t→9t`、围死不可达零占用拒绝、步行中 `view()` 纯度 | **通过** |
| [`s3_task_queue.rs`](../crates/sim-core/tests/s3_task_queue.rs) | **5/5** | 排队 `[0,3)+[3,8)` 连续交接、忙碌入队不覆盖在职、Pending 零占槽、`3+3+5→11`、非法入队零变更 | **通过** |
| [`s4_cancel_job.rs`](../crates/sim-core/tests/s4_cancel_job.rs) | **5/5** | `t=2` 取消重开 + `t=3` 过期取消不误伤 + `t=5` 不复活 + `t=7` 新单完成、途中 `(3,1)` 停步释放、完成后取消拒绝 | **通过** |
| [`s5_two_workers_reservation.rs`](../crates/sim-core/tests/s5_two_workers_reservation.rs) | **5/5** | `[0,4)+[4,8)` 互斥无插队、同单争抢唯一成交、出发前预约避免白跑、撤回等待请求、不可达者零泄露占槽 | **通过** |
| [`s6_autonomous_station.rs`](../crates/sim-core/tests/s6_autonomous_station.rs) | **5/5** | `[0,2)` 启动释放人与预约、`[2,8)` 自动独立运行至 `t=8`、启动期取消拦截自主段、自动段拒绝取消、第 2 人等待到 `t=8` | **通过** |

### 2. 工具链、跨端构建与无头对齐校验

| 检查命令 | 实测结果 |
| --- | --- |
| `cargo fmt --all -- --check` | **通过**（退出码 0） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **通过**（0 警告） |
| `cargo clippy -p sim-app --lib --target wasm32-unknown-unknown --locked -- -D warnings` | **通过**（0 警告） |
| `cargo test --workspace --locked` | **31/31 通过** |
| `cargo build --release --locked -p sim-cli -p sim-app` | **通过** |
| `npm --prefix web run build:wasm` / `check` / `build` | **通过**（同时输出 `sim_wasm` 与 `sim_app` WebGL2 WASM 及 `simhei.ttf`） |
| `npm --prefix web test` | **7/7 通过**（`S1` / `S2` / `S3–S6` `sim-cli` vs `sim-wasm` 摘要一致性、`WasmLoadError`、`WorldClient` `S1/S2/S6`） |
| `npm --prefix web run test:e2e` | **通过**（静态 HTTP MIME + `S1–S6` 全部场景 JSON + 零外链/零 `<select>` + S6/S5 `WorldClient` E2E 闭环） |
| `python scripts/research/verify-rimworld-1.7-local.py` | **通过**（`RimWorld 1.7.5028 rev893`：`Assembly-CSharp.dll` + 33 反编译 `.cs` + 2 官方 `Source` + 5 XML `Defs` 全匹配） |

### 3. 原生桌面与浏览器 WebGL2 实机视觉交互验收

- **原生桌面 OpenGL (`pd-world.exe --smoke-screenshot`)**：退出码 `0`；在 `S6` `t=5` 截屏验证人机分离运行中（`W1` 已释放变白、`设备检查台-01` 青色 `"自动 3/6"`、右侧队列显示 `T1 自动运行中` 与 `T2 待办` 及 `R2 · W1 申请 T2`）。
- **浏览器 WebGL2 (`http://127.0.0.1:8000/?v=s6_auto`)**：经浏览器子代理与 `BROWSER_HOST_FACTS` 实测，`0` 控制台/页面报错：
  - 验证 `S6` `t=3` `W1` 已释放、设备青色 `"自动 1/6"`、点击 `取消当前任务` 弹出红色 `"任务 T1 已进入设备 S1 自动过程 (剩余 5 ticks)：自动过程不可中断"`、推进至 `t=8` 完工并生成 `J1 (W1) | 步0+人2+自6 | t=[0, 8)` 记录；
  - 切换 `S5 双人争抢设备` 推进至 `t=5` 同框验证：`W1` 绿色在位 `人工 2/4`，`W2` 橙色在 `(6,1)` 等候 `R2 · W2 申请 T2`，墙体 `(2,3)/(5,3)` 与双人检查器清晰渲染。
