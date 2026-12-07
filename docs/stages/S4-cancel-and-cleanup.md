# S4：在途中或工作中取消（靶向终结、统一清场与防误伤旧身份）

- 阶段卡：**S4（`Cancel and Cleanup`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S3：单人 FIFO 连续接活](S3-sequential-task-queue.md)
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **在没有物理样品/耗材副作用的前提下，如何让外界按具体任务或作业身份（`TaskId` / `JobId`）取消待办、步行途中或人工检查中的任务：经由与正常完成完全同一条统一终结清场路径立即停止移动、清空在制驱动、释放所属设备占用；并严格免疫“旧任务过期取消误伤同一设备上的新任务”以及“旧任务在原预期时刻复活完成”？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：双人竞争与等待请求撤销（`S5`）、无人值守自动阶段不可取消边界（`S6`）、中断存档恢复（`S7`）、物理样品/耗材回退清场（`S8–S9`）。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下均已实读本地 `RimWorld 1.7.5028 rev893` 反编译 C# 并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)：

1. **非成功结束原因（`Verse.AI.JobCondition`）**：
   - `Verse.AI/JobCondition.cs:5-17` 明确将 `InterruptForced = 0x10`（强制取消/打断）、`Incompletable = 4`、`QueuedNoLongerValid = 0x20` 等与 `Succeeded = 2` 统一收口到 `JobCondition`。
2. **按身份精确终结当前或排队中作业（`EndCurrentOrQueuedJob`）**：
   - `Verse.AI/Pawn_JobTracker.cs:389-400` 接收具体 `Job` 引用：
     - 若在队列中：`jobQueue.Extract(job)?.Cleanup(pawn, canReturnToPool)` 仅抽走并清理那一条队列项，不动当前在职 `curJob`；
     - 仅当 **`if (curJob == job)`**（第 396 行身份严格匹配！）才调用 `EndCurrentJob(condition, ...)`；若该 `job` 早已终结（例如已被替成新 `Job`），`EndCurrentOrQueuedJob` 绝对不会误杀当前正在跑的新任务。
3. **统一清理路径（`CleanupCurrentJob`）**：
   - `Pawn_JobTracker.cs:475-522` 对成功完成与强行取消**走同一函数**：
     - 首行守卫 `if (curJob == null) return;`；
     - 集中调用 `pawn.ClearReservationsForJob(curJob);`（只释放归属于该 `Job` 的占用）；
     - 置 `curDriver.ended = true;`、跑 `curDriver.Cleanup(condition);`、`ClearDriver();`、`curJob = null;`。

---

## Step 3：Reference Experiment 评估

- **判定结论**：`JobCondition`、`EndCurrentOrQueuedJob`（`curJob == job` 身份比对）与 `CleanupCurrentJob` 均为确定性同步函数调用，无延迟队列黑盒，无需启动原版 `RimWorldWin.exe` 探针。

---

## Step 4：Independent Design（S4 最小真结构与手算反例）

### A. 最小真结构
1. **增加 `JobCondition::InterruptForced` 与 `TaskStatus::Cancelled { cancelled_tick }`**。
2. **新增两条靶向取消命令**：
   - `Command::CancelTask { task_id: TaskId }`（取消对应 `Pending` 待办或正在运行中的 `TaskRecord`）；
   - `Command::CancelJob { job_id: JobId }`（直接按活跃 `JobId` 取消——兼容 S1/S2 无 `TaskId` 启动的作业，并天然具备“旧 `JobId` 不能取消新 `JobId`”的身份防护）。
3. **唯一终结与身份比对不变量**：
   - 取消活跃作业时必须经过与正常完成相同的 `cleanup_current_job(JobCondition::InterruptForced, now)`：停止 `PawnPather`、置 `driver.ended = true` 并清空 `cur_driver / cur_job`、**仅当 `station.occupied_by.job_id == job.id` 时才释放设备占用**、记入 `CancellationRecord`（绝不记入 `CompletionRecord`）、同步尝试 `dispatch_pending_tasks(now)` 让排队下一单接上。
   - 若被取消的 `TaskId` 状态已为 `Completed` 或 `Cancelled`，或被取消的 `JobId` 并非任何工人当前持有的活跃 `cur_job`，明确返回 `Rejected(TaskAlreadyCompleted / TaskAlreadyCancelled / JobNotActive)`，**零副作用、不释放新任务设备、不抹除已完成记录**。

### B. 必过手算反例时间线（`s4_cancel_and_replace`）
- 房间 `8×6`，人员在 `(1,1)`（或操作位），`station(1)` 检查时长 `5` ticks：
  - **反例 1（防旧任务复活 & 防过期取消误伤新任务）**：
    - 设人员在操作位 `(4,1)`：
    - `t = 0`：启动 `T1/J1`（预计 `t = 5` 完成）。
    - `t = 2`：发送 `CancelTask(T1)` → 立即清理释放设备、`T1 = Cancelled`、`cancelled_count = 1`。
    - `t = 2`（同刻随后）：派发/下发新 5-tick 任务 `T2/J2`（预计 **`t = 7`** 完成）。
    - `t = 3`：再次发送过期取消 `CancelTask(T1)`（以及 `CancelJob(J1)`）→ 全部被明确拒绝（`TaskAlreadyCancelled` / `JobNotActive`），`T2/J2` 与设备占用丝毫不受影响！
    - `t = 5`（原旧任务计划结束时刻）：**旧任务绝不复活**，`completed_count` 仍为 **`0`**，`J2` 仍在运行。
    - `t = 7`：`T2/J2` 唯一完成 1 次（`completed_count == 1`, `cancelled_count == 1`）。
  - **反例 2（步行途中 `t=2` 取消）**：
    - `(1,1) -> (4,1)` 在 `t=1:(2,1)`、`t=2:(3,1)` 停步并立即取消：`worker.pos == (3,1)` 停止移动（`t=3..10` 不再前进到 `(4,1)`）、`station.occupied_by == None`、`completed_count == 0`。

---

## Step 5：Implement & Verify（`S4` 实测结果）

- **已实装**：[`job.rs`](../../crates/sim-core/src/job.rs) (`JobCondition::InterruptForced`)、[`scenario.rs`](../../crates/sim-core/src/scenario.rs) (`SCENARIO_SCHEMA_S4`、[`s4_cancel_and_replace.json`](../../scenarios/s4_cancel_and_replace.json))、[`world.rs`](../../crates/sim-core/src/world.rs) (`CancelTask` / `CancelJob`、`TaskStatus::Cancelled`、`CancellationRecord`、统一 `cleanup_current_job` 身份校验放行/拒绝)。
- **实测通过**：`cargo test --workspace --locked` 共 `21/21` 通过（`S1` 6/6 + `S2` 5/5 + `S3` 5/5 + [`s4_cancel_job.rs`](../../crates/sim-core/tests/s4_cancel_job.rs) 5/5），原生 Clippy 0 警告，`verify-rimworld-1.7-local.py` 校验通过。

