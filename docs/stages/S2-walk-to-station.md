# S2：从房间另一端走到同一台设备（空间格网、建筑占地与操作位、`Goto` Toil 与不可达拒绝）

- 阶段卡：**S2（`Walk to Station`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S1：单人原地人工设备检查](S1-single-manual-work.md)
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **在一个固定 8×6 房间中存在墙体/障碍格网与 1 台设备（其物理占地 `footprint_pos` 与人员操作位 `interaction_pos` 分离），当 1 名人员初始站在远离设备操作位的位置并收到 `StartManualCheck` 命令时：如何先做可达性校验并拒绝不可达命令（绝不泄漏设备占用或穿墙），如何在寻路推进中逐 Tick 绕开障碍与设备本体走到操作位，如何在到达操作位后平滑切换为 `ManualStationCheck` 检查动作并严守半开区间 `[0, walk_ticks) + [walk_ticks, walk_ticks + check_ticks)` 算术，同时保证 S1（距离为 0）回归 100% 不变？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：多任务排队（`S3`）、步行或检查中途取消（`S4`）、双人竞争与通用 `ReservationManager`（`S5`）、无人值守自动运行阶段（`S6`）、序列化快照与中断重连（`S7`）、物理样品/耗材/库存（`S8–S10`）。
- 不研究也不实现：8 向斜走代价系数、地形移动速度惩罚、门自动开启延时、多格/旋转建筑推导矩阵、`Region/District` 分区缓存。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下每一条机制均通过 `scripts/research/rw_harness.py` 直接检查本地 `RimWorld 1.7.5028 rev893` 反编译 C#、官方 `Source/` 与 `Data/Core/Defs/`，全部引用文件的字节数、行数与 SHA-256 已锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json) 并由 `verify-rimworld-1.7-local.py` 验真。

### 1. 建筑占地 vs 操作位（`footprint` vs `InteractionCell`）与通行性
- **`Verse.ThingDef`**（官方 `Source/Verse/Defs/DefTypes/ThingDef.cs:90-94`，`sha256:93d5cbdece16`）：将实体的视觉/物理占位与操作者站立位明确分离，定义了 `hasInteractionCell: bool`、`interactionCellOffset: IntVec3` 与通行性 `passability: Traversability`。
- **实际工作台 XML 配置**（`Data/Core/Defs/ThingDefs_Buildings/Buildings_Production.xml`，`sha256:3221c30adc22`）：如 `ElectricStove` / `FueledStove`（第 706–709、800–803 行）配置 `<hasInteractionCell>True</hasInteractionCell>`、`<interactionCellOffset>(0,0,-1)</interactionCellOffset>`；大型不可通行设备如 `NutrientPasteDispenser`（第 1737、1773–1774 行）配置 `<passability>Impassable</passability>`、`<interactionCellOffset>(0,0,3)</interactionCellOffset>`。
- **`Verse.Traversability`**（`Verse/Traversability.cs:3-8`，`sha256:ecae49009b45`）：枚举通行级别 `Standable` / `PassThroughOnly` / `Impassable`。
- **`Thing.InteractionCell` 与 `ThingUtility.InteractionCellWhenAt`**（`Verse/Thing.cs:504`，`sha256:f1ef21de415f`；`Verse/ThingUtility.cs:83-141`，`sha256:f56633baafb5`）：有明确操作位偏置时按中心+旋转计算操作格，否则按近邻可达逻辑回退。
- **`GenPath.ResolvePathMode`**（`Verse.AI/GenPath.cs:14-23`，`sha256:0fce6d43a43f`）：当 `peMode == PathEndMode.InteractionCell`（`Verse.AI/PathEndMode.cs:3-10`，`sha256:dfcb07fe604c`）且目标是 `Thing` 时，统一改写为 **`peMode = PathEndMode.OnCell`** 并把寻路目标改写为 **`dest.Thing.InteractionCell`**——也就是**先解析到操作位格子，再把移动终点视为踩上该格**。

### 2. `Goto` Toil 与已在操作位的零距离分支
- **`Toils_Goto.GotoThing` / `Toils_Goto.GotoCell`**（`Verse.AI/Toils_Goto.cs:12-88`，`sha256:e5e9692140fb`）：
  - 默认完成模式为 **`ToilCompleteMode.PatherArrival`**（第 26、67、86 行）；
  - `GotoCell` 在 `initAction` 中先判断 **`if (actor.Position == target.Cell)`**（第 57、77 行）：若人员已站在目标格，则 `pather.StopDead()` 并立即调用 `actor.jobs.curDriver.ReadyForNextToil()`，在同一启动时刻直接切入下一道工作 Toil；否则调用 `actor.pather.StartPath(...)`（第 64、83 行）。
- **`Pawn_PathFollower.StartPath`**（`Verse.AI/Pawn_PathFollower.cs:154-202`，`sha256:8d4b5cb0ad25`）：
  - 先用 `GenPath.ResolvePathMode` 解析目标格（第 156 行）；
  - 若 `CanReach` 不通过，立即调用 `PatherFailed()` 终止（第 168–172 行）；
  - 若已经在终点（`AtDestinationPosition()`，第 184–188 行），直接 `PatherArrived()`；
  - 否则置位 `moving = true` 并申请路径（第 195–200 行）。

### 3. 逐 Tick 行走与同刻到站接力（`Pawn.Tick` 的关键顺序发现）
- **`Pawn.Tick()` 执行顺序**（`Verse/Pawn.cs:1538-1575`，`sha256:4e6d45b56fdb`）：
  - 第 **1555** 行：先执行 `pather.PatherTick();`；
  - 第 **1573** 行：后执行 `jobs?.JobTrackerTick();`（进而调用 `curDriver?.DriverTick()`）。
- **到站回调链**：`Pawn_PathFollower.PatherTick()`（`Pawn_PathFollower.cs:256-260, 357-360, 586-685`）在到达终点格时调用 **`PatherArrived()`**（第 560–571 行）：`StopDead()` 并调用 **`pawn.jobs.curDriver.Notify_PatherArrived()`**（第 569 行）→ `JobDriver.Notify_PatherArrived()`（`Verse.AI/JobDriver.cs:635-641`，`sha256:ef859011ed62`）触发 `ReadyForNextToil()`，把 `curToilIndex` 从 `Goto` 推进到下一道工作 `Toil(Delay)`。
- **核心时序陷阱与 PD 显式收敛**：因为在 RimWorld 原版中，`Pawn.Tick()` 第 1555 行 `PatherTick()` 刚于 Tick $t$ 到达并切换为下一道 `Delay(D)`，同 Tick 第 1573 行的 `DriverTick()` 紧接着会再扣减 1 次 `ticksLeftThisToil`，相当于把“抵达操作位的那 1 tick”同时既用来移动最后一格、又用来做掉第 1 tick 的实际工作（导致 $3$ 格步行 + $5$ tick 检查在 $t=7$ 就完成，而非 $3+5=8$）。对需要**严格可手算、且明确满足半开区间叠加 `[0, walk) + [walk, walk + duration)`** 的 PD 微世界而言，必须在设计层明确消除这一同刻重叠扣减（见 Step 4）。

### 4. 不可达校验与异常清场
- **工作选择前置可达校验**：`Reachability.CanReach`（`Verse/Reachability.cs:97-140`，`sha256:ac762c114041`）在分配与占用资源前校验终点是否可达；若执行期寻路失败，`PatherFailed()`（`Pawn_PathFollower.cs:573-584`）→ `JobDriver.Notify_PatherFailed()`（`JobDriver.cs:643-646`）走统一的 `EndJobWith(JobCondition.ErroredPather)` → `CleanupCurrentJob` 清掉所有预约与占槽。

---

## Step 3：Reference Experiment 评估

- **判定结论**：`Pawn.Tick`（1555 vs 1573 行）、`Toils_Goto.GotoCell`（57–64 行）与 `Pawn_PathFollower`（154–260、560–584 行）的控制流完全显式、线性，无黑盒引擎回调；其中同刻重叠与否是我们自主选择的微世界半开区间叠加语义（而非未确认的黑盒）。本阶段 **不需要** 额外启动 `RimWorldWin.exe` 实机探针。

---

## Step 4：Independent Design（S2 最小真结构与手算规格）

### A. 提取的原理与两条显式 PD 简化适配
1. **继续沿用并扩展 S1 最小真结构（绝不回炉重构）**：
   - 每个 `ManualStationCheck` 作业在创建时均匀生成 **2 个 `Toil`**：
     1. `Toil { debug_name: "goto_interaction", complete_mode: ToilCompleteMode::PatherArrival, default_duration: walk_ticks }`
     2. `Toil { debug_name: "manual_check", complete_mode: ToilCompleteMode::Delay, default_duration: duration }`
   - 保持 `JobDriver`、`Pawn_JobTracker` 式的唯一收口 `cleanup_current_job(condition, now)`，同时在清理时统一执行 `worker.pather.stop_dead()`。
2. **显式 PD 适配 1 — 静态四邻域等权 BFS 寻路（`crates/sim-core/src/spatial.rs`）**：
   - S2 只建模“房间壁垒 / 静态障碍 + 设备不可穿过占地（`station.footprint_pos`）”；
   - 移动采用固定顺序的 4 邻域正交格网步进（北 `(0,-1)` → 东 `(1,0)` → 南 `(0,1)` → 西 `(-1,0)`），每步恒定消耗 **`1 tick / 格`**（不引入斜走 $\sqrt{2}$ 或地形权值）；
   - `blocked = obstacles ∪ {station.footprint_pos}` 均视为 `Impassable`：人员绝不允许踩进障碍格或设备占地格，且路径在进入 `station.interaction_pos` 时结束。
3. **显式 PD 适配 2 — 半开区间不重叠语义（`toil_started_tick` 守卫）**：
   - 在 `JobDriver` 上记录 **`toil_started_tick: SimTick`**：
     - 当在 $t = 0$ 创建作业且**已在操作位**（`walk_ticks == 0`，即 S1 情况）：在 $t = 0$ 同步完成 `Goto` 并进入 `ManualStationCheck(Delay)`，`toil_started_tick = SimTick(0)`。随后第 $t = 1..5$ 的 `driver_tick(now)` 均满足 `now > toil_started_tick`，于是恰好消耗 `[0, 5)`，于 **$t = 5$** 完成（S1 100% 回归）。
     - 当人员在远处（`walk_ticks = W > 0`）：`pather_tick()` 在 $t = 1, \dots, W$ 逐格走完路径并在 **$t = W$** 踏上 `interaction_pos`，调用 `notify_pather_arrived(SimTick(W))` 切入 `ManualStationCheck(Delay)`，将 **`toil_started_tick = SimTick(W)`** 记为该检查 Toil 的起点。在同一 Tick $W$ 随后的 `driver_tick(SimTick(W))` 中，因 `now <= toil_started_tick`，**不重复扣减该刚进入的 `Delay` Toil**；从 $t = W + 1$ 起开始真正计工，消耗 `[W, W + D)`，于 **$t = W + D$** 唯一完成！
4. **不可达操作位的原子拒绝（零状态泄漏）**：
   - `apply_command(StartManualCheck)` 在**创建 `JobId` 或写入 `station.occupied_by` 之前**，先执行 `find_shortest_path(room, blocked, worker.pos, station.interaction_pos)`；
   - 若返回 `None`，立即返回 `CommandOutcome::Rejected { reason: RejectReason::UnreachableInteractionPos { worker_pos, interaction_pos } }`：世界状态、`UniqueIdsManager`、设备占用 `occupied_by == None`、人员位置均**零修改**。

### B. S2 场景参数与独立手算时间线（禁止用被测代码反填）

#### 用例 1：直线步行 3 格 + 5 Tick 检查（`s2_walk_to_station`，目标 `t = 8`）
- 房间 `8×6`，无障碍，设备占地 `(4,0)`，操作位 `(4,1)`，人员初始位置 `(1,1)`，检查时长 `5`。
- 手算最短正交路径：`(1,1) → (2,1) → (3,1) → (4,1)`，共 **`3` 步**。
- 期望区间：步行 `[0, 3)` + 检查 `[3, 8)`，预计完成 `t = 8`。

| 时刻 | 动作 | 人员位置 | `moving` | 当前 Toil | `ticks_remaining` (检查) | 设备占有者 | 累计完成数 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `t = 0`（开始前） | 初始状态 | `(1,1)` | `false` | 无 | `0` | `None` | `0` |
| `t = 0`（开始后） | `StartManualCheck` | `(1,1)` | `true` | `goto_interaction` | `5` | `(W1, J1)` | `0` |
| `t = 1` | `step_tick()` | `(2,1)` | `true` | `goto_interaction` | `5` | `(W1, J1)` | `0` |
| `t = 2` | `step_tick()` | `(3,1)` | `true` | `goto_interaction` | `5` | `(W1, J1)` | `0` |
| `t = 3` | `step_tick()` | **`(4,1)`** | **`false`** | **`manual_check`** | **`5`**（刚入位） | `(W1, J1)` | `0` |
| `t = 4..7` | `advance_to(7)` | `(4,1)` | `false` | `manual_check` | `4 -> 1` | `(W1, J1)` | `0` |
| `t = 8` | `advance_to(8)` | `(4,1)` | `false` | 无（已清理） | `0` | **`None`** | **`1`** |
| `t = 20` | `advance_to(20)` | `(4,1)` | `false` | 无 | `0` | `None` | **`1`** |

#### 用例 2：绕障碍步行 5 格 + 5 Tick 检查（`s2_detour_obstacle`，目标 `t = 10`）
- 同上 `8×6` 房间，新增障碍格 `[(2,0), (2,1)]`，挡住直线路径。
- 手算唯一最短正交绕行路线：`(1,1) → (1,2) → (2,2) → (3,2) → (3,1) → (4,1)`，共 **`5` 步**，绝不踏入 `(2,0)/(2,1)/(4,0)`。
- 期望区间：步行 `[0, 5)`（`t=5` 抵达 `(4,1)`）+ 检查 `[5, 10)`（`t=9` 剩余 `1` 未完成，`t=10` 唯一完成 1 次）。

#### 用例 3：设备本体占地格不可穿透（`4` 格绕设备 → `t = 9`）
- 房间 `8×6`，障碍 `(2,0)`，人员 `(1,1)`，设备本体占 `(2,1)`，操作位 `(3,1)`，检查时长 `5`。
- 因 `(2,1)` 为设备占地（`Impassable`）且 `(2,0)` 为墙体，最短路为 `(1,1) → (1,2) → (2,2) → (3,2) → (3,1)` = **`4` 步**；人员全程不得踩入 `(2,1)`，`t=4` 抵达，`t=8` 未完成，`t=9` 完成。

#### 用例 4：操作位完全被围死不可达（`s2_unreachable`）
- 房间 `8×6`，人员 `(1,1)`，设备占地 `(4,0)`，操作位 `(4,1)`，障碍 `[(3,1), (5,1), (4,2)]` 将 `(4,1)` 四邻域全封死。
- 发送 `StartManualCheck` 必须返回 `Rejected(UnreachableInteractionPos)`；人员仍停留在 `(1,1)`（绝不穿墙），`station.occupied_by == None`（零占槽泄漏），推进到 `t=20` 仍无变化。

---

## Step 5：Implement & Verify（`S2` 实测结果与停步边界）

### 1. 本阶段交付物（全部已落实并实测）
1. **核心空间与行进引擎（`crates/sim-core`）**：
   - 新增 [`spatial.rs`](../../crates/sim-core/src/spatial.rs)（`find_shortest_path` 静态 4 邻域等权 BFS，墙体障碍与 `station.footprint_pos` 均不可穿过）；
   - 升级 [`scenario.rs`](../../crates/sim-core/src/scenario.rs)（`SCENARIO_SCHEMA_S2`、`obstacles`、S1/S2 分级校验与 `s2_default` / `s2_detour_default` / `s2_unreachable_default`）；
   - 升级 [`job.rs`](../../crates/sim-core/src/job.rs)（`ToilCompleteMode::PatherArrival`、`PawnPather`、`toil_started_tick` 半开区间守卫）；
   - 升级 [`world.rs`](../../crates/sim-core/src/world.rs)（接单前可达性校验与 `UnreachableInteractionPos` 原子拒绝、同 Tick 内 `PatherTick -> DriverTick -> Cleanup` 确定性衔接、零泄露清场）。
2. **S2 场景剧本与独立测试**：
   - [`s2_walk_to_station.json`](../../scenarios/s2_walk_to_station.json)（3 步直行 + 5 tick 检查 → `t=8`）、[`s2_detour_obstacle.json`](../../scenarios/s2_detour_obstacle.json)（5 步绕障 → `t=10`）、[`s2_unreachable.json`](../../scenarios/s2_unreachable.json)（围死不可达）；
   - [`crates/sim-core/tests/s2_walk_to_station.rs`](../../crates/sim-core/tests/s2_walk_to_station.rs)（5 项独立手算与反例验收），同时保持 [`s1_manual_check.rs`](../../crates/sim-core/tests/s1_manual_check.rs) **6/6 零改动全绿**。
3. **跨端视觉调试界面与 WASM 一致性**：
   - [`crates/sim-app/src/app.rs`](../../crates/sim-app/src/app.rs) 新增预设切换条（`S2 直线走向设备` / `S2 绕障走向设备` / `S2 操作位不可达` / `S1 原地检查`）、深色 `"墙体"` 障碍渲染、蓝色规划路径折线、在途 `"已预约"` 标识与步行计数明细；
   - [`crates/sim-wasm/src/lib.rs`](../../crates/sim-wasm/src/lib.rs)、[`web/src/world-client.ts`](../../web/src/world-client.ts)、[`web/tests/wasm-parity.test.mjs`](../../web/tests/wasm-parity.test.mjs)、[`web/tests/world-client.test.mjs`](../../web/tests/world-client.test.mjs) 与 [`web/scripts/e2e-verify.mjs`](../../web/scripts/e2e-verify.mjs)。

### 2. 实测验证结果（区分实测 vs 未测边界）
- **实测通过**：
  - `cargo fmt --all -- --check`（退出码 `0`）、原生与 `wasm32` 双端 `cargo clippy ... -D warnings`（`0` 警告）、`cargo build --release --locked -p sim-cli -p sim-app`（退出码 `0`）。
  - `cargo test --workspace --locked`：**11/11 通过**（`s1_manual_check` 6/6 + `s2_walk_to_station` 5/5）。
  - `npm --prefix web test`：**5/5 通过**（含 `sim-cli` vs `sim-wasm` 在 `s2_walk_to_station` `t=2/3/7/8`、`s2_detour_obstacle` `t=3/5/9/10` 与 `s2_unreachable` 拒绝响应的全摘要一致），`npm --prefix web run test:e2e` 通过。
  - 原生桌面 `pd-world.exe --smoke-screenshot` 实测绕障中段（`t=2` 位于 `(2,2)`、蓝色规划路径至 `(4,1)`、设备显示 `"已预约"`）；浏览器 WebGL2 `http://127.0.0.1:8000/?v=s2_walk` 经浏览器子代理与 `BROWSER_HOST_FACTS` 实测直行到 `t=10` 完成 1 次、不可达红色拒绝零占用、绕障于 `t=5` 入位并 `t=10` 完成（`t=12` 维持 `1` 次），`0` 报错。
  - `python scripts/research/verify-rimworld-1.7-local.py`：本地 `RimWorld 1.7.5028 rev893` 指纹校验通过（1 程序集 + 20 反编译 `.cs` + 2 官方 `Source` + 4 XML `Defs`）。
- **尚未建模与未测边界（严格停步等待下一阶段）**：
  - 本阶段仅实现 S2；尚未实现多任务待办队列（`S3`）、途中取消（`S4`）、双人竞争与 `ReservationManager`（`S5`）、无人值守自动运行（`S6`）、快照恢复（`S7`）与物理物品/耗材（`S8–S10`）。

