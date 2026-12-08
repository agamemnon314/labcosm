# Stage S12 — 多人协同作业（`worker_count > 1`）与确定性班次日历

## 1. Minimal Stage Question（最小单步问题）

在既有的四层单向依赖、物理/物料守恒与 `18×4` Golden 行为轨迹零回退的前提下，解决两个正交的新问题：

1. **多人协同作业（`PersonnelSpec.worker_count > 1`）**：如何在禁止部分占用死锁的前提下，让 $k$ 名合格且在岗的工人原子成组认领同一原子任务（全取全弃 `all-or-nothing` 班组认领）、共享最多 $k$ 个工位预约名额（`max_claimants = k`）、在到达工位后经过无序对称的到达屏障（arrival barrier）同步推进剩余工时并在相同 Tick 原子完工、且在取消或 `SafeReturn` 时立刻释放协作者与工位？
2. **确定性循环班次日历（`ShiftSchedule`）**：如何用纯整数周期取余窗口 `[start_tick, end_tick)` 决定工人是否处于在岗执勤时段，对休班工人的新派工与 `WaitQueue` 认领进行门禁（并上报精确 `TaskBlockReason::WorkerOffShift { next_on_duty_tick }`），在换班交接点按 `InterruptPolicy::PreemptResume` 无损挂起续做、按 `NonPreemptive` 安全收尾、保留 Layer-0 安全归位清理（`0‰`）、并在下一班次上线边界自动唤醒等待任务？

---

## 2. Reference Research（`RimWorld 1.7.5028 rev893` 锁定证据）

> 全仓共锁定 `32` 条方法级行为证据并由 [`verify-rimworld-1.7-local.py`](../../scripts/research/verify-rimworld-1.7-local.py) 校验证真；以下为 `S12` 新增锁定记录：

1. **多占有者工位预约 — [`Verse.AI/ReservationManager.cs`](../../research/rimworld-1.7.5028.lock.json)**（`SHA-256: 61fddca3dabcd050a8265c537f42195d9d01f511e2afb3e8d5a925adaa757750`）：
   - `Verse.AI.ReservationManager.CanReserve`（L157–L236）：支持 `maxPawns > 1` 共享同一目标的预约槽位计数校验（仅当已有非兼容/超额预约时拒绝）。对应 PD World 中的 [`StationReservation`](../../crates/sim-core/src/reservation/mod.rs) `max_claimants` 与 `ReservationManager::reserve_multi` / `can_reserve_for_task`。
2. **周期班次时间表查询 — [`RimWorld/Pawn_TimetableTracker.cs`](../../research/rimworld-1.7.5028.lock.json)**（`SHA-256: 6e19a5eb712626b6660180f54b7b2b41752d0307af8c55a0c396f14bd1b1c987`）：
   - `RimWorld.Pawn_TimetableTracker.GetAssignment`（L12–L55）：通过确定性周期索引（`times[GenLocalDate.HourOfDay(pawn)]`）查询当前时段分配。对应 PD World 中的 [`ShiftSchedule`](../../crates/sim-core/src/worker.rs) 纯整数 `now.0 % cycle_ticks` 查询。
3. **派工受时段门禁约束 — [`RimWorld/JobGiver_Work.cs`](../../research/rimworld-1.7.5028.lock.json)**（`SHA-256: 023df11f3406889374c344f52845686ff1878182a677965bf8424f14fda799f1`）与 [`TimeAssignments.xml`](../../research/rimworld-1.7.5028.lock.json)（`SHA-256: 6a71e2ea22bd716f57c282936966ef8ac2add222652b1cc5e46ec650c0d9202b`）：
   - `RimWorld.JobGiver_Work.GetPriority`（L19–L47）结合 `TimeAssignmentDef`（`Work` / `Sleep`）：休班时段不主动发起新工作派单。

---

## 3. Independent Design & Architecture Impact

### 3.1 与 RimWorld 的显式领域差异

1. **全取全弃中央班组认领（反死锁）**：PD World 不做串行逐人抢位（避免 A 占用工位等待永远凑不齐的 B），而在 [`world/assign/coop.rs`](../../crates/sim-core/src/world/assign/coop.rs) 的 `pick_coop_gang_for_target` 原子选出 `lead + (k - 1) co_workers`；凑不齐 $k$ 名合格且在岗（或可协同抢占）工人时零副作用跳过，让单人低优先级任务照常推进。
2. **无持久化状态的到达屏障（Arrival Barrier）**：[`world/coop_shift.rs`](../../crates/sim-core/src/world/coop_shift.rs) 中的 `compute_frozen_coop_jobs(now)` 仅从持久化的 `TaskGraph` 与 `WorkerState.cur_driver`（判断所有参与者 `toil_started_tick < now` 且处于 `ToilCompleteMode::Delay`）推导冻结集合，因此 `SNAPSHOT_SCHEMA_V3` 读档后屏障同步天然零漂移。
3. **纯整数班次模型与交接策略**：用 `ShiftSchedule { cycle_ticks, on_duty: Vec<ShiftWindow> }`（`None` 默认全天候在岗以保持既有 18 场景摘要逐位不变）替代太阳时浮点小时；换班点由 `suspend_off_shift_preemptible_tasks` 对 `PreemptResume` 任务保存工时并移交下一班次，而 `NonPreemptive` 与 `Cancelling`/`SafeReturn` 安全收尾。
4. **首版显式范围边界**：`worker_count > 1` 在静态/动态校验中明确限定于 `SampleFlowSpec::None` 且不针对多成员 `p-batch`/`s-batch` 工艺阶段（允许常规装配、投料、`Unbound` 与 `ManualCheck`），防止多人协同与托盘样品单一所有权语义混杂。

### 3.2 Architecture Impact Table

| 模块 | 变更内容 | 行数 / 规则检查 |
| --- | --- | --- |
| `worker.rs` | 新增 `ShiftWindow`、`ShiftSchedule`（`is_on_duty` / `next_on_duty_tick`）与 `WorkerState.shift` | `≤ 140` 行，纯领域逻辑（`R3`） |
| `reservation/mod.rs` | `StationReservation.max_claimants`、`reserve_multi`、`can_reserve_for_task`、`reservations_on` | `≤ 260` 行，双向校验通过 |
| `task/{mod,graph,ready}.rs` | `TaskStatus::{InProgress, HoldingForEndGate}.co_workers`、`mark_*_coop`；整理图构建辅助至 `ready.rs` | 每文件 `≤ 600` 行（`R1`） |
| `world/{coop_shift,assign/coop,jobs/coop}.rs` | 到齐屏障、全取全弃协同派工、协同取消/`SafeReturn`、换班挂起与次班唤醒 | 每文件 `≤ 520`、每函数 `≤ 100` |
| `world/{command,enqueue,mind_exec,view}.rs` & `invariants/` | `RejectReason::WorkerOffShift`、`TaskBlockReason::WorkerOffShift`、`WorldView`/`WorkerView` 投影、禁止拆散协同班组抢占、多预约 `JobLease` 双向守恒 | `check-architecture --enforce` `0` 违规 |
| `scenario/presets_s12.rs` & `scenarios/s12_coop_shift_lab.json` | S12 协同装配与白夜班交接实验室剧本 | 与 `ScenarioDef` 反序列化完全一致 |
| `sim-wasm` & `sim-app/src/hud/*` | `default_s12()`、`ScenarioPreset::S12CoopShift`、`"多人协同"` / `"休班"` HUD 标识与 `"s12"` Smoke 预设 | 严格只读 `WorldView`（`R4`） |

---

## 4. Hand-Calculated Timelines & Counterexamples（`tests/s12_coop_and_shifts.rs` · `tests/s12_shifts_and_flagship.rs`）

- **`s12_01_coop_arrival_barrier_and_simultaneous_completion`**：`W1` 原地 `(1,2)`（0 步）与 `W2` 在 `(4,2)`（3 步）协同执行 `work_ticks = 4`：
  - `t=0` 原子双占 `ST1`（`reservations.len() == 2`）；`t=1..=3` `W1` 冻结在到达屏障（`ticks_remaining == 4`）等待 `W2` 到达；`t=4..=7` 同步扣减并于 `t=7` 同时释放；
  - 精确成本：`fixed(100) + facility(7×10=70) + labor(7×2×5=70) = 240`；镜像互换 `W1`/`W2` 初始坐标，终点与总成本完全一致。
- **`s12_02_coop_all_or_nothing_gang_claim_no_deadlock_and_busy_w1_bypass`**：高优 2 人任务在 `W2` 忙于 `NonPreemptive` 任务时绝不半占用 `W1`/`ST1`，使单人任务无死锁执行，待两人同闲后原子接单；同时 3 人世界里 `workers[0]` (`W1`) 忙碌绝不阻塞 `{W2, W3}` 组队。
- **`s12_03_coop_mid_execution_cancel_and_reagent_safe_return`**：无试剂取消瞬时释放双方与预约；携 `RG1` 领队离柜后取消立即释放协作者与工位，`W1` 独立走回柜台完成 `SafeReturn`，试剂账本 `in_stock == 3` 全量守恒。
- **`s12_04a_shift_handoff_and_nonpreemptive_safe_finish` / `s12_04b_off_shift_block_wakeup_and_manual_reject`**：白班 `[0..4)`、`PreemptResume` 在 `t=4` 保留 4t 进度交由夜班 `[4..8)` `W2` 在 `t=6` 续做完工；`NonPreemptive` 安全跨班收尾；`WorkerOffShift` 上报与准点唤醒；休班人工指令被 `RejectReason::WorkerOffShift` 拒绝。
- **`s12_05a_flagship_scenario_snapshot_and_replay` / `s12_05b_invalid_shift_and_coop_count_rejected`**：验证 `s12_coop_shift_lab.json == ScenarioDef::s12_coop_shift_lab_default()`、`t=2` 屏障态与 `t=12` 换班态 `SNAPSHOT_SCHEMA_V3` 读档回放完全等价，以及非法班次与 `worker_count > total_workers` 静态校验拒绝。

---

## 5. Verified vs Unverified Bounds

- **已验证**：`RimWorld 1.7.5028 rev893` 反编译 C#/XML 证据校验（`32` 条方法级声明）、静态四层架构守卫（`R1–R4` `0` 违规）、`clippy -D warnings` `0` 警告、`S1–S12` 全部集成与单元测试、`19×4` Golden 轨迹（既有 `18×4` 摘要逐位零变化）、`WASM` 构建 + `web` 类型/单元/Playwright E2E、原生 GUI `s12` 烟测截图人工核验。
- **未覆盖 / 边界**：`worker_count > 1` 暂不支持 `Single` 物理样品流与 `p-batch`/`s-batch` 过程批（场景校验器已显式拒绝）；动态建墙增量 `12×12` 区域网格（`Region/Room`）留待后续阶段卡片；`Factorio` 与 `ONI` 方法级反编译锁尚未建立。
