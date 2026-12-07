# S1：一个人在设备旁完成一次固定时长人工检查

- 阶段卡：**S1（仅含 Step 1–4 逆向与最小设计；实现见下一张卡 `S0 + S1`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **在一个固定 8×6 房间内，一名人员已经站在 1 台容量为 1 的设备操作位上；收到启动 1 项固定时长（示例 `5` tick）人工检查任务的命令后，`Job` 如何创建、`JobDriver` 如何启动、`Toil` 如何逐 Tick 推进、模拟时钟如何更新，以及完成后如何统一清理状态并释放人与设备？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：生理/心理需求（`Needs`）、情绪与精神状态、24h 排班表、房间统计评分（`RoomStats`）、寻路与移动（`PathFinder` / `Pather`）、待办任务队列（`JobQueue`）、多人资源竞争、设备无人值守自动运行、物理样品与有限耗材、以及 `ThinkTree` 自动挑活。
- 目标非常明确：**先吃透并做实“单个任务在原地的完整生命周期”**，再用独立可运行的最小世界手算验证它。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下每一项结论均通过 `python scripts/research/rw_harness.py` 直接读取 `RimWorld 1.7.5028 rev893` 反编译 C#、官方 `Source/` 与 `Data/Core/Defs/` 核对，对应文件字节与 SHA-256 已全部锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)。

### 1. `Job` 如何创建与配置绑定
- **配置层（静态原型）**：`Verse.JobDef`（官方 `Source/Verse/Defs/DefTypes/JobDef.cs:17-78`，`sha256:238b420fa010`）定义 `driverClass: Type`、`reportString`、`suspendable`、`playerInterruptible` 等静态行为元数据。在 XML 中（如 `Data/Core/Defs/JobDefs/Jobs_Misc.xml` 的 `Wait` 节点，`sha256:537728d9066d`；`Data/Core/Defs/JobDefs/Jobs_Work.xml` 的 `DoBill` 节点，`sha256:0c2cc583de4a`），通过 `<driverClass>` 绑定具体执行器类型。
- **实例层（单次工作意图与目标）**：`Verse.JobMaker.MakeJob`（`Verse/JobMaker.cs:9-67`，`sha256:5361d17d702a`）从对象池取出 `Verse.AI.Job` 实例，**立即分配全局单调不重复的 `loadID = Find.UniqueIDsManager.GetNextJobID()`**（第 12 行），并写入 `def`、`targetA/B/C`、`startTick`（初始 `-1`）等参数。
- **创建执行器**：`Job.MakeDriver(Pawn driverPawn)`（`Verse.AI/Job.cs:602-609`，`sha256:482069c606e1`）按 `def.driverClass` 构造对应 `JobDriver`，绑定 `jobDriver.pawn = driverPawn` 与 `jobDriver.job = this`。

### 2. `JobDriver` 如何启动（`Pawn_JobTracker.StartJob`）
`Verse.AI.Pawn_JobTracker.StartJob`（`Verse.AI/Pawn_JobTracker.cs:252-387`，`sha256:44168aa031a7`）按严格顺序执行：
1. **防重入与单 Tick 死循环防护**（254–276 行）：设置 `startingNewJob = true`（`finally` 复位），累计 `jobsGivenThisTick`，同一 Tick 内超过 10 个 Job 则清预约并转入错误恢复。
2. **清理旧 Job**（286–311 行）：若 `curJob != null`，调用 `CleanupCurrentJob(...)`（或可暂停时挂起）确保不会双重在岗。
3. **绑定当前 Job 与 Driver**（317、331–335 行）：写入 `newJob.startTick = Find.TickManager.TicksGame;`（注意第 317 行记录的时刻！），设置 `curJob = newJob`、`curDriver = curJob.MakeDriver(pawn)`。
4. **预占校验**（336–381 行）：调用 `curDriver.TryMakePreToilReservations(...)`；若返回 `false`，直接走 `EndCurrentJob(JobCondition.QueuedNoLongerValid | Errored)` 撤回，**绝不留下半初始化的执行态**。
5. **生成动作序列并进入第一个 Toil**（367–370 行）：
   - `curDriver.SetInitialPosture();`
   - `curDriver.Notify_Starting();`（设置 `JobDriver.startTick = Find.TickManager.TicksGame`）
   - `curDriver.SetupToils();`（`JobDriver.cs:308-328`：调用 `MakeNewToils()`，校验每个 `Toil` 的 `defaultCompleteMode != Undefined`，设置 `item.actor = pawn`，填入 `toils` 列表）
   - `curDriver.ReadyForNextToil();` → 立即同步进入 `TryActuallyStartNextToil()`（`JobDriver.cs:469-550`，`sha256:ef859011ed62`）。
6. **`TryActuallyStartNextToil` 首次启动动作**（`JobDriver.cs:475-550`）：
   - `curToilIndex++`（从 `-1` 推进到 `0`）；
   - 初始化 **`ticksLeftThisToil = CurToil.defaultDuration;`**（第 505 行，例如 `5`）；
   - 先做 `CheckCurrentToilEndOrFail()`（第 506 行）；若未立即失败/结束，则依次执行 `preInitActions` 与 `initAction`（第 511–545 行）；
   - 若该 Toil 是 `ToilCompleteMode.Instant`，当场递归 `ReadyForNextToil()`（零 Tick 推进链式瞬时步骤）；若是 `Delay`，则停留在 `curToilIndex = 0` 等待后续 Tick 递减。

### 3. 模拟时钟如何更新（`TickManager` 与 `Thing.DoTick`）
- **`TickManager.TickManagerUpdate()`**（`Verse/TickManager.cs:322-359`，`sha256:2ef5c0e7c3b9`）：首先判断 **`if (Paused) return;`**（第 325 行），将现实帧时间 `Time.deltaTime` 与仿真世界彻底隔离开；非暂停时才按倍速累加 `realTimeToTickThrough` 并循环调用 `DoSingleTick()`。
- **`TickManager.DoSingleTick()`**（`Verse/TickManager.cs:361-503`）：
  1. `maps[i].MapPreTick();`（363–367 行）
  2. **`ticksGameInt++;`**（370 行，**关键发现：时钟先自增 1，再派发本 Tick 内全部实体的更新！**）
  3. `tickListNormal.Tick();` → `tickListRare.Tick();`（每 250 Tick 桶） → `tickListLong.Tick();`（每 2000 Tick 桶）（377–379 行，`Verse/TickList.cs:90-115`，`sha256:6e23ceb38e52`）。
  4. 世界系统、故事调度、`MapPostTick()`（452–455 行）。
- **`Thing.DoTick()` → `Pawn.Tick()`**（`Verse/Thing.cs:700-737`，`sha256:f1ef21de415f`；`Verse/Pawn.cs:1538-1575`，`sha256:4e6d45b56fdb`）：
  - 在 1.7 中，`TickerType.Normal` 实体先执行每 Tick 必跑的 `Tick()`，再按自适应间隔运行 `TickInterval(tickDelta)`；
  - `Pawn.Tick()` 第 1573 行固定调用 **`jobs?.JobTrackerTick();`**（`Pawn_JobTracker.cs:131-136`），后者第 133 行固定调用 **`curDriver?.DriverTick();`**。
  - **为什么倒计时放在 `DriverTick()` 而不是 `DriverTickInterval(delta)`**：`Toil` 的 `ticksLeftThisToil--`（`JobDriver.cs:346`）与 `Delay` 完成判定放在每 Tick 必执行的 `DriverTick()` 中，从而不受 1.7 自适应 `TickInterval` 跳帧合并影响，保证 `Delay` 时长绝对精准！

### 4. `Toil` 如何逐 Tick 推进与精准完成边界
看 `JobDriver.DriverTick()`（`Verse.AI/JobDriver.cs:342-426`）：
- **第 346 行**：一进入 `DriverTick()` 立即执行 **`ticksLeftThisToil--;`**；
- **第 359–362 行**：先执行 `CheckCurrentToilEndOrFail()`（检查 `globalFailConditions` 与当前 `CurToil.endConditions`）；
- **第 368–375 行**：若 `CurToil.defaultCompleteMode == ToilCompleteMode.Delay`，判定 **`if (ticksLeftThisToil <= 0)`**：一旦成立，立即调用 `ReadyForNextToil()` 并 `return`（不再执行本 Tick 的 `tickAction`）；
- **`ReadyForNextToil() -> TryActuallyStartNextToil()`**：
  - 先清理当前已完成的 Toil：`CurToil.Cleanup(curToilIndex, this)`（第 483 行）；
  - `curToilIndex++`（例如从 `0` 到 `1`，超出 `toils.Count == 1`）；
  - `!HaveCurToil` 成立（第 495 行）→ 立即调用 **`EndJobWith(JobCondition.Succeeded);`**（第 501 行）并退出！

**以 `defaultDuration = 5` 为例，在 `1.7.5028` 中的逐 Tick 精确算术**：
设初始 `TicksGame = 0`，在进入 Tick 1 前执行 `StartJob`：
- `t=0`（`StartJob` 调用后）：`curToilIndex = 0`，`ticksLeftThisToil = 5`，`initAction` 执行。
- `t=1`（第 1 次 `DoSingleTick` → `TicksGame = 1`）：`DriverTick()` 执行 `5 -> 4`（`> 0`，继续，跑 `tickAction`）。
- `t=2`（`TicksGame = 2`）：`4 -> 3`（继续）。
- `t=3`（`TicksGame = 3`）：`3 -> 2`（继续）。
- `t=4`（`TicksGame = 4`）：`2 -> 1`（`> 0`，**尚未完成**）。
- `t=5`（`TicksGame = 5`）：`1 -> 0`，`0 <= 0` 触发 `ReadyForNextToil()` → `Toil.Cleanup` → `curToilIndex = 1` 越界 → **`EndJobWith(JobCondition.Succeeded)` 在 `t=5` 结算完毕！**
> 结论：RimWorld 1.7 对 `Delay(N)` 的推进天然就是严格精确的半开整数 Tick 区间 **`[start, start + N)`**，不存在相差 1 tick 的含糊空间。

### 5. 完成后如何统一清理状态（防重复完成 & 零残留）
1. **`JobDriver.EndJobWith(JobCondition)`**（`JobDriver.cs:552-558`）：先检查 `!pawn.Destroyed && job != null && pawn.CurJob == job`，仅当该 Driver 仍绑定为 Pawn 的当前工作时才调用 `pawn.jobs.EndCurrentJob(condition)`。
2. **`Pawn_JobTracker.EndCurrentJob`**（`Pawn_JobTracker.cs:419-473`）：统一收口到 **`CleanupCurrentJob(...)`**（475–522 行）：
   - 首行守卫 **`if (curJob == null) return;`**（从根源上保证同一 Job 绝不会清理或完成两次）；
   - `pawn.ClearReservationsForJob(curJob);`（492 行 → `Verse/Pawn.cs:2827-2838`：集中释放该 Job 持有的各层预约）；
   - **`curDriver.ended = true;`** 与 **`curDriver.Cleanup(condition);`**（496–497 行：依次跑 `globalFinishActions` 与当前 `Toil.finishActions`）；
   - `ClearDriver();` 与保存局部引用后 **`curJob = null;`**（499–501 行），清掉在岗状态。
3. **`Toil.Cleanup` 异常隔离**（`Toil.cs:62-79`，`sha256:9aec6af1cbae`）：每条 `finishAction` 独立执行且必须兜住异常（Rust 中无异常机制，改用无副作用、必定执行完所有清理步骤的纯确定性 `cleanup_current_job`）。

---

## Step 3：Reference Experiment 评估（本阶段是否需要原版实机验证）

- **判定结论**：S1 的 5 项核心问题（`ticksGameInt++` 时机、`ticksLeftThisToil = defaultDuration` 初始化、`DriverTick` 先自减再判 `<= 0`、`StartJob` 与 `CleanupCurrentJob` 释放顺序）在 `1.7.5028` 反编译源码中均为线性控制流、无隐藏并发或 Unity 引擎黑盒回调，**静态代码已 100% 证毕**，本阶段无须编写实机探针 Mod。
- **后续触发实验条件**：从 `S2` 起遇到 `Pawn_PathFollower` 与 `Stance` / `Rot4` 交互、或 `S6` 中 `Building_WorkTableAutonomous` 在帧内同刻交接等存在动态序歧义时，使用 `python scripts/research/rw_harness.py experiment-init --stage <Sx>` 启动原版 `RimWorldWin.exe -quicktest` 对拍验证。

---

## Step 4：Independent Design（S1 最小真结构与手算规格）

### A. 保留哪些结构原理（最小真结构，不做后续必推翻的假结构）
1. **时钟与确定性契约**：
   - 使用单调整数 Tick 时钟 `SimTick(u64)`（当前暂约定 `1 tick = 1 模拟秒` 用于清晰手算，与现实 `frame_dt` 解耦；`paused == true` 时 `advance_real_time` 不推进模拟 Tick）。
   - 每个活动严格使用半开整数区间 `[start_tick, start_tick + duration_ticks)`：`step_tick()` 先将 `ticks_game` 从 `t` 递增到 `t + 1`，再运行实体的固定 Tick（对标 `TickManager.DoSingleTick`）；`advance_to(target)` 返回时，所有在 `target` 时刻到期的动作**必须已完成结算**。
2. **真结构骨架（`Job` + `JobDriver` + `Toil` + 统一 `Cleanup`）**：
   - 虽然 S1 只有一种“在操作位进行固定时长人工设备检查”的工作，但为了防止之后从 `S2`（加 Goto Toil）到 `S4`（取消走同一清理路径）再到 `S5`（加 Reservation）重写状态机，**从第一天起即采用贴合 RimWorld 1.7 的最小三元组**：
     - **`JobDefId` & `Job`**：含不可重用的单调 `JobId(u64)`（对应 `loadID`）、`def_id`、`target_station: StationId`、`work_duration_ticks: u64`（从场景配置/命令参数读取，**严禁在引擎代码里硬编码 `5`**）、`start_tick: SimTick`。
     - **`Toil`**：S1 最小只需支持一种原语 `ToilKind::ManualCheck { station: StationId, duration_ticks: u64 }`（显式对应 `ToilCompleteMode::Delay` + `defaultDuration`）。
     - **`JobDriver`**：保存 `job_id`、`toil_index: usize`、`ticks_left_in_toil: u64`、`ended: bool`。
     - **唯一所有者关联 & 统一 `cleanup_current_job(worker_id, JobEndCondition)`**：
       - 人员保存 `current_job: Option<Job>` + `current_driver: Option<JobDriver>`；
       - 设备保存 `occupied_by: Option<(WorkerId, JobId)>`（能力标注“谁占着设备”，S5 再自然演进为共享 `ReservationManager`）；
       - 无论是正常完成（`JobEndCondition::Succeeded`）还是未来 S4 取消，**全部经过唯一函数 `cleanup_current_job`** 清除设备占用、清空 `current_driver`/`current_job` 并递增已完成记录（防重复完成）。
3. **显式记录的 S1 域裁剪（刻意留白）**：
   - 无空间移动（S1 假设人员初始已在唯一设备的操作位，不校验路径寻路，留待 S2）；
   - 无多任务待办队列（S1 同一时刻仅允许接受 1 项人工检查请求，留待 S3）；
   - 无多人、无自动仪器脱离、无样品/耗材、无需求/排班。

### B. 外部命令与只读视图边界（第一天坚持的 6 条约束）
- 唯一世界状态由新 `core` 持有；极简可视调试界面只读 `WorldView`（通过 `&self` 只读借用强制保证 `view()` 绝对无副作用），并通过 `apply_command` 提交命令：
  - `StartManualCheck { station_id: StationId, worker_id: WorkerId, duration_ticks: u64, request_tag: Option<String> }`
  - `StepTick` / `AdvanceTo(SimTick)` / `Reset` / `SetPaused(bool)`
- 同刻内部结算顺序明确固定为：① `ticks_game += 1` → ② 执行人员当前 `JobDriver` 推进（含到期完成与统一清理资源释放）→ ③ （预留：释放后下一工作选择，S3 启用）。
- 对执行中重复发送开始命令：**明确返回拒绝结果**（例如 `CommandRejectedReason::WorkerBusy` / `StationOccupied`），不重置当前 `ticks_left_in_toil`，也不产生部分状态写入。
- 对非法设备/人员 ID 或 `duration_ticks == 0`：**事务校验失败立即拒绝**，世界时间、日志、任务、占用保持原子不变。

### C. S1 独立手算预期时间线（禁止使用被测引擎跑输出再回填）

**S1 默认微小场景参数**：
- 房间：`8 × 6` 固定矩形格网；
- 人员：`1` 人（`WorkerId(1)`），初始已在设备操作位；
- 设备：`1` 台（`StationId(1)`），容量 `1`，检查期间全程独占；
- 检查任务：人工设备检查，配置时长 `duration_ticks = 5`（另有独立校验变体 `duration_ticks = 7`）。

| 模拟时刻 | 命令 / 推进动作 | 任务状态 | `ticks_left_in_toil` | 人员状态 | 设备占有者 | 累计完成记录数 |
| --- | --- | --- | --- | --- | --- | --- |
| `t = 0`（开始前） | 初始世界 | 无当前任务 | `-` | 空闲 | 无（`None`） | `0` |
| `t = 0`（开始后） | 下发 `StartManualCheck(duration=5)` | 进行中（`JobId(1)`） | `5` | 正在检查（`JobId(1)`） | `(WorkerId(1), JobId(1))` | `0` |
| `t = 1` | `advance_to(1)` | 进行中 | `4` | 正在检查 | `(WorkerId(1), JobId(1))` | `0` |
| `t = 2` | `advance_to(2)` | 进行中 | `3` | 正在检查 | `(WorkerId(1), JobId(1))` | `0` |
| `t = 3` | `advance_to(3)` | 进行中 | `2` | 正在检查 | `(WorkerId(1), JobId(1))` | `0` |
| `t = 4` | `advance_to(4)` | 进行中（**未提前完成**） | `1` | 正在检查 | `(WorkerId(1), JobId(1))` | `0` |
| `t = 5` | `advance_to(5)` | 已完成并清理（`current_job = None`） | `-` | 空闲 | 无（`None`） | **`1`**（完成时刻 `t = 5`） |
| `t = 20` | `advance_to(20)` | 无当前任务 | `-` | 空闲 | 无（`None`） | **`1`**（绝不重复完成） |

### D. S1 必过验收断言与反例清单（`S0 + S1` 编码验收标准）
1. **精确完成时刻断言**：`t=4` 完成记录数为 `0`、设备仍被占用、人仍忙碌；推进至 `t=5` 完成记录数立刻变为 `1`、完成记录时刻为 `5`、人与设备均恢复空闲/无占用。
2. **不重复完成断言**：从 `t=5` 继续推进到 `t=20`，完成记录数保持为 `1`，无残留任务或占用。
3. **重复开始防重置反例**：在 `t=2`（`ticks_left_in_toil = 3`）再次发送 `StartManualCheck`，必须被明确拒绝；`ticks_left_in_toil` 仍为 `3`，且仍于 `t=5` 完成。
4. **非法输入原子拒绝反例**：不存在的 `StationId`/`WorkerId` 或 `duration_ticks == 0` 必须拒绝，不生成 `JobId`、不改占用、不写完成记录。
5. **暂停与只读视图不变性**：`paused = true` 时走现实时间推进函数不得完成任务；任意连续调用 `view()` `100` 次前后所有核心状态字段完全一致。
6. **分块推进一致性**：从 `t=0` 一次 `advance_to(5)` 与分块 `advance_to(2) -> advance_to(4) -> advance_to(5)`（以及逐 Tick `step_tick()` × 5）得到完全一致的任务结果、占用与事件日志。
7. **防写死反例（参数可配检查）**：仅将场景配置里的检查时长由 `5` 改为 `7`（不改一行引擎源码），`t=6` 未完成、`t=7` 唯一完成一次。

---

## Step 5：【执行卡 #2】`S0 + S1 Implement & Verify` 实测结果与停步边界

### 1. 本阶段交付物（全部已落实并实测）
1. **归档与洁净起点（S0）**：已在提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建标签 `legacy-v0.4`，将旧 ADR/规格移入 `docs/archive/legacy-v0.4/`，清空全部旧业务代码。
2. **S1 核心内核与可运行场景**：`crates/sim-core/src/{time, ids, scenario, job, world, lib}.rs`、`scenarios/s1_manual_check.json`，以及独立测试 `crates/sim-core/tests/s1_manual_check.rs`。
3. **多端同一套可视界面与无头入口**：`crates/sim-app/src/{app, lib, main, theme, platform/*}.rs`、`crates/sim-cli/src/main.rs`、`crates/sim-wasm/src/lib.rs`、`web/src/world-client.ts`。

### 2. 实测验证结果（区分实测 vs 未测边界）
- **实测通过**：
  - `cargo test --workspace --locked`：6/6 全部通过（覆盖 `t=4/5/20` 手算时间线、重复启动拒绝防重置、非法输入事务不变性、暂停与 100 次只读 `view()`、整段/分块/逐 Tick 一致性、改场景时长为 `7` 防写死）。
  - `cargo fmt --all -- --check`、原生与 `wasm32` 双端 `cargo clippy ... -D warnings`、Release 编译均退出码 `0`。
  - `pd-world.exe --smoke-screenshot` 原生 OpenGL 实机渲染正常；浏览器 WebGL2 `http://127.0.0.1:8000/?v=s1_clean` 实机点击 `开始检查` 推进至 `t=5` 唯一完成、切换人物检查器并推进至 `t=10` 保持 `1` 次，0 报错。
  - `npm --prefix web test`（3/3，含 CLI vs WASM 一致性）与 `npm --prefix web run test:e2e` 均通过。
- **尚未建模与未测边界（严格留待下一关）**：
  - 尚无寻路/移动（S2）、多任务待办队列（S3）、途中取消（S4）、双人竞争（S5）、无人值守自动运行（S6）、快照恢复（S7）、物理样品/耗材（S8–S10）；
  - 本阶段停止扩展，等待审阅后由下一张卡启动 **S2（走到设备与操作位）**。
