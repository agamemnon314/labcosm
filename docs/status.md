# 当前进度与范围

- 本次更新：2026-12-08
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零渐进重构。
- 当前活跃完成阶段：**`S1–S10 + S10.1–S10.3 + S11.1–S11.5 + S12` 全部完工并独立实测通过**（[S12 阶段规格](stages/S12-cooperative-work-and-shifts.md) · [S11.5 阶段规格](stages/S11.5-policy-and-readyset.md) · [架构契约](architecture.md)）。

## 已完成（`S0 + S1 → S12`）

1. **ILSpy + Reference Research Harness 基建（`schema_version: 2` 方法级证据锁）**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），禁止跨文件广播 `--symbols` 并支持逐方法/行区间 `add-claim`；
   - [verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（覆盖 `1` 个程序集、本地反编译 `.cs`、官方 `Source`、XML `Defs` 与 **`32` 条方法级行为证据**，逐行验证符号真实存在）。
2. **S1–S6 核心闭环**：确定性整数 Tick 时钟、4 邻域空间与操作位分离、Pending/Job 分离、靶向取消与防过期误伤、双人预约与 FIFO 仲裁、人机时间线分离（`AutonomousProcess`）。
3. **S7–S10 版本化快照、物料守恒与双机流水线**：[`snapshot.rs`](../crates/sim-core/src/snapshot.rs) 已升级至 **`SNAPSHOT_SCHEMA_V3`**（严格向后兼容 `World::replay`）；[`material/`](../crates/sim-core/src/material/) 建模 `SampleLocation` 唯一物理所有权、`Inventory` 单一写入者与多品类 `ReagentLedger` 产耗守恒；支持多设备泛化与下游背压阻塞级联疏通。
4. **S10.1–S10.3 基础巩固、零分配寻路与架构重构**：消除巨型单文件，`python scripts/check-architecture.py --enforce`（`0` 违规、`0` 白名单，`≤ 600` 行/文件）与 `#![warn(clippy::too_many_lines)]`（`≤ 100` 行/函数）全量强制执行；[`spatial/`](../crates/sim-core/src/spatial/) 引入 $O(1)$ 连通分量查询与零分配确定性 Manhattan A*。
5. **S11.1–S11.2 工业排程内核与批工艺设备状态**（[S11.1 规格](stages/S11.1-task-graph-and-gpr.md) · [S11.2 规格](stages/S11.2-batch-and-machine-state.md)）：
   - 分层复合 `TaskGraph`、4 类 GPR 时序依赖（`ES/SS/EE/SE` + `min_lag/max_lag` + `HardExpire/SoftPenalty`）、STN Bellman-Ford 校验与 5D 整数成本汇总；
   - `[MBS+TW]` 成批形成、`ParallelBatch` / `SerialBatch`（`ItemAvailability` vs `BatchAvailability`）、`MachineState`（`CleanReady`/`Configured`/`DirtyNeedsCip`）与强制 `CIP` 清洗。
6. **S11.3 游戏 AI 执行引擎与旗舰生物工艺流程**（[S11.3 规格](stages/S11.3-game-ai-job-engine-and-bioprocess.md)）：
   - `ReadySet` + 6 级 `PreconditionPipeline`、纯整数效用 `WorkerMind` 与 `PreemptResume` 无损挂起续做、`CarryTray` 多孔托盘分块采样、`attention_permille ≤ 1000` 半托管并行监护与 [`s11_3_bioprocess_flagship.json`](../scenarios/s11_3_bioprocess_flagship.json) 全流程。
7. **S11.4 语义收敛、`JobLease` 唯一权威化与正交组合验证**（[S11.4 规格](stages/S11.4-semantics-and-lease-consolidation.md)）：
   - `TaskStatus::Suspended` + `eval_resume_gates` 彻底分离首启开始窗与抢占恢复结束期限；
   - 移除 `Job` 上 5 个冗余持有字段，确立 `job.lease: JobLease` 单一资源真相源并强制双向守恒校验；
   - 落地两层安全兜底（`WaitQueue` FIFO + `0‰` 取消清场 + 无人任务）+ Layer 1 全类别统一 Utility 竞标（含原子抢占防截胡）+ `UNLOAD_ATTENTION_PERMILLE = 200‰` 常规卸载契约，补齐 `6` 组正交机制组合回归测试（`s11_4_01..06`）。
8. **S11.5 可替换 `DispatchPolicy` 与实证 `ReadyIndex` 优化**（[S11.5 规格](stages/S11.5-policy-and-readyset.md)）：
   - 抽离 [`DispatchPolicy`](../crates/sim-core/src/job/policy.rs)（`Utility` / `Fifo` / 外部排程适配 `FixedOrder`）并支持 `Command::SetDispatchPolicy` 运行期确定性切换与回放，保持中央资源/前置/CIP 硬约束仲裁不变；
   - 以 [`readyset_bench.rs`](../crates/sim-core/examples/readyset_bench.rs) 实证 `N=100/500/1000` 全量扫描基线后落地 [`ReadyIndex`](../crates/sim-core/src/task/ready.rs) 增量维护（`N=1000` 从 `3427.87 us/tick` 降至 `23.42 us/tick`，`146.4×` 加速，状态摘要逐位一致且 `debug_assert_eq!` 每 Tick 校验等价）。
9. **S12 多人协同作业与确定性班次日历**（[S12 规格](stages/S12-cooperative-work-and-shifts.md)）：
   - `worker_count > 1` 全取全弃（all-or-nothing）原子班组认领、`StationReservation.max_claimants` 多占有者预约、无序到达屏障（`compute_frozen_coop_jobs`）、锁步工时倒数与原子完工/取消/`SafeReturn`；
   - [`ShiftSchedule`](../crates/sim-core/src/worker.rs) 纯整数周期在岗窗口、`PreemptResume` 换班无损挂起续做、`NonPreemptive` 跨班安全收尾、`TaskBlockReason::WorkerOffShift` 精准诊断与次班边界自动唤醒，以及 [`s12_coop_shift_lab.json`](../scenarios/s12_coop_shift_lab.json) 全流程与 `多人协同` / `休班` HUD 状态展示。

## 已验证与待后续阶段边界

- **已验证并可解释的运行边界**：单工人与受既有 `WaitQueue`/ID 顺序约束的多工人确定性调度、多人协同作业（`worker_count > 1` 常规/自主/无人/手工任务）、确定性循环班次与跨班交接、可替换 `DispatchPolicy`（`Utility` / `Fifo` / `FixedOrder`）、`ReadyIndex` 增量等价维护、`PreemptResume` 与首启/结束时间窗、多品类试剂/样品/`JobLease` 双向守恒、托盘搬运×部分装机取消、注意力预算×常规/取消卸载、`SNAPSHOT_SCHEMA_V3` 中间态读档及 `19×4` 场景 Golden 轨迹。
- **尚未建模与待建积木（明确留待后续卡片）**：
  - **`S12+` 空间与协同扩展**：动态建墙增量区域网格（`12×12 Region/Room`）、多人协同与 `Single` 物理样品流或 `p-batch`/`s-batch` 过程批组合（目前由校验器显式拒绝）；
  - **上游参考**：`Factorio` 与 `ONI` 尚未完成与 `RimWorld 1.7.5028` 同等级别的方法级反编译证据锁。
