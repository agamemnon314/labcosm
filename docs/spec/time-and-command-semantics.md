# 时间、命令、事件队列与重放语义规范（M0 冻结版）

当前实现采用引擎语义 `0.3.0`、快照 `pd-world-snapshot-v2`。本文保留基础事件/命令约定；人员运行结构与兼容变更见 [ADR-0004](../adr/0004-pawn-runtime-foundation.md)。旧语义日志必须由对应旧引擎执行，不应只修改版本字段复用。

本文档冻结 `sim-core` 必须严格遵守的时间推进、全序事件、外部命令边界、故障失效及快照恢复契约。

## 1. 模拟时间 (`SimTime`)

- 类型：`SimTime(u64)`，单位为**整数模拟毫秒**。
- 允许范围：`0 <= ms <= 9_007_199_254_740_991`（JavaScript `Number.MAX_SAFE_INTEGER`，$2^{53} - 1$）。
- 任何超过安全上界的输入（场景、命令、WASM 参数、快照）必须拒绝并返回显式错误，禁止静默截断。

## 2. 事件队列与全序

每条世界内部事件具有排序键：

```text
(sim_time_ms: u64, phase: u8, event_sequence: u64)
```

- `phase = 0`（`WorldChange`）：
  - `WorkerStepArrived { worker_id, assignment_id, path_index }`
  - `OperationCompleted { operation_id, generation }`
  - `StationAutoRepaired { station_id, repair_generation }`
- `phase = 1`（`Dispatch`）：
  - `DispatchWakeup`：合并后的派工唤醒。在同一 `sim_time_ms` 内最多调度一条挂起 `DispatchWakeup`（由 `pending_dispatch_at: Option<SimTime>` 追踪）。
- `event_sequence`：全局单调递增 `u64`（初始为 `1`），随快照持久化。

### 零时长与同步动作链守卫
- 实际行走每格耗时（`walk_ms_per_tile`）、人工上机（`manual_ms`）、自动运行（`auto_ms`）和清洁（`clean_ms`）必须严格 `> 0`。
- 零距离移动、取料、取样、启动作业、完成交接等即时步骤在同一时刻同步循环推进；设置上限 `MAX_SYNC_CHAIN_STEPS = 10_000`。若超过上限，立即中止并返回带任务/动作/资源诊断的错误，禁止无限零时刻循环。

## 3. `after_settle` 外部命令与推进契约

1. **`World::new(scenario)`**：完成 `t = 0` 场景校验、初始收样、初始状态进入与 `t = 0` 派工直到稳定，返回稳定的 `t = 0` 世界。
2. **`world.advance_to(target_ms)`**：
   - 若 `target_ms < world.now()` 返回 `SimError::TimeWentBackwards`。
   - 弹出并执行所有 `event.time_ms <= target_ms` 的有效/过期事件（含同一时刻被触发的 `phase 1` 派工），直到队列中不存在 `<= target_ms` 的事件，最后将 `world.now` 设为 `target_ms`。
3. **`world.advance_next_event()`**：
   - 跳过不会产生任何状态变化的过期事件（例如 `OperationCompleted` 的 `generation` 已失效，或 `StationAutoRepaired` 的 `repair_generation` 已失效），找到下一个真正有效事件的时间点 `t_next`；
   - 若不存在有效未来事件，返回 `Ok(None)`（且不改写当前 `world.now`）；
   - 否则调用 `advance_to(t_next)`，确保该时刻全部同刻连锁（包括 `phase 1` 派工）均已结算至稳定后返回 `Ok(Some(report))`。
4. **`world.apply_command_now(cmd)`**：
   - 仅作用于当前已经稳定的 `world.now()`；
   - 立即执行命令并记录命令日志（含 `accepted` / `rejected` 与 `reason_code`）；
   - 若命令引发状态变更并请求派工，在同一 `world.now()` 立即结算到稳定（`DispatchWakeup` 同步结算）后返回 `CommandOutcome`。
   - 命令**不会撤销**同刻此前已经完成的工序、已经领取的 Assignment 或已提交的预约（例如停用人员/设备仅停止接新单，已承诺工作安全收尾）。
5. **`world.view()`**：
   - `&self` 只读，绝对不修改世界状态、事件队列、序号或随机流。

## 4. 命令日志与重放契约

命令日志记录结构：
```json
{
  "schema_version": "pd-world-command-log-v1",
  "engine_semantics_version": "0.3.0",
  "origin": { "kind": "scenario", "scenario_hash": "..." },
  "records": [
    {
      "command_sequence": 1,
      "sim_time_ms": 120000,
      "boundary": "after_settle",
      "command": { ... },
      "accepted": true,
      "reason_code": "OK"
    }
  ]
}
```

重放严格按 `(sim_time_ms, command_sequence)` 升序逐条执行：
1. 校验引擎语义版本与日志格式，再校验起点匹配（`scenario_hash` 或 `origin_snapshot_hash` + `origin_time_ms` + `start_command_seq`）且 `sim_time_ms >= world.now()`；
2. `world.advance_to(rec.sim_time_ms)`；
3. `let outcome = world.apply_command_now(rec.command)`；
4. 核对 `outcome.accepted == rec.accepted` 与 `outcome.reason_code == rec.reason_code`，不一致则返回 `ReplayError`；
5. 全部命令处理完毕后，若有指定 `--until-ms`，再执行 `world.advance_to(until_ms)`。

## 5. 故障与 `OperationId + generation` 失效契约

- 当设备发生 `InjectFault` 时：
  - 若存在 `ManualLoading` 或 `AutoRunning` 的在制 `Operation`，核算已消耗工作时长 `elapsed = now - op.segment_started_at_ms`，更新 `op.remaining_ms = op.remaining_ms.saturating_sub(elapsed)`（保证不会出现负剩余），置 `op.paused_by_fault = true`，并执行 `op.generation += 1`；
  - 队列中旧 `(op.id, old_gen)` 的 `OperationCompleted` 保留在堆中但在弹出时因 `generation != op.generation` 被安全忽略；
  - 若带有 `auto_repair_after_ms: Some(d)`（`d > 0`），递增 `station.repair_generation` 并调度 `StationAutoRepaired` 于 `now + d`。
- 当执行 `RepairStation` 或有效 `StationAutoRepaired` 到达时：
  - 清除 `station.fault`，递增 `station.repair_generation`（使人工提前修复也能使残留自动修复事件失效）；
  - 若该工位存在 `paused_by_fault == true` 的 `Operation`，将其恢复：`paused_by_fault = false`，`op.generation += 1`，`op.segment_started_at_ms = now`，调度新的 `OperationCompleted { operation_id: op.id, generation: op.generation }` 于 `now + op.remaining_ms`；
  - 若当时已有人员携样在该设备入口等待上机（`WaitStationRepairForSetup`），唤醒派工/推进使该人员立刻开始人工装样。
