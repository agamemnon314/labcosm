# S6：人员可以离开，设备继续运行（人工启动片段与设备自主时间线分离）

- 阶段卡：**S6（`Autonomous Station`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S5：双人竞争与出发前预约](S5-two-workers-reservation.md)
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **当一项“设备自检任务”分成人员启动操作（`2` ticks）与设备独立自主运行（`6` ticks）两段时：如何拆分“人员当前工作 `Job`”、“设备占用 `ReservationManager` / `autonomous_process`”与“整体任务生命周期 `TaskStatus`”，使得人员在 `t=2` 完成启动后立即释放并自由接别的活，设备在 `[2, 8)` 无人工介入下独立推进并在 `t=8` 完成一次，且自动段拒绝强制中途取消（返回明确原因、不破坏运行中的设备过程）？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：物理样品滞留输出位等待卸样（`S8`）、试剂耗材扣料（`S9`）、双设备串联堵塞（`S10`）、中途序列化恢复（`S7`）。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下均已实读本地 `RimWorld 1.7.5028 rev893` 反编译 C# 与官方 `Data/Biotech/Defs/` XML，并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)：

1. **为什么之前 `S1–S5` 不拆出独立设备过程，到 `S6` 才必须拆**：
   - 在原版 `Building_WorkTableAutonomous`（`RimWorld/Building_WorkTableAutonomous.cs:93-100`）与 `Bill_Autonomous`（`RimWorld/Bill_Autonomous.cs:8-137`）中，**设备自己的进程 (`activeBill` + `formingTicks` + `FormingState`) 独立挂载在工作台 Tick 上**：
     ```csharp
     // Building_WorkTableAutonomous.cs:93-100
     protected override void Tick() {
         base.Tick();
         if (activeBill != null && CanWork()) activeBill.BillTick();
     }
     ```
   - 配置层 `Data/Biotech/Defs/RecipeDefs/Recipes_MechGestator_Light.xml:6-8` 也将人工启动耗时 `<workAmount>` 与设备自主耗时 `<formingTicks>` 作为两个完全正交的配方字段配置。
2. **人员如何在启动后脱身而设备继续走完**：
   - `JobDriver_DoBill.MakeNewToils`（`Verse.AI/JobDriver_DoBill.cs:110-112`）顺序挂载 `Toils_Recipe.DoRecipeWork()` → `CheckIfRecipeCanFinishNow()` → `FinishRecipeAndStartStoringProduct()`；
   - `DoRecipeWork` 在 `workLeft <= 0f` 时（`Toils_Recipe.cs:131-135`）调用 **`curJob.bill.Notify_BillWorkFinished(actor)`**：
     - 对 `Bill_Autonomous`（`Bill_Autonomous.cs:81-99`），当 `state == Gathering`（第 86–90 行）时，直接切入 `state = FormingState.Forming`，赋值 `formingTicks = recipe.formingTicks`，并调 `WorkTable.Notify_StartForming(billDoer)`；
   - 紧接着下一条 Toil `CheckIfRecipeCanFinishNow()`（`Toils_Recipe.cs:380-391`）判断 `!curJob.bill.CanFinishNow`（因为 `FormingState` 刚进入 `Forming`，尚非 `Formed`），立即调用 **`EndCurrentJob(JobCondition.Succeeded)`**！
   - 至此 **人员本身的 `Job` 成功结束、释放人与 `ReservationManager` 预约**；但因为 `Bill_Autonomous.ShouldDoNow` 返回 `state != FormingState.Forming`（`Bill_Autonomous.cs:52-59`）且 `PawnAllowedToStartAnew` 检查 `WorkTable.ActiveBill != this`（第 61–72 行），设备虽然已无人在旁，却靠自身 `BillTick()`（第 126–137 行）每 Tick 递减 `formingTicks` 并在 `<= 0` 时转入 `Formed` / `Notify_FormingCompleted()` 宣布完成，其余空闲人员亦无法在自动运行期间强插同一工作台！

---

## Step 3：Reference Experiment 评估

- **判定结论**：`Building_WorkTableAutonomous.Tick`、`Bill_Autonomous` 四态流转（`FormingState`）及 `Toils_Recipe.CheckIfRecipeCanFinishNow` 在 `1.7.5028` 源码中完全透明，无需实机运行 `RimWorldWin.exe`；“自动过程完成即释放设备（无卸样）”与“自动开始后不可中断拒绝策略”为 PD S6 显式选型（符合设计文档第 10 节，并留待 S8 扩展卸样占位）。

---

## Step 4：Independent Design（S6 最小真结构与手算规格）

### A. 最小真结构
1. **三层独立状态**：
   - **任务 (`TaskKind::AutonomousSelfCheck { setup_ticks, auto_ticks }`)**：
     `Pending` → `InProgress`（人工启动 `[0, 2)`）→ **`AutonomousRunning { started_by, setup_job_id, auto_started_tick }`** → `Completed`；
   - **人员 (`WorkerState` + `JOB_DEF_AUTONOMOUS_SETUP`)**：只需执行 `goto_interaction(PatherArrival)` + `autonomous_setup(Delay = setup_ticks)`，在 $t = 2$ `Succeeded` 后立即通过 `cleanup_current_job` 清空 `cur_job`、释放 `ReservationManager` 并恢复空闲（可去接别的工作）；
   - **设备自主进程 (`StationState.autonomous_process: Option<AutonomousProcess>`)**：独立于 `workers` 与 `ReservationManager` 存在；`station` 可接单判定升级为 `!reservations.is_reserved(station.id) && station.autonomous_process.is_none()`（`StationView.is_busy` 忠实反映二者任一占忙！）。
2. **Tick 顺序与半开区间保障**：
   - `World::step_tick()` 顺序：`ticks_game += 1` → `tick_autonomous_station(now)`（仅当 `now > auto_start_tick` 时递减 `ticks_remaining`，避免交接同刻重叠多扣 1 tick！）→ 推进各 `worker` 的 `PatherTick` / `DriverTick`（若启动片段于本刻 `Succeeded`，则清理人与预约并挂上 `autonomous_process { auto_start_tick: now, ticks_remaining: auto_ticks }`）→ `arbitrate_work(now)`。
3. **取消策略边界（S6 显式约定）**：
   - 启动片段 `[0, 2)` 内调用 `CancelTask`：允许立即取消、走 `cleanup_current_job(InterruptForced, now)`、释放人与预约，**不启动** `autonomous_process`；
   - 自动阶段 `[2, 8)` 内调用 `CancelTask`：拒绝返回 `RejectReason::AutonomousRunNotInterruptible { task_id, station_id, ticks_remaining }`，**世界零修改**，设备照常于 `t=8` 完工；
   - 在 `[2, 8)` 调用 `CancelJob(J1)`：因人员启动工作已在 `t=2` 结束，明确返回 `RejectReason::JobNotActive { job_id: J1 }`，**不干扰正在运行的设备过程**。

### B. 独立手算预期时间线（默认 `2t 人工启动 + 6t 设备自动`）

| 区间 / 时刻 | 人员 `W1` | 预约 `reservations` | 设备自主进程 `autonomous` | `StationView.is_busy` | 整体任务 `T1` | 完成数 |
| --- | --- | --- | --- | --- | --- | --- |
| `t = 0`（开始后） | `autonomous_setup` (`J1`) `[0,2)` | `(W1, J1)` | `None` | `true` | `InProgress` | `0` |
| `t = 1` | 工作中（余 `1`） | `(W1, J1)` | `None` | `true` | `InProgress` | `0` |
| **`t = 2`**（交接） | **空闲（已释放）** | **`None`（已释放）** | **`Some(0/6, 剩余 6)`** | **`true`** | **`AutonomousRunning`** | `0` |
| `t = 5` | 空闲 | `None` | `Some(3/6, 剩余 3)` | `true` | `AutonomousRunning` | `0` |
| `t = 7` | 空闲 | `None` | `Some(5/6, 剩余 1)` | `true` | `AutonomousRunning` | `0` |
| **`t = 8`**（结束） | 空闲 | `None` | **`None`（已释放）** | **`false`** | **`Completed`** | **`1`** |
| `t = 20` | 空闲 | `None` | `None` | `false` | `Completed` | **`1`** |

---

## Step 5：Implement & Verify（`S6` 实测结果与停步边界）

### 1. 本阶段交付物（全部已落实并实测）
1. **核心人机解耦模型（`crates/sim-core`）**：
   - [`job.rs`](../../crates/sim-core/src/job.rs) 新增 `JOB_DEF_AUTONOMOUS_SETUP` / `TOIL_AUTONOMOUS_SETUP`；
   - [`scenario.rs`](../../crates/sim-core/src/scenario.rs) 新增 `SCENARIO_SCHEMA_S6`、`StationDef.default_auto_{setup,run}_ticks`、`InitialTaskDef.autonomous` / `auto_ticks`、`ScenarioDef::s6_default()` 与 [`s6_autonomous_check.json`](../../scenarios/s6_autonomous_check.json)；
   - [`world.rs`](../../crates/sim-core/src/world.rs) 新增 `AutonomousProcess`、`TaskKind::AutonomousSelfCheck`、`TaskStatus::AutonomousRunning`、`Command::EnqueueAutonomousSelfCheck`、`RejectReason::AutonomousRunNotInterruptible`，以及严格先于员工动作推进的 `tick_autonomous_station(now)`；
   - [`crates/sim-core/tests/s6_autonomous_station.rs`](../../crates/sim-core/tests/s6_autonomous_station.rs)（5/5 通过），同时保证 S1–S5 全部 `26/26` 回归测试零回退通过。
2. **多端同一套界面与 CLI / WASM 对齐**：
   - [`crates/sim-cli/src/main.rs`](../../crates/sim-cli/src/main.rs) 新增 `--commands-json` 时序命令测试支持；
   - [`crates/sim-wasm/src/lib.rs`](../../crates/sim-wasm/src/lib.rs) 新增 `apply_command_json` 与 `default_s6`；
   - [`crates/sim-app/src/app.rs`](../../crates/sim-app/src/app.rs) & [`main.rs`](../../crates/sim-app/src/main.rs) 完整呈现 `S1–S6` 预设、双人渲染与轨迹、青色 `"自动 spent/total"` 进度条、`+人工检查`/`+自动自检`/`取消当前任务` 操作条与任务/等候检查器；
   - [`web/src/world-client.ts`](../../web/src/world-client.ts)、[`web/tests/wasm-parity.test.mjs`](../../web/tests/wasm-parity.test.mjs)、[`web/tests/world-client.test.mjs`](../../web/tests/world-client.test.mjs)、[`web/scripts/e2e-verify.mjs`](../../web/scripts/e2e-verify.mjs)。

### 2. 实测验证结果与停步边界
- **实测通过**：
  - `cargo test --workspace --locked`：**31/31 通过**（`S1` 6 + `S2` 5 + `S3` 5 + `S4` 5 + `S5` 5 + `S6` 5）；
  - `cargo fmt --all -- --check`、原生与 `wasm32` 双端 `cargo clippy ... -D warnings`、Release 编译均退出码 `0`；
  - `npm --prefix web test`：**7/7 通过**（全量覆盖 `S1–S6` CLI vs WASM 摘要对齐、S4 替换取消、S6 自动不可中断拒绝、S5 双人争抢）；`npm --prefix web run test:e2e` 通过；
  - 原生桌面 `pd-world.exe --smoke-screenshot` 实测 `S6` `t=5` 中段画面（W1 已释放空闲、设备青色 `自动 3/6`、T2 排队）；浏览器 WebGL2 `http://127.0.0.1:8000/?v=s6_auto` 经浏览器子代理与 `BROWSER_HOST_FACTS` 实测 S6 `t=3` 放人与红框拒绝取消、`t=8` 完工，以及 `S5` 双人同框渲染（`0` 报错）；
  - `python scripts/research/verify-rimworld-1.7-local.py`：本地 `RimWorld 1.7.5028 rev893` 校验通过（`1` 程序集 + `33` 反编译 `.cs` + `2` 官方 `Source` + `5` XML `Defs`）。
- **尚未建模与停步边界**：
  - 已完成 `S0–S6` 主线全部 6 关；尚未实现 `S7`（中途快照保存与重放）、`S8`（物理样品搬运与待取占位）、`S9`（有限耗材账本）、`S10`（双设备两道工序串联阻塞）。

