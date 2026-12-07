# S8：一次真实样本处理流程（取样、装载、运行、卸载与安全归位）

- 阶段卡：**S8（`Single Tracked Sample Lifecycle`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（[rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S7：保存到一半，恢复后继续](S7-save-load-replay.md)

---

## Step 1：最小问题与严格隔离边界

> **当作业真正携带一个不可复制、不可隐式消失的唯一物理样本（`SampleId`）时，如何建模 `StorageSlot -> CarriedBy -> InsideStation -> StationOutput -> CarriedBy -> StorageSlot` 的唯一物理所有权转移、多阶段多 Toil 搬运、`StationOutput` 未取走前阻塞下一任务，以及“已在设备上/在手里的样本取消后必须安全归位，绝不能凭空蒸发或复制”？**

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893`）

- `Verse/ThingOwner.cs` 与 `Verse/Pawn_CarryTracker.cs`（`TryTransferToContainer` / `TryStartCarry`）：同一物理 `Thing` 任何时刻只归属一个 `IThingHolder` 容器（槽位、Pawn 手部或设备内部容器），从源容器移除与放入目标容器在同一原子转移中完成。
- `Verse.AI/Toils_Haul.cs`：单个多步骤 `Job` 由一组 `Toil` 依次串联（`GotoThing -> StartCarryThing -> GotoCell -> PlaceHauledThingInCell`），在 `ToilCompleteMode.Instant` 与 `Delay` / `PatherArrival` 间推进。
- `RimWorld/Building_WorkTableAutonomous.cs`（`GetInspectStringLowPriority` / `innerContainer`）与 `Verse.AI/Toils_Recipe.cs`：自主设备完成加工后产出仍留在设备内/输出槽位（`output_sample`）并阻止下一轮 `Bill` 接管，直到搬运/卸载 `Toil` 真正取走后设备才空闲。

---

## Step 3 & Step 4：Independent Design

1. `material.rs` 定义 `SampleId`、`StorageSlotId` 与互斥枚举 `SampleLocation::{StorageSlot, CarriedBy, InsideStation, StationOutput}`，并在每 tick 校验每个样本恰好拥有唯一物理位置且无容器重叠冲突。
2. 一次单站样本加工拆分三个真实 Job 阶段：
   - **装载 Job**：步行至样本家槽位 → `Instant` 拾取（`CarriedBy(W1)`） → 步行至设备交互格 → `Delay(load)` 装机完成时原子放入设备（`InsideStation(S1)`）并释放人员；
   - **自主阶段**：`S1` 独立计时 `[t_start, t_start + auto)`，完成后样本进入 `StationOutput(S1)` 且任务进入 `AwaitingUnload`，此时 `S1.output_sample == Some(SMP)`，设备**继续拒绝**后续新任务直到被取走；
   - **卸载归位 Job**：人员先预约并走至 `S1` → `Delay(unload)` 完成瞬间将样本从 `StationOutput(S1)` 移入 `CarriedBy(W)` 并立即释放 `S1` 占用与输出锁 → 走回 `home_slot` → `Instant` 放回 `StorageSlot(home)` 后完成任务。
3. **安全撤回取消律**：
   - `Pending` / 拿样前：直接取消；
   - 已拿在手中 / 正在装机 / 自主运行 / 等待卸载时收到 `CancelTask`：设置 `cancel_requested` / 切入 `Cancelling`（再次取消返回 `Rejected(AlreadyCancelled)`），强制触发“卸载（若在机内/输出）并搬回 `home_slot`”的安全归位流程，绝不瞬移或销毁样本。

### 手算预期时间线（`scenarios/s8_sample_lifecycle.json`）
- `W1` 初始在 `(1,3)`（即 `SLOT1` 交互格），`S1` 交互格 `(4,3)`，距离 `3` 格，`load=2, auto=4, unload=1`：
  - `t=0`：`Instant` 拾取 `SMP1`（`CarriedBy(W1)`），开始步行 `[0,3)`；
  - `t=3`：抵达 `(4,3)`，开始装机 `[3,5)`；
  - `t=5`：`SMP1 -> InsideStation(S1)`，`W1` 释放空闲，`S1` 进入自主运行 `[5,9)`；
  - `t=9`：自主运行结束，`SMP1 -> StationOutput(S1)`，`S1` 维持 `output_sample = Some(SMP1)` 并阻塞后续任务；`W1` 就地发起卸载 `[9,10)`；
  - `t=10`：卸载完成瞬间 `SMP1 -> CarriedBy(W1)` 且 `S1` 清空并释放所有预约，`W1` 携样步行回 `(1,3)` `[10,13)`；
  - `t=13`：抵达 `SLOT1`，`SMP1 -> StorageSlot(SLOT1)`，`T1` 完成（`completed_count == 1`）。
