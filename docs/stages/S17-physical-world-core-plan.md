# S17 · 物理世界核心重构实施总纲

依据 2026-12-09 Carbon High《AI4Lab 物理世界核心提案审计与 PD World 核心机制重构计划》。每卡在独立阶段规格中给出静态证据、独立设计、手算时间线、反例、实测结果与评审结论。研发流程见[研究工作流](../research/workflow.md)。

## S17.0 · 基线与决策

- 在 `refactor/s17-physical-world-core` 上从 `5855d7a` 快进到 `9837f39`。差异为 22 个文档、许可与清单文件。旧总纲中的静态证据保留如下，第一张实施卡接管动作链规格。
- 旧场景以瞬时取放、装入即启动、完工排到输出位运行。新模式以定时取放、显式启动、完工留腔运行。设备持有同一种过程，样品由库存单写。业务关联只用于追踪。
- 当前快照为 V3，S17.1 升至 V4。同版读回须等价，支持历史命令流重放。对旧格式明确报告版本错误。
- 每次合入下一卡前，先审查本卡的接口、不变量、原生与 Web 验证和既有轨迹。结构迁移保留原有 Golden；有意改变的行为须单独列明旧行为及手算依据。

## 2026-12-09 基线验收

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace --locked` | 123 项通过，含 Golden 逐 tick 回归，退出码 0 |
| `cargo check -p sim-core -p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown --locked` | 退出码 0 |
| `python scripts/check-architecture.py --enforce` | 179 个文件，R1–R4 共 0 违规 |
| `python scripts/research/verify-rimworld-1.7-local.py` | 本地 1.7.5028 rev893 验证通过。含工作区既有 S17.1 锁证，89 份反编译文件、3 份官方源文件、9 份 XML、53 条方法记录 |

本步仅核对基线与指纹。原生渲染、WebGL2 交互与游戏实机时序属于单独的验证项。

## 阶段顺序

| 阶段卡 | 对应提案工作包 | 聚焦的唯一核心问题 | 关键交付与架构变化 |
| --- | --- | --- | --- |
| **`S17.0`** | 基线整理 | 本地与远端文档基线对齐、锁文件校验、测试与架构门禁清点 | 对齐 `9837f39` 文档更新，校验 `verify-rimworld-1.7-local.py` 与 `check-architecture.py --enforce` 零违规 |
| **`S17.1`** | **P0 + P1** | **无 `TaskNode` / 无 `DispatchPolicy` 下，单件样品能否靠独立 `ProcessRun` 与 `MaterialClaim` 跑通完整 12-tick 物理链并支持中断与快照？** | 引入 `ProcessId`、`ProcessRun`、`MaterialClaim`、`EquipmentModeSpec` 与基础物理动作 `Command::SubmitAction`；跑通 12-tick 样品链、装入未启动撤回反例、t=6 快照恢复 |
| **`S17.2`** | **P2** | **既有 `TaskGraph` / SOP 能否作为适配器完全复用 `S17.1` 物理路径，实现双入口轨迹等价？** | 新增 `world/workflow/` 适配器，移除 `sample_load` / `stations` 对 `TaskNode` 的运行时参数依赖；直接脚本与 `TaskGraph` 相同动作流产生完全一致的物理投影，S1–S16 回归全绿 |
| **`S17.3`** | **P1/P3 门禁加固** | **如何用统一三阶段动作契约（起始/进行中/提交点）一次性消灭手动入口绕过与 4 项跨领域组合漏洞？** | 建立 `world/actions/admissibility.rs` 四分类结构化检查；修复 `StartManualCheck` 5 处漏检、批处理漏检洁净度、途中失活仍上机、更衣提前生效及区间末尾疲劳错算 |
| **`S17.4`** | **P3 协同与异常** | **无 `TaskId` 下如何实现双人角色化协同、输出阻塞、跨班交接与“取消时无可用储位”的安全持物恢复？** | `ReservationManager` 去 `TaskId` 化（改用 `CoopGroupId`），`WorkerState.supervising` 改绑 `ProcessId`，实现无储位时保持 `CarriedBy + RecoveryPending` |
| **`S17.5`** | **P4（机 + 料）** | **如何将设备批腔体、`MachineState/CIP` 与腔体温区保护从 `task/` 彻底归还设备与物料域？** | 将物理批运行与 `MachineState` 从 `task/batch.rs` 迁入 `station/`（同步更新 `check-architecture.py` `R2`），`task/batch.rs` 仅留控制层等批策略；设备模式声明温区保护与断供暂停语义 |
| **`S17.6`** | **P4（人 + 环）** | **如何落地人员“能力—熟练度—资质”三维机制与有限容量互锁气闸门？** | `worker/` 拆分 `Capability`、整数定点数 `Proficiency` 工时模型与 `Credential` 有效期门禁；`environment/` 为 `Airlock` 增加容量上限与通行预约竞争 |
| **`S17.7`** | **P5 收口** | **物理内核能否在完全不挂载 `TaskGraph` / `DispatchPolicy` 时独立构造、推进，并支撑两套不同领域配置复用？** | 分离物理蓝图 `PhysicalScenarioDef` 与工作流订单包 `WorkflowScenarioOverlay`；验证纯物理世界构造与两套轻量领域规则包（PD 实验 vs 洁净批次生产）零复制复用 |


## 先回答对话里的问题

**第一张实施卡直接重构执行核心。验收时删去所有订单和任务节点，由人或脚本操作一个人、一份样品、一台设备，把样品从储位送到设备，处理后再送回来。** 操作员退出后，设备仍按自己的模式推进。控制器可以停止发指令，世界仍能回答样品在哪里、设备做到哪一步、谁占着什么。这个实验落实原提案 §18 和 §23.3。

原对话里，CRO 研究员可以自己决定一个分子接下来用哪台设备，NPP 或生产则可以由 Planner 和 APS 指定时段。试想两种制度下启动的是同一台设备、同一种模式，启动后操作员都离开了。**设备余量、物料位置、暴露和输出条件，应由同一套规则解释。** 哪张单先做、由谁发起、延误怎样记账，才随组织而变。这是保留 TaskGraph 又要重构核心的理由。具体组织模型、BO 和实验结果模型留待物理世界能独立工作后再设计。

## RimWorld 源码给了什么答案

### 一台设备怎样产生下一件可做的事

本次沿原版发酵桶的 **发现工作 → 装料 → 无人推进 → 发现可取 → 取出** 追踪到实际方法。它提供了一个完整案例，其中“运行已完成”和“有人来取”可以相隔任意一段无人操作的时间。以下是静态控制流；摘要为各文件 SHA-256 前 12 位，完整指纹与方法记录已写入证据锁。[RimWorld 证据锁](../../research/rimworld-1.7.5028.lock.json)

| 环节 | 本地符号与证据 | 对 PD 的设计含义 |
| --- | --- | --- |
| 设备如何获得运行能力 | harness 解出 `ThingDef BuildingBase → FermentingBarrel`，实际类为 `Building_FermentingBarrel`，`tickerType=Rare`。原型 XML 为 `b16e3a7934fe`、`3221c30adc22`。装料 JobDef 和取料 WorkGiverDef 分别绑定自己的驱动和扫描器，XML 为 `537728d9066d`、`fb7066001bb8`。 | 设备的模式、更新条件与动作能力来自定义。订单只选择已有能力。 |
| 谁提出装料 | `WorkGiver_FillFermentingBarrel.HasJobOnThing / JobOnThing`（第 23、55 行，`5e4295c6cd46`）查询余量、原料、可预约性等条件，生成以桶和原料为目标的 Job。 | “现在可以装”可由人、脚本或派工器发现。提出请求本身不会移动样品。 |
| 谁移动物料、何时交接 | `JobDriver_FillFermentingBarrel.TryMakePreToilReservations / MakeNewToils`（第 19、28 行，`c6f6e159764f`）预约目标、走到原料处、携带、走到桶旁并等待，最后一步才调用 `Barrel.AddWort`。 | Job/Toil 负责人的持续动作。实际装入在明确的提交点发生，预留、携带和入机分别可观察。 |
| 谁在人员离开后继续工作 | `Building_FermentingBarrel.ExposeData / TickRare`（第 107、114 行，`4b12d0d321e0`）保存桶内数量和进度，并按当前环境推进非空桶。`Fermented` 从桶自身状态导出。 | 运行拥有者必须能在没有操作员 Job 时解释进度、终点和存档。PD 的设备过程据此独立于 TaskId。 |
| 谁决定去取，何时释放设备 | `WorkGiver_TakeBeerOutOfFermentingBarrel.ShouldSkip / JobOnThing`（第 13、43 行，`ea9b35129503`）从地图中已完成的桶发现取料作业。另一个 `JobDriver_TakeBeerOutOfFermentingBarrel.MakeNewToils`（第 26 行，`50e8e75a2c26`）到场后调用 `TakeOutBeer`（第 203 行，`4b12d0d321e0`）；取出才创建产物、重置桶。 | 设备先形成“可卸载”的现场事实。工作流可据此发起动作。无人领取时，该事实持续存在。 |

**有两处必须独立设计。** 原版桶把原料合并为数量，取出时创建产物；PD 的本例要求同一个 SampleId 全程可追踪，保留 Inventory 的唯一位置。原版取料作业先取出并尝试在附近放置，然后寻找更合适的储位；PD 的收尾必须能表示“没有可用位置，人员仍持有样品”。照搬桶的物料表示和落地行为会破坏这两条要求。

### 同一游戏里还有另一种所有权

`Building_WorkTableAutonomous.Tick`（第 93 行，`9245efe23224`）只在有活动 Bill 且工作台可运行时调用 `Bill_Autonomous.BillTick`（第 126 行，`28d9cc78acd0`）。这里由 Bill 保存阶段和余量；删除其活动 Bill 会进入工作台的 `Notify_BillDeleted`，尝试排出内容并清掉关联。原版同时存在“进度在设备上”和“进度在生产指令上”两种实现。**PD 选择让设备持有运行实例，依据是本项目要求更换控制器、撤销业务意图之后仍能解释现场。** 某个模式允许停机时，停机本身也是有条件和后果的动作。

人的机制也能看到同一分工。`Need_Rest.NeedInterval / TickResting`（`aeb60ad372cd`）根据实际休息情况更新需求；`JobGiver_GetRest.GetPriority / TryGiveJob`（`7ea0555ec9ae`）根据当前情况提出休息作业。房间的 `RoomStatWorker_Cleanliness.GetScore`（`1d9edbce091a`）读取实际物件与地面来计算环境属性。对应到 PD，疲劳属于人员状态，去哪里休息属于行为选择；房间提供现场读数，具体方法声明哪些读数允许开工。这些实例支持职责划分，游戏数值不用于校准实验室。[本地指纹索引](../../research/rimworld-1.7.5028.lock.json)

## 评审记录

S17.0 已核对提交父子关系与所有基线命令的退出状态。上游未改变仿真源码，进入 S17.1。
