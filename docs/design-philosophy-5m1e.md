# PD World 游戏化架构总纲：人·机·料·法·环（5M1E）与叙事性功能美术

> 更新说明（2026-12-10）：下文保留 `S13–S16` 路线形成时的核心设计哲学。截至 **`S20.8`（Physical World Core v1，`SNAPSHOT_SCHEMA_V7`）**，**Entities First, Interactions Second, Tasks Optional** 已在代码内核落成：客观物理实体彻底剥离 `TaskId`/`SopId`/`Mount::Deref`，`WorkflowRuntime` 收拢为可选上层事件订阅与下发客户端，`WorldIntervention` 与三层准入（自然规律 / 制度安全 / 排班策略）及局部 `WorkerObservation` 全部就位，`UI1–UI4` 2.5D 诊断美术闭环完成。标题中的 `5M1E` 是历史命名，文中实际覆盖人、机、料、法、环五域；仍未实现 Measurement（科学结果测量）、BO、或通用 Mod 加载器。最新范围与缺口见 [status.md](status.md)。

---

## 一、核心诊断：为什么“只强在 TaskGraph”会让游戏显得失衡？

在工业排程软件（APS / ERP）中，**流程计划图（`TaskGraph`）是唯一主角**，设备、房间、物料、人员只是挂在工序节点上的抽象参数；但在顶尖模拟经营游戏（*RimWorld*、*Oxygen Not Included*、*Factorio*）中，系统之所以具备“活的物理世界”和强可玩性，是因为它们将世界拆解为五个**正交、平等、在空间中实时碰撞**的实体域——恰好对应工业工程的 **人 · 机 · 料 · 法 · 环（5M1E）**。

如果只有 **法**（复合任务、GPR 时序、STN、批调度、`DispatchPolicy`）高度发达，而 **机、环、料、人** 以及 **功能美术** 仍停留在早期 `1×1` 无类型占位状态，就会导致：
- 所有设备在视觉和空间占位上几乎同构（仅靠文字或编号区分）；
- 房间边界、洁净分区与温区对工艺和动线的约束缺失；
- 精心设计的 `TaskGraph` 在画面上只剩几行纯文本摘要，玩家无法直观看到“人如何绕过设备、物料如何流转、机器处于何种工况”。

---

## 二、5M1E 正交本体论与上游 E1 映射

| 5M1E 维度 | PD World 领域职责与内核归属 | 代表性已锁定上游锚点（`RimWorld 1.7.5028` [证据锁](../research/rimworld-1.7.5028.lock.json)） | 现行实现载体 |
| --- | --- | --- | --- |
| **人（Man）** | `worker.rs` + `worker/training.rs`：岗位角色（`WorkerRole`）、技能掩码、熟练度、师徒培训与独立考核授权、班次、更衣与疲劳滞回 | `Pawn_JobTracker`（`44168aa0`）、`Pawn_TimetableTracker`（`6e19a5eb`）、`Pawn_WorkSettings`（`a22fee2a`）、`Pawn_CarryTracker`（`ee4797ce`）、`Pawn_NeedsTracker` | `S12` + `S16` + `S18.1–S18.2` + `S20.6` |
| **机（Machine）** | `station/`：设备原型（`EquipmentArchetype`）、多格占地、主/副协同操作位、过程/批腔体、`MachineState / CIP`、操作版本、`ServiceState` 故障维修与断供保护 | `Building_WorkTableAutonomous`（`9245efe2`）、`Bill_Autonomous`（`28d9cc78`）、`ThingDef`（`93d5cbde`）、`CompBreakdownable`、`CompPowerTrader` | `S13` + `S17.5` + `S19.1–S19.2` + `S20.1` |
| **料（Material）** | `material/`：样品与试剂唯一物理位置（`SampleLocation`）、双分录产耗守恒（`ReagentLedger`）、容器保护形态（`ContainerKind`）、温敏暴露与储位冷链 | `Verse.ThingOwner`（`564f1f21`）、`WorkGiver_DoBill`（`565f31bc`）、`Toils_Recipe`（`e32ecb4f`） | `S8–S9` + `S15` + `S17.1` + `S20.1` |
| **法（Method）** | **物理层**（`job/` + `world/actions/`）与**可选工作流层**（`task/` + `world/workflow/`）分离：物理执行严格不依赖 `TaskId`/`SopId`，工作流作为事件订阅与派工客户端 | `BillStack`（`71db9fb2`）、`Bill_Production`（`4f054a0e`）、`JobDriver` / `Toil`（`ef859011`）、`ReservationManager`（`61fddca3`） | `S11–S12` + `S17.2` + `S20.5` + `S20.6` |
| **环（Environment）** | `spatial/` + `environment/` + `world/{airlocks,interlocks,facilities}.rs`：多房间拓扑、洁净度演化与消杀、互锁气闸与让行位、主动房间保护 | `Verse.Map`（`88452c48`）、`PathGrid`（`80fdab09`）、`Reachability`（`ac762c11`）、`Building_Door`（`2c8ad807`） | `S14` + `S17.6` + `S20.1–S20.3` |

---

## 三、三大游戏工程铁律

1. **空间实体一等公民（Entities First, Interactions Second, Tasks Optional）**
   - 空间中的 **人、机、料、环** 才是仿真世界的客观事实源；`TaskGraph` 与 SOP 是驱动这些空间实体协同交互的可选上层乐谱，而非物理实体字段或物理推进的前提。
   - 任何新加入的物理规则（如多格占位、气闸互锁、温敏超窗、CIP 污染、故障断供）必须在物理空间或领域实体上有明确承载体，严禁在物理内核中反向引用 `TaskId`、`SopId` 或 `WorkflowRuntime`。
2. **原型与实例分离（`Def`–`State` Split）**
   - 在基础层建立 `crates/sim-core/src/catalog/`（对应 `RimWorld` 的静态原型目录理念），统一承载 `EquipmentArchetype`、`WorkerRole`、`ContainerKind`、`StorageCondition`、`RoomZoneKind`、`DoorKind`、`CleanroomGown`、`InstitutionProfile`、`SchedulePolicy` 等静态原型。
   - **严格隔离**：`catalog/` 仅定义纯粹的语义标识、物理尺寸与领域约束，**严禁出现颜色 RGB、像素尺寸、字体或任何 UI 逻辑**；客户端 `crates/sim-app` 仅通过只读 `WorldView` 读取原型语义，在表现层独立映射为程序化矢量美术。
3. **叙事性功能美术（Diegetic Functional Art）**
   - 坚持 **100% 纯 Rust `egui::Painter` 程序化 2.5D 矢量洁净室风格**（零外部贴图版权依赖、桌面 OpenGL 与浏览器 WebGL2 100% 同源一致）。
   - 美术不是最后贴上去的装饰，而是**实时状态诊断界面**：玩家无需阅读小字标签或猜测编号，仅凭设备几何剪影、故障警示灯与扳手维修条、断供暗化与房间储备倒计时条、互锁气闸相位指示、自保护容器特征、人员资质徽标及空间工艺流向高亮，就能直接读懂现场瓶颈。

---

## 四、场景配置的三段式结构与双轨入口

`ScenarioDef` 支持三段式结构（同时支持 `PhysicalScenarioDef` 纯物理无工作流入口与直写 `TaskGraph` 精确排程入口）：

1. **实验室空间蓝图（`PhysicalScenarioDef`）**：房间尺寸、门/互锁气闸、多格设备与操作/维修/保护规格、人员岗位/资质/班次、储位与试剂库存、制度/排班策略配置；
2. **标准工艺配方库（SOP Catalog）**：可复用的工艺规程模板（`SopDef`）；
3. **批次订单与任务图（`TaskGraph` / `BatchOrders`）**：可选工作流层配置，在 `World::new_physical_only` 下可完全省略。

---

## 五、已实现的渐进路线里程碑

- **`S13 → UI2 → S14 → S15 → S16`（5M1E 深化阶段）**：依次完成多格原型目录、2.5D 功能美术、多房间隔离与洁净消杀、冷链暴露与 SOP 模板、分段更衣与疲劳滞回。
- **`UI3`（车间地图编辑器）**：共享画布下的草稿布局编辑与 NIBRT 五区合图（`58×50` / `80×50`）。
- **`S17.0–S20.4`（独立物理世界与物理能力体系）**：剥离人机身份与过程生命期、建立 `PhysicalAction` 准入链、熟练度与考核凭证、操作版本与故障维修、主动房间保护与互锁气闸。
- **`S20.5 → S20.6 → UI4 → S20.7 → S20.8`（Physical World Core v1 巩固与冻结）**：物理模块零工作流反向依赖与两阶段 `step_tick`、三层规则分离与局部 `WorkerObservation`、2.5D 故障/断供/气闸/资质功能美术与手动交互闭环、NIBRT 多套件 5,000 拍高压模糊压测（捕获并修复互锁气闸多排队者死锁），以及全仓自动化 CI 与文档基线冻结。
