# S9：有限试剂与耗材台账（核销、缺料阻塞、补料解除与守恒）

- 阶段卡：**S9（`Limited Reagent & Consumables Ledger`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（[rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S8：一次真实样本处理流程](S8-physical-sample-lifecycle.md)

---

## Step 1：最小问题与严格隔离边界

> **当处理样本需要消耗不可再生的有限试剂（`ReagentLedger`）时，如何保证多人并发预约绝不超卖（`reservable == in_stock - reserved_in_stock`）、缺料时仅允许阻塞不泄露任何预约、未装机取消全额退库而一旦装机投入则永久核销不可退回，并在每个 tick 满足全局守恒公式 `total_received == in_stock + carried_unconsumed + total_consumed`？**

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893`）

- `RimWorld/WorkGiver_DoBill.cs`（`TryFindBestBillIngredients` / `TryFindBestFixedIngredients`）：接活阶段只对当前未超额预约的有效库存（可用栈减已有 `Reservation`）进行预占；若库存不足则返回空并保留工单待满足，不会半途预约设备。
- `Verse.AI/Toils_Recipe.cs`（`ConsumeIngredients`）：材料仅在真正投入配方开始制造那一刻才调用消耗（`ConsumeIngredients`）扣除；在此之前若 `Job` 被打断/取消，手中或储备的材料退回地面/库存而非销毁。

---

## Step 3 & Step 4：Independent Design

1. `ReagentLedger` 维护五个核心整数账户：`in_stock`、`reserved_in_stock`、`carried_unconsumed`、`total_consumed`、`total_received`；任何时刻强制校验 `in_stock >= reserved_in_stock` 与 `total_received == in_stock + carried_unconsumed + total_consumed`。
2. 派发任何带 `reagent_cost > 0` 的任务前，`can_claim_sample_task` 联合检查设备、样本与 `reservable >= reagent_cost`；若任一不满足，**零预约副作用**并在 `task_blocks` 记录 `TaskBlockReason::MissingReagent { required, reservable }`。
3. 多步骤：接活时递增 `reserved_in_stock` → 走到试剂柜旁 `PickupReagent` 将库存转入 `carried_unconsumed`（减 `in_stock` 与 `reserved_in_stock`） → 到设备前 `LoadSampleAndStart` 时 `carried_unconsumed -= cost; total_consumed += cost`。
4. 取消区分：装机前取消（包括正在拿着试剂行走）退回 `in_stock`（`ReturnReagent`）；装机后取消样本安全归位，但已投入的试剂**不退款**（留在 `total_consumed` 中）。
5. 外部命令 `Command::RestockReagent { amount }` 增加 `in_stock` 与 `total_received` 并立即调用 `arbitrate_work` 唤醒等待中的缺料任务。

### 手算预期时间线（`scenarios/s9_reagent_consumables.json`）
- 初始 `initial_stock = 2`，共有 `T1..T3`（每单 `reagent_cost = 1`）：
  - `t=0` 时 `T1`、`T2` 与 `T3` 均存在，但仅 `S1` 处于可用；`T1` 立即占用 1 份试剂推进并在随后耗尽第 1 份（`total_consumed=1`），`T2` 拿到第 2 份并在自主完成后达到 `total_consumed == 2, in_stock == 0`；
  - `T3` 保持 `Pending`，`task_blocks` 明确记录 `MissingReagent { required: 1, reservable: 0 }`；
  - 注入 `Command::RestockReagent { amount: 1 }` 后 `total_received` 变为 `3`，`T3` 立即解除阻塞并完成（最终 `total_consumed == 3, in_stock == 0, completed_count == 3`）。
