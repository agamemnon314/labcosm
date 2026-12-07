# S10：两个设备串成一个最小流程（转移接力与下游背压阻塞）

- 阶段卡：**S10（`Two-Station Linear Pipeline & Backpressure`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（[rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S9：有限试剂与耗材台账](S9-reagent-consumables.md)

---

## Step 1：最小问题与严格隔离边界

> **当单台设备扩展为线性两步流水线（`A -> B`：`前处理离心台 A` 完成后经由物理搬运接力进入 `质谱终检仪 B`）时，如果 `B` 恰好正被其它任务占用，为什么已完成却停留在 `A` 输出位上的样本不能“原地瞬移到 `B`”也不能丢进空气缓冲，而必须反过来阻塞 `A` 接收新任务（`Backpressure`），并在 `B` 释放后如何完成跨设备级联唤醒？**

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893`）

- `RimWorld/Building_WorkTableAutonomous.cs` + `Verse.AI/WorkGiver` 预约体系：`WorkTableAutonomous` 在产出被搬离设备之前始终保持产出占据状态；下游工位必须先对目标设备与输入材料双方成功 `Reserve` 后，才会生成从 `Station A` 输出位直接搬往 `Station B` 的搬运+装机 `Job`。
- 不存在跨设备的无形无限缓冲槽：上游的“物理输出槽位占位”与下游的“设备占用阻塞”共同构成真实离散物理工厂/实验室的天然背压（`Backpressure`）。

---

## Step 3 & Step 4：Independent Design

1. `World` 的单设备字段全面泛化为 `stations: Vec<StationState>`（同时保留 `WorldView.station` 作为主站只读别名以兼顾 S1–S7），`ReservationTable` 按 `StationId` 独立管理预约与等待队列。
2. `TaskKind::SampleProcess` 携带可选 `followup: Option<FollowupStep>`：当 `Station A` 自主运行完成时，若存在 `followup` 且未请求取消，不将 `Sample` 送回仓储槽位，而是让 `SMP` 留在 `StationOutput(S1)`，直接创建子任务 `T_B`（`source_station: Some(S1)`, `parent_task_id: Some(T_A.id)`，`target: S2`）并在全流程完成后归位样本。
3. **背压与级联解除**：
   - 若 `S2` 空闲，空闲研究员从 `S1` 的输出位（`A.interaction_pos`）经 `unload_ticks` 取走 `SMP` 并释放 `S1` → 立即步行至 `S2` 装载运行；
   - 若 `S2` 正忙，`T_B` 在 `task_blocks` 中呈现 `DownstreamStationBusy { station_id: S2 }`；由于 `S1.output_sample == Some(SMP1)` 仍未清空，`S1` 上排队的新样本任务在 `task_blocks` 中呈现 `StationOutputBlocked { station_id: S1, blocking_sample: SMP1 }`，形成完整可见的阻塞因果链；
   - 一旦 `S2` 完成当前任务并释放预约，`arbitrate_work` 自动为 `T_B` 分配 `S2` 并触发跨站卸载取样，`S1` 清空输出位后同 tick 立即释放并激活下一个等待 `S1` 的样本任务。

### 手算预期时间线（`scenarios/s10_downstream_backpressure.json`）
- `T1`（`SMP1`：`S1` `1+2` → `S2` `1+3+1`）、`T2`（`W2` 在 `S2` 执行 `1+10` 占机自检 `[0, 11)`）、`T3`（`SMP2`：`S1` `1+2` → `S2`）：
  - `t=0`：`W1` 从 `(1,3)` 走 `4` 格到 `(4,2)`（`[0,4)`），装机 `[4,5)`，`S1` 自主运行 `[5,7)`；同时 `W2` 在 `(6,2)` 启动 `S2` 自检 `[0,1) + [1,11)`；
  - `t=7`：`SMP1` 进入 `StationOutput(S1)`，子任务 `T4`（`SMP1@S2`）生成并被 `DownstreamStationBusy(S2)` 阻塞，同时 `T3`（`SMP2@S1`）被 `StationOutputBlocked(S1, SMP1)` 阻塞！`t=7..11` 期间 `SMP1` 静止在 `StationOutput(S1)`、`SMP2` 静止在 `StorageSlot(SLOT2)`、`S1` 不得启动 `T3`；
  - `t=11`：`S2` 完成 `T2` 并释放 → `T4` 立即抢占 `S2`、`W2` 走往 `S1` 取 `SMP1` → 取走瞬间 `S1` 解除阻塞，`T3` 随即由 `W1` 接单取 `SMP2` 上机 `S1`！
