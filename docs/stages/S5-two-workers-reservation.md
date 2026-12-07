# S5：两个工作人员争用同一台设备（出发前预约、`ReservationManager` 与请求 FIFO 仲裁）

- 阶段卡：**S5（`Two Workers & Resource Contention`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S4：取消与统一清场](S4-cancel-and-cleanup.md)
- 关联工作流：[研究驱动的机制开发流程](../research/workflow.md)

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **当同一间 8×6 房间内出现第 2 名工作人员（`W1` 与 `W2`）共同竞争唯一 1 台容量为 1 的设备时：如何在人员出发移动前即通过 `ReservationManager` 完成独占预约（避免两人同时走去设备才现场打架）、如何严格区分“管理意图（等待申请 `WaitRequest`）”与“物理设备所有权（`StationReservation`）”、以及在设备释放时如何保证已排队的等待请求优先于刚释放者后来新提交的插队请求？**

### 严格非目标（本阶段故意不研究、不实现）
- 不研究也不实现：双人站位碰撞避免、多人多设备全局最优 APS、无人值守设备自检（`S6`）、快照保存（`S7`）、物理样品/耗材预约（`S8–S9`）。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下均已实读本地 `RimWorld 1.7.5028 rev893` 反编译 C# 并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)：

1. **派活扫描先问能否预约（防止多人跑过去白抢）**：
   - `RimWorld.JobGiver_Work.TryIssueJobPackage`（`RimWorld/JobGiver_Work.cs:49-160`）循环扫描 `WorkGiversInOrderNormal`；
   - `RimWorld.WorkGiver_DoBill.JobOnThing`（`RimWorld/WorkGiver_DoBill.cs:139-148`）在构造任何 `Job` 之前**第一关就调用 `pawn.CanReserve(thing, ...)` 与 `pawn.CanReserveSittableOrSpot(thing.InteractionCell, thing)`**——若工作台或操作位已被他人预约，直接返回 `null` 跳过该候选，人员**绝不出发白跑一趟**。
2. **集中式 `ReservationManager` 契约**：
   - `Verse.AI.ReservationManager`（`Verse.AI/ReservationManager.cs:10-448`）以地图为宿主保存所有有效预约条目 `(claimant, job, target, maxPawns, stackCount, layer)`；
   - `CanReserve`（第 157–236 行）：在非强迫模式下校验同一目标已占用人数 `< maxPawns` 且存在兼容层；
   - `Reserve`（第 300–373 行）：原子写入预约记录并触发事件；
   - `ReleaseClaimedBy(Pawn claimant, Job job)`（第 424–433 行）：按 `(claimant, job)` 精确清理。
3. **启动前预占（`TryMakePreToilReservations`）与统一清场释放**：
   - `Pawn_JobTracker.StartJob`（`Verse.AI/Pawn_JobTracker.cs:336-381`）在进入任何 `Goto` 步行 Toil 前同步调用 `curDriver.TryMakePreToilReservations`；失败则立刻回滚取消，**零半吊子占槽**；
   - `Pawn_JobTracker.CleanupCurrentJob`（`Pawn_JobTracker.cs:490-493`）调用 `pawn.ClearReservationsForJob(curJob)`（`Verse/Pawn.cs:2827-2838`）→ `reservationManager.ReleaseClaimedBy(this, job)`，并配 `VerifyReservations`（`Pawn.cs:2840-2855`）做防漏检核。

---

## Step 3：Reference Experiment 评估

- **判定结论**：`ReservationManager`、`WorkGiver_DoBill.JobOnThing`、`StartJob.TryMakePreToilReservations` 与 `ClearReservationsForJob` 均为确定性单线程数据结构操作；其中“多人排队请求由谁在下次空闲时先接手”属于 PD S5 明确设定的公平等待仲裁规则（而非 RimWorld 每 30 tick 轮询所有空闲 Pawn 的乱序 `JobGiver_Work`），无需实机 `RimWorldWin.exe` 实验。

---

## Step 4：Independent Design（S5 最小真结构与手算规格）

### A. 最小真结构
1. **集中式 [`ReservationManager`](../../crates/sim-core/src/reservation.rs)**：
   - 记录 `StationReservation { station_id, claimant: WorkerId, job_id, task_id, reserved_tick }`，对外提供 `is_reserved`、`can_reserve`、`reserve`、`release_claimed_by`、`reserved_by`；
   - `StationView.occupied_by` 完全从 `reservations.reserved_by(station.id)` 派生（唯一权威事实来源）。
2. **双层 FIFO 分离（任务 FIFO vs 请求 `RequestId` FIFO）**：
   - 新增 `RequestId(u64)` 与等待队列 `wait_queue: Vec<WaitRequest>`（每位人员最多同时保留 1 条有效等待请求；等待请求 **不等于** 物理设备占用）。
   - **公平仲裁顺序 `arbitrate_work(now)`**：
     1. 若设备当前无有效 `StationReservation`，**优先按 `RequestId` 升序** 审查既有 `wait_queue`（`grant_station_requests`）：重新核对人员仍空闲、对应 `TaskRecord` 仍为 `Pending` 且操作位仍可达；一旦授出，原子完成 `reservations.reserve(...)` + 启动 `PawnPather`/`JobDriver` + 清除同任务其余重复竞争申请；
     2. 再让其余没有活跃工作且没有挂起 `WaitRequest` 的空闲人员按 `WorkerId` 升序扫描待办任务队列，为各自提交 `WaitRequest`；若设备依然空闲则立即授予；
     3. 因为既有的 `WaitRequest` 在阶段 ① 优先于新产生的 `WaitRequest`，刚结束任务的 `W1` 绝对不能插队抢走早已在等的 `W2` 的位置！
   - 新增命令 `EnqueueAssignedManualCheck`（可指定执行者或开放竞争、及 `auto_dispatch: bool` 用于测试双人同时显式争抢同一 `TaskId`）、`RequestTask { worker_id, task_id }` 与 `CancelWaitRequest { request_id }`。

### B. 独立手算预期时间线
1. **双人同在操作位竞争（`[0,4)` + `[4,8)`，无插队）**：
   - `W1` 与 `W2` 均在 `(4,3)`：`T1(4t, W1)` `[0,4)`、`T2(4t, W2)`（`W2` 在 `t=0` 进入 `wait_queue`）。
   - `t=2` 追加 `T3(4t, W1)` → `t=4` `T1` 结束释放时，`W2` 已等待的 `R2` 优先成交 `T2` 占 `[4,8)`，完成后 `W1` 再做 `T3` 占 `[8,12)`，全程零重叠占用。
2. **同时竞争同一开放 `TaskId`**：
   - 开放 `T1(4t)`（`auto_dispatch = false`），`t=0` `W1` 与 `W2` 先后显式提交 `RequestTask(W1, T1)` 与 `RequestTask(W2, T1)` → 只有先到者 `W1` 成交 `J1` `[0,4)`，`W2` 请求失效/不成交且不泄漏占用。
3. **出发前预约（不白跑）**：
   - `W1` 在 `(1,1)`（3 步走 + 4 tick 检查 = `[0,7)`），`W2` 在 `(3,1)`（1 步）：`t=0` `W1` 预约并出发，期间 `W2` **原地待命不走进操作位**（`pos == (3,1)`）；`t=7` `W1` 完工释放，`t=7..8` `W2` 走 1 步进 `(4,1)`，`t=8..12` 完成检查于 `t=12`。

---

## Step 5：Implement & Verify（`S5` 实测结果）

- **已实装**：[`ids.rs`](../../crates/sim-core/src/ids.rs) (`RequestId`)、[`reservation.rs`](../../crates/sim-core/src/reservation.rs) (`ReservationManager` / `StationReservation`)、[`scenario.rs`](../../crates/sim-core/src/scenario.rs) (`SCENARIO_SCHEMA_S5`、`extra_workers`、[`s5_two_workers_contention.json`](../../scenarios/s5_two_workers_contention.json)、[`s5_two_workers_walk_contention.json`](../../scenarios/s5_two_workers_walk_contention.json))、[`world.rs`](../../crates/sim-core/src/world.rs) (双人推进、`wait_queue` 与先请求 FIFO 后刷单的公平两段式仲裁)。
- **实测通过**：`cargo test --workspace --locked` 共 `26/26` 通过（`S1` 6/6 + `S2` 5/5 + `S3` 5/5 + `S4` 5/5 + [`s5_two_workers_reservation.rs`](../../crates/sim-core/tests/s5_two_workers_reservation.rs) 5/5），`verify-rimworld-1.7-local.py` 校验通过（`28` 反编译 `.cs`、`2` 官方 `Source`、`4` XML `Defs`）。

