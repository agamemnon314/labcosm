# 当前进度与范围

**迁移实验开发版**　[搬迁实验、迁移复赛与三位作者](campaign.md#看一次改版的得失)使用 AI 作者在新版场景自主编写和选定的工具。公开样例同时保留增益和退步。开发期间服务指纹发生变化，控制组采用相同模型名重新开始，只作探索性比较。原版四路仍是默认入口，历史发行记录独立保留。

**当前开发版**　[经营挑战 v2](campaign.md)启用常温库、冷藏室、洁净室双向更衣和班组空闲就座。四组回放已在新场景重新运行。D 组沿用原版冻结工具，成长页保留其历史开发记录。旧发行标签中的场景、成本和结果保持原样。

**[Release 1.0 Demo 已发布](https://github.com/agamemnon314/labcosm/tree/labcosm-demo-v1.0.0)**　[经营挑战](campaign.md)提供十人班组的四路同步回放，独立于旧版经营练习。游戏负责物理执行，外部模拟器负责虚构项目的候选与反馈。客户端从已录制的管理命令重建现场。内置演示采用第一位作者试玩后选定的 D2 程序，单局结果不能证明学习收益。

**第五阶段开发版**　[经营练习](operations.md)支持局部决策、真实搬运、管理干预和重放。[局部相机](operations.md#授权相机与开发分叉)和真实游戏同用地图绘制入口。可信驱动可回放已送达的镜头，在独立练习中试验。开发回合不等于视觉贡献、跨现场成长或墙钟比赛验收。

[当前开发规则](../AGENTS.md)按影响选择验证。工作区使用 V8。现有双端功能继续维护，客户端语言、引擎和美术均开放。

## 运营调度实验

[共享工位协议](shift.md)在单人单机上分别记录开工、释放和报告。外部程序可以比较选择、等待或交还自治的后果。当前版本不包含真实实验室校准，也没有把单工位策略部署到多人班组。客户端不依赖外部模型服务。

## 自治班次实验

[合成班次](shift.md)保留 v1，新增 v2 多步骤实验、自治协作、跨班运行和按权限管理。独立桌面复盘可比较实际执行与管理评分。两种协议都可独立运行，普通客户端继续使用原工作流。实验仅用于合成研究。

## 客户端交互

桌面和 WebGL2 共用主菜单、对象详情、命令、时间和存档事务。普通入口提供样品处理室和洁净车间。布局编辑器可打开整厂，保存的布局可以单独新建运行。回归场景、原始事件和外部干预集中在会话菜单的开发工具。历史候选与回执见 [UX0–UX7](ux/README.md)，操作入口见 [README](../README.md#快速开始)。

## S21.1–S23.1 世界机制验收

桌面与 WebGL2 的开发工具提供以下可重放场景。V8 快照可在进行中的作业和设备过程恢复。

| 场景 | 可复现结果 |
| --- | --- |
| [S21.1 清洗完工](stages/S21.1-operation-effects.md) | t4 设备清洁和产出生效，t5 另一人使用，t8 原订单确认 |
| [S21.2 局部故障恢复](stages/S21.2-local-recovery.md) | 同一故障下，两种控制器均完成归位与维修。先进先出超限 1 份，暴露优先超限 0 份 |
| [S22.1 分样](stages/S22.1-aliquot.md)和[S22.2 测量](stages/S22.2-destructive-reading.md) | 10 单位分为 2/4/4，正常只测 A。保护中断后 A 读数 97，复测 B 得 100，每次取样扣一单位 |
| [S23.1 温控循环](stages/S23.1-thermal-cycle.md) | 正常启动后第 7 拍可取出，中断一拍后第 10 拍可取出；输出位满时成品留在腔室 |

三个演示共用桌面与 WebGL2 运行器。物料抽屉显示容器余量和已发布的读数，设备面板显示温控阶段、刻度与保温拍数。桌面截图入口为 `--smoke-preset s21-recovery`、`s22`、`s23`，配合 `--smoke-screenshot artifacts` 使用。参考研究完成了本地反编译方法及指纹核对；场景内的时长、阈值和数值来自手算与模拟验证。

## 历史基线 · Physical World Core v1（V7）

以下为 S20.8–S20.9 时的范围与验证记录。当时的技术选择不约束后续实现。

S20.9 冻结验收见[阶段卡](stages/S20.9-acceptance.md)。

截至 `S20.8`，Labcosm 已完成从 `S1` 到 `S20.8` 及 `UI1–UI4` 的阶段闭环。客观物理世界内核（空间、人、机、料、环、具身动作 `PhysicalAction`、环境扰动 `WorldIntervention`、三层准入规则与局部感官投影 `WorkerObservation`）已彻底剥离工作流反向依赖；`WorkflowRuntime`（`TaskGraph`、SOP 订单与中央派工策略）收拢为可选上层客户端，通过只读事件游标与受检物理动作接口驱动同一物理内核。

- 重建基线：已在历史提交 `ed6a30a584cae9122838b302d582bd2acc7258a1` 创建归档标签 **`legacy-v0.4`**，主干从零渐进构建。
- `S17.0–S17.7` 参见 [总计划](stages/S17-physical-world-core-plan.md) 与 [评审记录](stages/S17-review.md)；`S17.8` 参见 [物理释放阶段卡](stages/S17.8-physical-release.md)；`S17.9a–S20.4` 参见 [十张卡验收记录](stages/S20-implementation-review.md) 与 [设计依据](research/S17.9-S20-design-evidence.md)；`S20.5–S20.8 + UI4` 参见对应阶段卡。

## 已实现的阶段

以下为当前代码与阶段记录支持的实现范围，不代表真实实验室物理或 GMP 工艺验证。实测结果与未覆盖边界见 [验证记录](verification.md)。

1. **ILSpy + Reference Research Harness 基建（`schema_version: 2` 方法级证据锁）**：
   - 仓库外部署 `ILSpy GUI` 与 `ilspycmd`（`.NET 8`），离线全量反编译本地 `RimWorld 1.7.5028 rev893`（`9,256` 个 `.cs` 文件）；
   - [rw_harness.py](../scripts/research/rw_harness.py) 索引全量 C# 类型/方法与 `14,084` 个 XML `Def`（支持 `ParentName` 继承展开），禁止跨文件广播 `--symbols` 并支持逐方法/行区间 `add-claim`；
   - [verify-rimworld-1.7-local.py](../scripts/research/verify-rimworld-1.7-local.py) 校验证据锁 [rimworld-1.7.5028.lock.json](../research/rimworld-1.7.5028.lock.json)（覆盖 `1` 个程序集、本地反编译 `.cs`、官方 `Source`、XML `Defs` 与 `70` 条方法级证据）。
2. **S1–S6 核心闭环**：确定性整数 Tick 时钟、4 邻域空间与操作位分离、Pending/Job 分离、靶向取消与防过期误伤、双人预约与 FIFO 仲裁、人机时间线分离（`AutonomousProcess`）。
3. **S7–S10 快照协议、物料守恒与双机流水线**：[`snapshot.rs`](../crates/sim-core/src/snapshot.rs) 与 [`world/persistence.rs`](../crates/sim-core/src/world/persistence.rs) 冻结版本使用 **`SNAPSHOT_SCHEMA_V7`**（拒绝历史 `V6`/`V5`/`V3` 快照；支持命令重放与 `replay_physical`）；[`material/`](../crates/sim-core/src/material/) 建模 `SampleLocation` 唯一物理所有权、`Inventory` 单一写入者与多品类 `ReagentLedger` 产耗守恒；支持多设备泛化与下游背压阻塞级联疏通。
4. **S10.1–S10.3 基础巩固、零分配寻路与架构重构**：拆分状态职责，引入[架构检查](architecture.md)。[`spatial/`](../crates/sim-core/src/spatial/) 引入 $O(1)$ 连通分量查询与零分配确定性 Manhattan A*。
5. **S11.1–S11.5 图排程、批工艺、游戏 AI 引擎、租约权威化与可替换策略**：
   - 分层复合 `TaskGraph`、4 类 GPR 时序依赖（`ES/SS/EE/SE` + `min_lag/max_lag` + `HardExpire/SoftPenalty`）、STN Bellman-Ford 校验与 5D 整数成本汇总；
   - `[MBS+TW]` 成批形成、`ParallelBatch` / `SerialBatch`、`MachineState`（`CleanReady`/`Configured`/`DirtyNeedsCip`）与强制 `CIP` 清洗；
   - `ReadySet` + `ReadyIndex` 增量维护（`N=1000` `146.4×` 加速）、`WorkerMind` 与 `PreemptResume` 无损挂起续做、`CarryTray` 多孔托盘、`attention_permille ≤ 1000` 半托管监护、`job.lease: JobLease` 单一资源真相源及可替换 [`DispatchPolicy`](../crates/sim-core/src/job/policy.rs)（`Utility` / `Fifo` / `FixedOrder`）。
6. **S12 多人协同作业与确定性班次日历**：`worker_count > 1` 全取全弃原子班组认领、`StationReservation.max_claimants`、无序到达屏障、锁步工时倒数与 [`ShiftSchedule`](../crates/sim-core/src/worker.rs) 循环在岗窗口。
7. **S13–S16 + UI1–UI2 五维原型目录（5M1E）与深化**：
   - [`catalog/`](../crates/sim-core/src/catalog/mod.rs) 静态原型目录（零 UI 依赖）、多格占地与多操作位协同（`S13`）；
   - [`art/stations/`](../crates/sim-app/src/art/stations/mod.rs) 2.5D 矢量剪影、空间工艺流向弧线与交互式 `TaskGraph` DAG（`UI2`）；
   - [`environment/`](../crates/sim-core/src/environment/mod.rs) 防渗漏多房间拓扑、加权气闸通行与 `RoomSanitize` 清洁闭环（`S14`）；
   - 温敏暴露与单调失活 + `SopDef`/`BatchOrderDef` 三段式工艺配方（`S15`）；
   - 分级更衣驻留与分段疲劳/休整滞回闭环（`S16`）。
8. **UI3 车间地图编辑器与 NIBRT 参考布局**：场景草稿与运行世界分离；默认 NIBRT 整厂平面图（`58×50`，26 工位、83 家具）与含 G032 独立展厅的五区合图（`80×50`，30 工位、97 家具）；支撑布局调整、校验、撤销、本地存储与 JSON 导入/导出（[UI3 规格](stages/UI3-facility-map-editor.md)）。
9. **S17.0–S17.8 独立物理世界与物理解放**：
   - 通过 `World::new_physical_only`、`WasmWorld.physical_only` 或 `sim-cli run --physical-only` 装配无工作流纯物理世界；
   - [12 拍样品链](../scenarios/s17_physical.json)支持动作脚本与工作流适配器；设备物理完成释放与订单结束窗彻底解耦（[S17.8](stages/S17.8-physical-release.md)），`PhysicalEventLog` 记录纯物理事件流。
10. **S17.9a–S20.4 物理能力体系升级**：
    - `ProcessId` 唯一过程身份与动作操作者权威边界（`S17.9a–b`）；
    - `Practice` 熟练度经验、`TrainingProfile` 师徒培训/独立考核与带期限授权证书（`S18.1–S18.2`）；
    - `OperationDef` 声明式操作版本门控与 `ServiceState` 设备磨损/故障/备件维修周期（`S19.1–S19.2`）；
    - 房间 `RoomProtectionDef` 主动保护与断供储备倒计时、带 `side_a`/`side_b`/`bay_a`/`bay_b` 让行位与电源供给的互锁气闸、独立自主环境演化（`S20.1–S20.3`）；
    - 三列对照等价验收（[S20.4](stages/S20.4-physical-core-acceptance.md) · [十卡验收](stages/S20-implementation-review.md)）。
11. **S20.5 物理与工作流彻底反转与两阶段 `step_tick`**（[S20.5](stages/S20.5-invert-workflow-deps.md)）：
    - `Option<Box<WorkflowRuntime>>` 统一收拢工作流与派工状态，彻底移除 `Mount::Deref` 与物理实体上的 `task_ref`/`SopId`/`holding_end_gate` 字段；
    - `CredentialScope::Operation(OperationScopeId)` 与 SOP 编译期单向映射；
    - `step_tick()` 统一调用私有 `advance_interval`，工作流通过游标订阅 `PhysicalEventLog` 结算；全物理模块纳入 `R3` 零工作流符号编译前静态守卫。
12. **S20.6 三层准入分离、扰动隔离与局部感官投影**（[S20.6](stages/S20.6-rules-and-observation.md)）：
    - 分离 `WorldIntervention`（`SetStationSupply`、`RestockTypedReagent`、管理员级取消）与具身操作 `PhysicalAction`；
    - 拆分自然物理规律 / 制度安全（`InstitutionProfile`）/ 管理排班策略（`SchedulePolicy`）三层准入语义并细化 `ActionBlock` 拒因；
    - `WorkerObservation` 升级为同房 + 远程终端局部感官投影（含设备面板/故障/剩余工时、样件暴露与容器来源、房间洁净度与断供储备余量、气闸相位与同房人员/监护列表）。
13. **UI4 2.5D 诊断功能美术与物理交互闭环**（[UI4](stages/UI4-diegetic-art-and-controls.md)）：
    - 修复故障/断供仍亮健康青灯失真，补齐故障灯/扳手维修条/断供暗化、房间储备倒计时条、互锁气闸相位指示、自保护容器特征与师徒考核/证书过期徽标；
    - 原生与 WASM 客户端（`default_s17` / `default_s20` / `submitAction` / `applyIntervention`）支持隐藏无工作流旧按钮、展示 `PhysicalEvent` 事件流、自动脚本/手动物理控制切换与中文可读拒因。
14. **S20.7–S20.8 NIBRT 动态压测、架构守卫补全、CI 与基线冻结**（[S20.7](stages/S20.7-nibrt-stress-and-fuzz.md) · [S20.8](stages/S20.8-ci-and-docs-freeze.md)）：
    - 基于 `scenarios/maps/five_suite_lab.json` 激活动态五套件车间，落地多种子 `PhysicalAction` + `WorldIntervention` 不变量模糊测试（捕获并修复两处互锁气闸多排队者让行死锁）及 `40` 人 × `30` 台设备 × `210` 样件 × `5,000` 拍单世界基准；
    - 剥离 `snapshot.rs` 对 `crate::world` 依赖，补全 `check-architecture.py` 7 项 `R2` 单写者与原始字符串剥离，建立 `.github/workflows/ci.yml` 并冻结 **Physical World Core v1** 基线。

15. **S20.9 冻结验收。** 唯一物理 tick、绑定人员身份的动作入口、持续周转门槛和停摆反例见[阶段卡](stages/S20.9-acceptance.md)。

## 已知边界与非目标

- **协同与批处理边界**：多人协同暂保持不支持 `Single` 物理样品流与 `p-batch`/`s-batch` 过程批（场景校验器显式拒绝）；`Factorio` 与 `ONI` 尚未建立与 `RimWorld 1.7.5028` 同等级别的方法级反编译证据锁。
- **物理真实性边界**：熟练度采用确定性整数加成；气闸互锁与洁净度/疲劳使用离散整数拓扑与合成衰减率，未模拟真实流体压差 CFD、门扇硬件传感器延迟或生物动力学。
- **尚未纳入本基线的上层扩展**：科学实验结果/测量模型（Measurement）、贝叶斯优化（BO）、外部 RL 智能体训练框架、通用 Mod 插件 ABI 与组织管理架构，均不在 **Physical World Core v1** 范围内。
