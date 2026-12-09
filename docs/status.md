# 当前进度与范围

S17.8 已将设备的物理释放与订单结束窗拆开。实现范围、证据和未覆盖边界见[阶段卡](stages/S17.8-physical-release.md)。

**S17.9a–S20.4 的实现与证据见[十张卡验收记录](stages/S20-implementation-review.md)。** 原生和网页预设均可选择「S20 断供、维修与互锁气闸」。[原计划](stages/S17.9-S20-roadmap.md)保留实施前的手算预期，[设计依据](research/S17.9-S20-design-evidence.md)列出本地 RimWorld 方法指纹和其他游戏的公开资料。

- 2026-12-09。在本地分支 `refactor/s17-physical-world-core` 上完成 S17.0–S17.7，起点为 `9837f39`。[计划](stages/S17-physical-world-core-plan.md)和[评审记录](stages/S17-review.md)区分了实现、独立审查和实测范围。
- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零渐进重构。
- 主干历史基线：**`S1–S16 + UI1–UI3` 原型已进入主干**（[S16 阶段规格](stages/S16-cleanroom-gowning-and-fatigue.md) · [5M1E 架构总纲](design-philosophy-5m1e.md) · [架构契约](architecture.md)）。

## 已实现的阶段

以下为当前代码与阶段记录支持的实现范围，不代表全部组合场景、真实工艺或最新提交均已独立复测。性能和测试结果为各阶段原有记录；见 [验证记录](verification.md)。

1. **ILSpy + Reference Research Harness 基建（`schema_version: 2` 方法级证据锁）**：
   - 仓库外部署 `ILSpy GUI 11.2.0.10050` 与 `ilspycmd 9.1.0.7988`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），禁止跨文件广播 `--symbols` 并支持逐方法/行区间 `add-claim`；
   - [verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（覆盖 `1` 个程序集、本地反编译 `.cs`、官方 `Source`、XML `Defs` 与 **`66` 条方法级证据，含新阶段的静态预研**，逐行验证符号真实存在）。
2. **S1–S6 核心闭环**：确定性整数 Tick 时钟、4 邻域空间与操作位分离、Pending/Job 分离、靶向取消与防过期误伤、双人预约与 FIFO 仲裁、人机时间线分离（`AutonomousProcess`）。
3. **S7–S10 版本化快照、物料守恒与双机流水线**：[`snapshot.rs`](../crates/sim-core/src/snapshot.rs) 已升级至 **`SNAPSHOT_SCHEMA_V6`**（支持命令重放；不承诺读取旧 schema 快照）；[`material/`](../crates/sim-core/src/material/) 建模 `SampleLocation` 唯一物理所有权、`Inventory` 单一写入者与多品类 `ReagentLedger` 产耗守恒；支持多设备泛化与下游背压阻塞级联疏通。
4. **S10.1–S10.3 基础巩固、零分配寻路与架构重构**：消除巨型单文件，`python scripts/check-architecture.py --enforce`（`0` 违规、`0` 白名单，`≤ 600` 行/文件）与 `#![warn(clippy::too_many_lines)]`（`≤ 100` 行/函数）全量强制执行；[`spatial/`](../crates/sim-core/src/spatial/) 引入 $O(1)$ 连通分量查询与零分配确定性 Manhattan A*。
5. **S11.1–S11.2 工业排程内核与批工艺设备状态**（[S11.1 规格](stages/S11.1-task-graph-and-gpr.md) · [S11.2 规格](stages/S11.2-batch-and-machine-state-cip.md)）：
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
10. **S13 五维原型目录底座（`catalog`）与多格占地 / 多操作位“机”实体化**（[S13 规格](stages/S13-catalog-and-multicell-stations.md) · [5M1E 架构总纲](design-philosophy-5m1e.md)）：
   - 新增 [`catalog/`](../crates/sim-core/src/catalog/mod.rs) 静态五维原型目录（`EquipmentArchetype` / `EquipmentProfile` / `FootprintSize` / `WorkerRole` / `ContainerKind` / `StorageCondition`），将 `Def`–`State` 边界与 `World-First, Graph-Second` 写入架构守卫；
   - `StationDef`/`StationView` 支持 `w×h` 多格占地阻挡、`extra_interaction_pos` 有序多操作位（同排并肩/对向协同互不重叠）与多格命中/视口渲染，新增 [`s13_multicell_bioreactor_lab.json`](../scenarios/s13_multicell_bioreactor_lab.json)（`14×9`、`2×2` 反应器双工位协同接种 + `2×1` ÄKTA 绕障）及 `20×4` Golden 回归保护。
11. **UI2 五维原型功能美术分件拆绘与空间 `TaskGraph` 可视化**（[UI2 规格](stages/UI2-diegetic-art-and-dag-view.md)）：
   - 将设备渲染拆分为 [`art/stations/`](../crates/sim-app/src/art/stations/mod.rs) 按 `EquipmentArchetype` 重绘反应器/离心机/层析系统/生物安全柜/QC仪等 8 类动态 2.5D 矢量剪影；新增 `WorkerRole` 洁净服特征与按 `Rot4` 偏移的 `ContainerKind`/`StorageCondition` 多品托盘与存储柜；
   - 新增数据驱动的 [`flow_overlay.rs`](../crates/sim-app/src/art/flow_overlay.rs) 空间工艺流向弧线与 [`task_dag.rs`](../crates/sim-app/src/hud/task_dag.rs) 交互式 `TaskGraph` DAG 视图（点击节点双向联动选中并高亮地图工位，彻底移除硬编码流水线箭头），且保持 `sim-core` 零逻辑/摘要变更。
12. **S14 多房间洁净区、加权气闸通行与消杀闭环（`environment`）**（[S14 规格](stages/S14-multiroom-airlocks-and-cleanroom.md)）：
    - 新增 [`environment/`](../crates/sim-core/src/environment/mod.rs) 拓扑防渗漏洪水填充（`DoorDef`/`RoomZoneDef` 强校验、禁止跨越无门开放边界）与单一写者 `EnvironmentState`；
    - 接入 [`PawnPather`](../crates/sim-core/src/job/pather.rs) 加权 A* 气闸驻留代价（`step_ticks_left`）与门控自动开关，以及仅限 `FacilityRole::Process` 的房间粒子散发、`TaskBlockReason::RoomCleanlinessTooLow` 硬阻断与 `Command::EnqueueRoomSanitize` 全屋消杀闭环；
    - 新增 [`s14_cleanroom_airlock_lab.json`](../scenarios/s14_cleanroom_airlock_lab.json)（`15×9` 四分区洁净车间）、`sim-app` 分区地面色调/2.5D 气闸门控视觉（[`art/environment.rs`](../crates/sim-app/src/art/environment.rs)）及 `21×4` Golden 与 WASM 逐位一致性回归保护。
13. **S15 冷链温敏样本暴露与 `SopDef` / `BatchOrderDef` 三段式工艺配方（`material` + `sop`）**（[S15 规格](stages/S15-cold-chain-and-sop.md)）：
    - 在 [`material/`](../crates/sim-core/src/material/inventory.rs) 引入温敏暴露计数与单调失活机制（`RE_THERMAL_EXPOSURE_WRITE` 单一写者，室温对比 `StorageCondition` 分级，设备腔体内与 `-80°C` / `4°C` 槽位免暴露，失活阻断新工序认领但保障安全卸载返回）；
    - 新增 [`sop.rs`](../crates/sim-core/src/task/sop.rs) 建模可复用 `SopDef`（支持按 `EquipmentArchetype` 自动池化为 `CandidateStations`）与 `BatchOrderDef` 参数化批次订单，支撑 `task_graph: None` 纯三段式场景与运行期 `Command::SubmitBatchOrder` 动态投产；
    - 新增 [`s15_cold_chain_and_sop_lab.json`](../scenarios/s15_cold_chain_and_sop_lab.json)（`15×9` 冷链与双离心 SOP 并行车间）、手托盘冷链暴露预算胶囊、`Materials` Drawer 温敏条及 `22×4` Golden 与 WASM 逐位一致性回归保护。
14. **S16 洁净更衣分段驻留与人员疲劳/休整滞回闭环（`worker` / “人”）**（[S16 规格](stages/S16-cleanroom-gowning-and-fatigue.md)）：
    - 在 [`catalog/personnel.rs`](../crates/sim-core/src/catalog/personnel.rs) 新增 `CleanroomGown`（`LabCoat` / `CleanSuitC` / `SterileSuitB`）与 `FatigueStage`，在 [`worker.rs`](../crates/sim-core/src/worker.rs) 引入 `WorkerErgonomics`（`RE_WORKER_ERGO_WRITE` 单一写者）并将跨级更衣（`+2t/级`）与休息区退更（`+1t`）无缝融入 `PawnPather.step_ticks_left`；
    - 实现分段整数疲劳累计（含防护服热负荷）与非抢占滞回休整机制：达 `rest_threshold` 且当前作业安全完工后自动路径前往 `OfficeRest` 快速恢复至 `<= resume_threshold` 自动复工，阻塞诊断报 `TaskBlockReason::WorkerFatigued` 且 Layer 0 取消卸载设有安全清场例外；
    - 新增 [`s16_gowning_and_fatigue_lab.json`](../scenarios/s16_gowning_and_fatigue_lab.json)（`15×9` 四分区五维协同车间）、`sim-app` 无菌帽罩护目镜/浮动更衣休整胶囊/疲劳进度条（[`pawn_ergo.rs`](../crates/sim-app/src/art/pawn_ergo.rs)）及 `23×4` Golden 与 `WasmWorld::default_s16` 跨端逐位一致性回归保护。

15. **UI3 车间地图编辑器与 NIBRT 参考布局**（[UI3 规格](stages/UI3-facility-map-editor.md)）：
    - 场景草稿与运行世界分离；编辑器和模拟器共用画布与 WorldView，支持设备移动、布局验证、撤销、保存及 JSON 导入/导出。
    - 整厂参考布局 58×50 格，26 个工位、83 件家具；带 G032 的游戏合图 80×50 格，30 个工位、97 件家具。布局尺寸与数量为模型数据，不是现场资产清单；G032 连廊为游戏化连接。

16. **S17 独立物理世界与可选工作流**
    - 通过 World::new_physical_only、WasmWorld.physical_only 或 sim-cli run --physical-only 构造。存档 V5 可在工作流未装配时保存、恢复和重放。旧版本快照直接报版本错误。
    - [12 拍样品链](../scenarios/s17_physical.json)支持动作脚本和工作流适配器。设备持有独立过程和批成员，库存记录位置和责任。操作员可以取放、启动前撤料、协作、交接监护、消杀房间和处置受阻归还。
    - 人员能力、手工装样熟练度和有期限授权分开。气闸有容量、队列和区间计时。温区保护、输出容量及供给中断行为按设备声明。
    - PD 开发与 GMP 见证是两套 Rust 组装示例。桌面和 Web 的 S17 演示使用同一条合成的单件操作链。

## 已验证与待后续阶段边界

- **阶段记录所覆盖的运行边界**：单工人与受既有 `WaitQueue`/ID 顺序约束的多工人确定性调度、多人协同作业（`worker_count > 1` 与多操作位并行/对向站位）、确定性循环班次与跨班交接、洁净室分级更衣驻留与分段疲劳/休整区滞回恢复、多房间洁净分区（`RM1..RM4`）、加权气闸驻留与 `RoomSanitize` 清洁闭环、冷链温敏暴露与单调失活阻断、`SopDef` 模板实例化与多设备池化、5M1E 原型目录与 `w×h` 多格设备占地寻路/阻挡/命中、五维分件功能美术与交互式空间 `TaskGraph` DAG、可替换 `DispatchPolicy`（`Utility` / `Fifo` / `FixedOrder`）、`ReadyIndex` 增量等价维护、`PreemptResume` 与首启/结束时间窗、多品类试剂/样品/`JobLease` 双向守恒、托盘搬运×部分装机取消、注意力预算×常规/取消卸载、`SNAPSHOT_SCHEMA_V5` 中间态读档及 `24×4` 场景 Golden 轨迹。
- **尚未完善的机制与已知边界**：
  - **协同与上游扩展边界**：多人协同暂保持不支持 `Single` 物理样品流与 `p-batch`/`s-batch` 过程批（场景校验器显式拒绝）；`Factorio` 与 `ONI` 尚未完成与 `RimWorld 1.7.5028` 同等级别的方法级反编译证据锁。
  - **人员和环境**。熟练度目前只调整单件与批装样。气闸组采用保守的最小容量，未模拟真实压差、门扇互锁传感器或气流。洁净度和疲劳使用合成整数。
  - **工作流适配**。独立取放和工序共享 Job/Toil、过程、准入和恢复规则。旧场景保留瞬时取放，含试剂、上游取货和组批的复合作业仍按多步骤编译，保留完整预约。逐拍等价的实测范围见阶段卡。
  - **科学与管理扩展**：尚无经校准的实验结果/测量模型、BO/Agent 闭环或稳定 Mod ABI；暂不推进这些上层能力。
