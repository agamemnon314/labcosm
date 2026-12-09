# PD World 游戏化架构总纲：人·机·料·法·环（5M1E）与叙事性功能美术

> 更新说明（2026-12-09）：下文保留 S13–S16 路线形成时的设计理由。现行阶段已进入主干，并新增 UI3。标题中的 5M1E 是历史命名，文中实际只覆盖人、机、料、法、环五域；未声称已实现 Measurement。最新范围与缺口见 [status.md](status.md)。
>
> 下一阶段方向：Entities First, Interactions Second, Tasks Optional。保留实体/原型分离和功能美术；把不依赖管理方式的客观状态、局部演化与合法交互作为世界基础。TaskGraph、SOP 工作流和派工是当前实现中仍耦合的上层能力，拟渐进分离；暂不开发 BO、科学测量闭环或复杂 Mod 加载框架。

---

## 一、核心诊断：为什么“只强在 TaskGraph”会让游戏显得失衡？

在工业排程软件（APS / ERP）中，**流程计划图（`TaskGraph`）是唯一主角**，设备、房间、物料、人员只是挂在工序节点上的抽象参数；但在顶尖模拟经营游戏（*RimWorld*、*Oxygen Not Included*、*Factorio*）中，系统之所以具备“活的物理世界”和强可玩性，是因为它们将世界拆解为五个**正交、平等、在空间中实时碰撞**的实体域——恰好对应工业工程的 **人 · 机 · 料 · 法 · 环（5M1E）**。

如果只有 **法**（复合任务、GPR 时序、STN、批调度、`DispatchPolicy`）高度发达，而 **机、环、料、人** 以及 **功能美术** 仍停留在早期 `1×1` 无类型占位状态，就会导致：
- 所有设备在视觉和空间占位上几乎同构（仅靠文字或编号区分）；
- 房间边界、洁净分区与温区对工艺和动线的约束缺失；
- 精心设计的 `TaskGraph` 在画面上只剩几行纯文本摘要，玩家无法直观看到“人如何绕过设备、物料如何流转、机器处于何种工况”。

---

## 二、5M1E 正交本体论与上游 E1 映射

| 5M1E 维度 | PD World 领域职责与内核归属 | 已锁定上游锚点（`RimWorld 1.7.5028` [证据锁](../research/rimworld-1.7.5028.lock.json)） | 后续阶段待锁证线索（按阶段 Step 2 `rw_harness.py` 核查） |
| --- | --- | --- | --- |
| **人（Man）** | `worker.rs`：岗位角色（`WorkerRole`）、技能掩码、托盘容量、注意力预算、循环班次，以及后续洁净更衣与疲劳工效 | `Pawn_JobTracker`（`44168aa0`）、`Pawn_TimetableTracker`（`6e19a5eb`）、`Pawn_WorkSettings`（`a22fee2a`）、`Pawn_CarryTracker`（`ee4797ce`）、`Pawn_DrawTracker`（`3dc27c1e`） | `S16`：待审阅 `Pawn_NeedsTracker` / `Need_Rest` 等 |
| **机（Machine）** | `station.rs`：设备原型（`EquipmentArchetype`）、多格占地（`FootprintSize`）、主/副协同操作位、批腔体与 `MachineState / CIP`、自主工艺 | `Building_WorkTableAutonomous`（`9245efe2`）、`Bill_Autonomous`（`28d9cc78`）、`ThingDef`（`93d5cbde`：占位/通行/`interactionCellOffset`） | `S13`：核查多格占地 `ThingDef.size`、`GenAdj.OccupiedRect` 与多操作位机制 |
| **料（Material）** | `material/`：样品与试剂唯一物理位置（`SampleLocation`）、双分录产耗守恒（`ReagentLedger`）、容器形态（`ContainerKind`）与存储温区（`StorageCondition`） | `Verse.ThingOwner`（`564f1f21`）、`WorkGiver_DoBill`（`565f31bc`）、`Toils_Recipe`（`e32ecb4f`） | `S15`：核查存储过滤与温敏/腐败衰减机制 |
| **法（Method）** | `task/` + `job/`：标准工艺模板（`SopDef`）实例化为层次化 `TaskGraph`（GPR `ES/SS/EE/SE` + 5D 契约）与可替换 `DispatchPolicy` | `BillStack`（`71db9fb2`）、`Bill_Production`（`4f054a0e`）、`JobDriver` / `Toil`（`ef859011`）、`ReservationManager`（`61fddca3`） | `S15`：核查 `RecipeDef` 数据模板与订单实例化 |
| **环（Environment）** | `spatial/` + 后续 `environment/`：`NavigationGrid`、多房间拓扑、气闸门（Airlock）、洁净室等级/温区与洁净度演化 | `Verse.Map`（`88452c48`）、`PathGrid`（`80fdab09`）、`Reachability`（`ac762c11`）、`PathFinderJob`（`e4654f0e`） | `S14`：核查 `Room`、`District`、`Region`、`Building_Door` 与 `RoomStatWorker_Cleanliness` |

---

## 三、三大游戏工程铁律

1. **空间实体一等公民（World-First, Graph-Second）**
   - 空间中的 **人、机、料、环** 才是仿真世界的客观事实源；`TaskGraph` 是驱动这些空间实体协同交互的工艺乐谱。
   - 任何新加入的规则（如多格占位、气闸更衣、温敏超窗、CIP 污染）必须在物理空间或资源状态上有明确承载体，严禁只在任务节点上空转数字。
2. **原型与实例分离（`Def`–`State` Split）**
   - 在基础层建立 `crates/sim-core/src/catalog/`（对应 `RimWorld` 的静态原型目录理念），统一承载 `EquipmentArchetype`、`WorkerRole`、`ContainerKind`、`StorageCondition` 及后续 `RoomZoneKind` / `SopDef`。
   - **严格隔离**：`catalog/` 仅定义纯粹的语义标识、物理尺寸与领域约束，**严禁出现颜色 RGB、像素尺寸、字体或任何 UI 逻辑**；客户端 `crates/sim-app` 仅通过只读 `WorldView` 读取原型语义，在表现层独立映射为程序化矢量美术。
3. **叙事性功能美术（Diegetic Functional Art）**
   - 坚持 **100% 纯 Rust `egui::Painter` 程序化 2.5D 矢量洁净室风格**（零外部贴图版权依赖、桌面 OpenGL 与浏览器 WebGL2 100% 同源一致）。
   - 美术不是最后贴上去的装饰，而是**实时状态诊断界面**：玩家无需阅读小字标签，仅凭设备几何剪影（反应器搅拌桨、离心机转子、层析柱与管路、QC 进样盘）、动作微粒、分区地坪材质及地图空间工艺流向高亮，就能一秒读懂现场瓶颈。

---

## 四、场景配置的目标三段式演进

随着原型目录与 SOP 配方库逐步落位，场景配置（`ScenarioDef`）向三段式结构清晰解耦（同时永久保留底层直写 `TaskGraph` 的能力，供高精度排程回归测试使用）：

1. **实验室空间蓝图（Blueprint）**：房间尺寸与内墙/气闸门、多格设备及原型、人员岗位与班次、存储柜与试剂库存；
2. **标准工艺配方库（SOP Catalog，规划于 `S15`）**：可复用的工艺规程模板（`SopDef`）；
3. **批次订单列表（Batch Orders）**：引用 SOP 或直写 `TaskGraph`，定义投产批次、交期与成本约束。

---

## 五、历史路线 A 渐进阶段规划（`S13 → UI2 → S14 → S15 → S16`）

严格遵守 [workflow.md](research/workflow.md) 的五步研究闭环，每次只完成并验收一张阶段卡：

| 阶段卡 | 聚焦维度 | 最小核心交付与边界 |
| --- | --- | --- |
| **`S13`（历史阶段）** | **机 + 原型底座** | 引入 `crates/sim-core/src/catalog/`（设备/岗位/容器/温区原型）；支持多格设备占地（`FootprintSize` `width×height` 自动阻塞 `NavigationGrid`）与有序多协同操作位（`extra_interaction_pos`），配套 `S13` 场景、多格基础渲染/拾取与 `S1–S12` Golden 零回归 |
| **`UI2`** | **机/人/料/法 美术** | 在不改 `sim-core` 状态与摘要的前提下，拆分为 `art/stations/` 按 `EquipmentArchetype` 重绘差异化动态设备剪影，升级人员岗位着装与容器托盘视觉，移除硬编码流水线箭头并落地空间工艺流向叠加层与交互式 `TaskGraph` DAG 视图 |
| **`S14`** | **环 + 环美术** | 从单矩形房间升级为多房间隔断、气闸通行耗时模型（不含完整双门互锁与排队）、洁净室等级/温区（Grade B/C/冷库/办公）与洁净度演化/清洁任务闭环，并按分区重绘地坪材质与环境叠加层 |
| **`S15`** | **料 + 法** | 落地温敏容器约束（`4°C`/`-80°C` 存储与台面暴露计时）与可复用 `SopDef` 标准工艺模板，支持“空间蓝图 + SOP 配方 + 批次订单”三段式实例化 |
| **`S16`** | **人** | 引入跨洁净区更衣状态、连续作业疲劳/休息区恢复的确定性整数分段积分模型，打通“排班 × 空间动线 × 人员状态”的完整管理博弈 |
