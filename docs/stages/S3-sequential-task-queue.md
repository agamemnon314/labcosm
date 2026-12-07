# S3：一个人接着做第二个任务（待办任务 FIFO 与同刻连续接活）

- 阶段卡：**S3（`Sequential Task Queue`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S2：走到设备操作位](S2-walk-to-station.md)
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **保持 1 名人员与 1 台容量为 1 的设备，如何让“尚未被领取的待办任务（`Pending` `TaskRecord`）”独立于人员“当前正在执行的 `Job`/`JobDriver`”存在，使待办在未选中前绝不占设备、正在执行的任务不被新入队命令覆盖，并在当前任务完成的同一 Tick 释放资源后由空闲人员按 FIFO 顺序连续接取下一项待办（且队列空后自动恢复空闲）？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：中途取消（`S4`）、双人竞争与等待队列（`S5`）、无人值守自动运行阶段（`S6`）、快照保存与重放（`S7`）、物理样品/耗材（`S8–S10`）、工作台优先级权重或完整 `WorkGiver` / `ThinkTree` 节点树。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下每一项均来自本地 `RimWorld 1.7.5028 rev893` 反编译 C# 实读，并已锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)：

1. **待办工作源与 `Pawn` 在职作业的明确分离**：
   - **设备侧持久待办队列**：`RimWorld.BillStack`（`RimWorld/BillStack.cs:29-58`）在工作台上保存 `List<Bill> bills`，由 `FirstShouldDoNow` / `AnyShouldDoNow` 按清单顺序返回第一条当下可做的 `Bill`；尚未被领成 `Job` 的 `Bill` **不占用任何 `ReservationManager` 名额**。
   - **人员侧排队缓存**：`Verse.AI.JobQueue`（`Verse.AI/JobQueue.cs:45-99`）与 `QueuedJob`（`Verse.AI/QueuedJob.cs:1-40`）将挂起/预设的后续意图与当前 `curJob` / `curDriver` 隔离。
2. **空闲时的顺序选工与触发入口**：
   - `ThinkNode_Priority.TryIssueJobPackage`（`Verse.AI/ThinkNode_Priority.cs:7-27`）按顺序尝试各子节点，前一候选返回 `NoJob` 才尝试下一候选，得到第一个有效 `ThinkResult` 即返回。
   - `ThinkNode_QueuedJob.TryIssueJobPackage`（`Verse.AI/ThinkNode_QueuedJob.cs:14-39`）在人员空闲时从队列头部取出下一个合法可启动任务。
3. **`EndCurrentJob(JobCondition.Succeeded)` 触发链与关键 `1.7.5028` 时序差异**：
   - `Pawn_JobTracker.EndCurrentJob`（`Verse.AI/Pawn_JobTracker.cs:419-473`）先统一调用 `CleanupCurrentJob(...)`（第 445 行，清理 `curDriver`/`curJob`/预约），最后在 `startNewJob == true` 时调用 `TryFindAndStartJob()`（第 472 行 -> 第 602–624 行）立即挑选下一项工作。
   - **关键观察（第 461–470 行）**：在 RimWorld 1.7 原版中，`EndCurrentJob` 在 `JobCondition.Succeeded` 后（且上一 `JobDef` 不是 `Wait_MaintainPosture` / `Goto`）会插播一个 `1` tick 的姿态衔接作业 `JobDefOf.Wait_MaintainPosture`（第 466 行），从而在连续两个工作之间耗掉 `1` 帧过渡时间；而 PD 微世界 S3 需要严格验证两项任务无间隙连续完成（`[0, 3) + [3, 8)`），因此显式省略该过渡等待节点（见 Step 4）。

---

## Step 3：Reference Experiment 评估

- **判定结论**：`BillStack.FirstShouldDoNow`（`BillStack.cs:29-42`）、`JobQueue`（`JobQueue.cs:45-99`）、`ThinkNode_Priority`（`ThinkNode_Priority.cs:7-27`）与 `Pawn_JobTracker.EndCurrentJob`（`Pawn_JobTracker.cs:445-473`）为纯线性同步路径，静态代码已 100% 厘清选工、预约时机及为什么原版会差 `1` tick，无需实机运行 `RimWorldWin.exe`。

---

## Step 4：Independent Design（S3 最小真结构与手算规格）

### A. 最小真结构（`TaskRecord` + `Pending` 队列 + 确定性 `dispatch_pending_tasks`）
1. **待办任务与在执行作业彻底分离**：
   - `World` 维护持久化任务单表 `tasks: Vec<TaskRecord>`，其中每项 `TaskRecord` 拥有全局唯一单调 `TaskId(u64)`（`UniqueIdsManager::alloc_task_id`）、目标 `station_id`、`TaskKind::ManualCheck { duration_ticks }`、`created_tick` 与状态机 `TaskStatus::{Pending, InProgress { worker_id, job_id, started_tick }, Completed { worker_id, job_id, completed_tick }}`。
   - **关键不变量**：处于 `TaskStatus::Pending` 的任务 **绝不写入** `station.occupied_by` 或 `worker.cur_job`；只有当调度函数实际为某位空闲人员启动 `Job` 时，才将 `TaskStatus` 原子转为 `InProgress` 并写入设备占用与 `cur_job`/`cur_driver`。
2. **PD 显式决策 — 同刻释放立即无缝接下一单**：
   - 省略 RimWorld 原版的 `Wait_MaintainPosture(1)` 过渡；
   - 在 `World::step_tick()` 末尾（先 `PatherTick -> DriverTick -> cleanup_current_job(now)` 清理完毕并记账之后），若设备与人员均空闲，立即调用 `dispatch_pending_tasks(now)`；
   - 按 `TaskId` 升序（FIFO）找到第一项 `TaskStatus::Pending` 且操作位可达的任务，在**同一时刻 `now`** 启动新 `Job`（`start_tick = now`, `toil_started_tick = now`）。
   - 同时保留直接命令 `Command::StartManualCheck`（供 S1/S2 无任务单回归调用，此时 `Job.task_id = None`），新增队列命令 `Command::EnqueueManualCheck { station_id, duration_ticks }` 返回 `CommandOutcome::TaskEnqueued { task_id, started_job_id }`：若当前正在忙碌，只安全追加进 `Pending` 队列，**绝不覆盖、绝不重置**当前正在执行的 `Job`。

### B. 独立手算预期时间线（禁止使用被测代码反填）

#### 用例 1：操作位就绪、两项连续人工检查（`3` ticks + `5` ticks，`s3_sequential_queue`）
- 房间 `8×6`，人员在操作位 `(4,3)`，设备占地 `(4,2)`，`t=0` 依次预装 `T1(3t)` 与 `T2(5t)`：
  - `t = 0`：`T1` 立即开工（`J1`, `[0, 3)`），`T2` 保持 `Pending`（不占设备）。
  - `t = 1..2`：`J1` 推进，设备被 `(W1, J1)` 占用，`completed_count = 0`。
  - `t = 3`：`J1` 完成（`completed_count = 1`, `T1 = Completed`）→ 同刻清理释放 → `dispatch_pending_tasks(3)` 立刻领取 `T2` 启动 `J2`（`toil_started_tick = 3`, `[3, 8)`），设备占槽更新为 `(W1, J2)`。
  - `t = 7`：`J2` 余 `1` tick（未提前完成），`completed_count = 1`。
  - `t = 8`：`J2` 完成（`completed_count = 2`, `T2 = Completed`）→ 队列空 → 人员与设备全释放空闲。
  - `t = 20`：队列仍空，不会凭空制造新任务，`completed_count` 恒为 `2`。

#### 用例 2：先步行后连续队列（人员初始在 `(1,1)` 距 `(4,1)` `3` 步，`T1=3t`, `T2=5t`）
- `t=0..3` 走完 `3` 步，`t=3..6` 做完 `T1` → `t=6` `completed_count = 1`；
- `t=6` 人员已在 `(4,1)`（`walk_ticks = 0`），立即开工 `T2` → `t=6..11` 做完 `T2` → `t=11` `completed_count = 2`。

---

## Step 5：Implement & Verify（`S3` 实测结果）

- **已实装**：[`ids.rs`](../../crates/sim-core/src/ids.rs) (`TaskId`)、[`scenario.rs`](../../crates/sim-core/src/scenario.rs) (`SCENARIO_SCHEMA_S3`、`initial_tasks`、[`s3_sequential_queue.json`](../../scenarios/s3_sequential_queue.json))、[`world.rs`](../../crates/sim-core/src/world.rs) (`TaskRecord` / `TaskStatus`、`Command::EnqueueManualCheck`、同刻清理后 `dispatch_pending_tasks`)。
- **实测通过**：`cargo test --workspace --locked` 共 `16/16` 通过（`S1` 6/6 + `S2` 5/5 + [`s3_task_queue.rs`](../../crates/sim-core/tests/s3_task_queue.rs) 5/5），`verify-rimworld-1.7-local.py` 校验通过（`25` 反编译 `.cs`、`2` 官方 `Source`、`4` XML `Defs`）。

