# Labcosm 架构契约与边界规范（Architecture Contract）

### 经营挑战 operations-demo-v1 与 operations-demo-v2

Campaign 绑定唯一 World，旧版 Session 和新入口共用 advance_physics。Desk 持有工作包、队列、资格校验后的指派、周转件租约和成本。位置、动作与设备占用归 World。串行工作复用周转件，并行分支另租实体，实际取回并归还后解锁后继。业务图不进入 sim-core。

本地宿主在 20 拍边界先合并已送达的反馈，再校验命令。外部模拟服务持有候选、版本和概率，游戏不接收隐藏真值。Viewer 的唯一播放位置驱动各路私有回放副本，draw_scene 复用常规地图绘制并接收只读的就座人员列表。相机只能从宿主提供的已发生前缀重建游戏画面。经营协议版本与存档版本分开。

v2 的场景装配在 `campaign/facility.rs`。冷藏柜使用房间供给。World 沿用物品位置与环境保护计算，投影保护来源。经过 ChangingRoom 时由路径中下一处非更衣区域决定衣着，WorkerState 持有更衣状态，Pather 计时。无更衣间的旧场景继续走原规则。

Campaign 的 Standby 独写连续空闲起点、座位预订、对应的休息行程 JobId 和休息行走累计拍数。椅背占格，南侧相邻格是座位操作点。仅在预订者到达、空手、静止且无工作时投影坐姿。新工作通过 WorkerControl::Stop 召回匹配的行程，过门和更衣期间延后。座位预订与实际位置分开，移动均由 World 校验、受理和推进。v2 在派工后、推进前统计即将执行的区间。去休息区的行程单列，离座返工计入工作。v1 保留原地图、派工前计费和观察字段。

### 新版经营回放和公开观察

Campaign::observe 从现有 World、Desk 和 Standby 投影公开信息。第 0 拍提供通行网格与区域，外部宿主将同一局的静态信息附回之后的策略帧。设备物理占用、取件后尚未归还的工作预订、周转件租约分开表示。上一批命令的接收或拒绝由宿主合并进下一帧。Campaign::actions 只读已经发生的现场动作。未增加物理写入者。

Viewer 拥有 Story 和唯一播放时钟。场次切换先检查同场配置与完整窗口，再一次性替换所有 Lane，清空焦点和瞬态计时。原版、开发局、迁移复赛和公开反例分别使用各自的命令记录。终局使用外部目标的排序规则，盲测结论从经过独立核验的汇总读取。回放不执行任何模型程序。相机只接受截止拍和已经提供的历史命令范围之内的镜头。v2 使用同一 draw_scene 和实际就座投影，默认显示全场，平移可查看局部。v1 和早期经营练习保留原相机裁切。


### 运营会话的状态归属

M3 的私有传感器模式随输入显式开启。Office 已有的订阅与在途队列在交接时清空。Session::recorded_camera 在操作日志的隔离副本上核验原订阅、角色代次、相机目标和送达消息。返回的 WorldView 仍是可信绘制端内部数据，禁止序列化给玩家或模型。field-camera 不提供运行命令或时钟控制。真实世界、观察时钟与程序部署分别由游戏会话、送达队列和外部可信宿主维护。摄像机与练习重放均不持有正式会话的写权限。

可选 relays 把一个工位关联到一个专属中转位，不得与任何起始库位重叠。物理位置仍只由 World 更新。Board 仅在观察到真实中转位落位后写入 staged 时间，经通信延迟后合格人员可以自主接续。接续沿用实验责任和原入库路线，不再发放库存。只有落到归属库位才开始报告倒计时。Office 的门口排队、通行占用和首次发料为累计观测量。上述状态随原始命令重放重建。

[operations-world-v2](operations.md) 由 sim-operations::Session 绑定唯一 World 和时钟。Board 持有工单履历、承诺、报告、交付和在途取件记录。Office 持有信箱、授权代次、请求去重、班窗、负担、经验、注意、清理与供给配额。物料位置、路径、设备占用与动作回执始终属于 sim-core。模拟层不依赖 UI 或 CLI。两个适配器只持有会话句柄、输入和展示状态。旧 team-v1 排序保留作兼容。脚本 check-operations.py 只检查入口和已知反例，真实信息边界由行为测试验证。

### operations-pilot-v1 共享工位

独立 CLI 会话 `shift/v2/operations.rs` 持有一次性外部选项、密封抽样、运行中作业与物理 JobId 的关联、待报告队列及已交付历史。S1 物理 World 独占时间、人员和工位，只有实际完成回执能启动报告倒计时。管理者只读已送达历史与可选工单。目标和计分在外部运行器。开发入口仅支持从头重放，不持久化断点，不改变旧协议。

### operations-team-v1 班组

独立班次入口 `shift/v2/team.rs` 的 Board 持有本次会话的工单、责任、软认领、约定代次、待协商请求、报告、观察投递和审计记录。宿主持有密封输入，World 单独推进物理时钟、人员移动、携带、进程、输出位和归还。工单只能由真实样品回到库位后启动报告等待。受信任的外部运行器持有图像渲染、管理资产、目标求值和事后复核。标准输出中的局部投影只交渲染器。普通客户端与 V8 快照不持有这些临时状态。

### shift-v2 预演的状态归属

可选的 `State.forecast` 只持有公开规则、事实读取游标、查询次数及可信宿主选择的信息模式。它随管理帧一起落入断点，恢复时用原始输入重新求值。管理帧是请求、回答及唯一提交的记录。真实物理时间仍由 World 持有。查询借用只读真实世界，在独立副本执行同一命令、结算、人员决策和物理推进，临时分支不持有会话或查询能力。正常预演只复制已披露工单的执行状态，移除全部外部事件，保留当前离岗期限、承诺、技能记忆和日历。可信回放的模式单独写入轨迹，见[班次协议](shift.md)。

> 当前快照为 V8，冻结版 Physical World Core v1 使用 V7。纯物理入口只装配空间、人员、设备、库存、物理事件与三层准入控制；`WorkflowRuntime`（`TaskGraph`、SOP 订单、调度策略与任务关联账本）收拢为可选上层客户端，通过事件游标订阅与受检物理动作接口交互。原型边界见 [状态页](status.md)，阶段验收见 [S17 评审](stages/S17-review.md)、[S17.9–S20.4 验收](stages/S20-implementation-review.md) 与 [S20.5–S20.8 阶段卡](README.md)。

> [架构检查](../scripts/check-architecture.py)在 [CI](../.github/workflows/ci.yml) 中执行写入归属、依赖方向和公开 API 检查。下文记录当前实现。客户端语言、引擎、美术和构建工具均可重新评估。
>
> **游戏化本体论约定**：领域层与基础层按 **人·机·料·法·环（5M1E）** 正交组织并贯彻 `Def`–`State` 分离，设计哲学与演进原则见 [design-philosophy-5m1e.md](design-philosophy-5m1e.md)。

---

## 可选合成班次

[班次运行与回放](shift.md)通过 CLI 的 `shift` 入口在纯物理世界上运行。既有工作流、V8 世界快照和桌面游戏会话均不持有班次数据。

| 状态 | 唯一写入方 | 可见范围 |
| --- | --- | --- |
| 工作认领、求助、管理约束、临时离岗、披露进度、业务确认 | `sim-cli::shift::State` | 人员观察加个人工作列表。管理会话只接收已披露工作和公开回执 |
| [工时制度、普通班表基准和占用账](shift-calendar.md) | `sim-cli::shift::v2::calendar::Calendar` | 班次宿主逐拍读取物理状态。生效班表、疲劳与作业只由 World 推进 |
| 双向反馈、承诺、代次和撤销 | `v2::State` 的 communication、steps 中的 Request | 可选班次宿主单写。回复仅用本人已公告的作业与当前观察，预计时间不创建物理占用，承诺和审批状态随前缀重放 |
| 研究权限申请与批复、个人意图及同事反馈记忆 | `v2::State` 的 Office、attention 和 memory | 宿主写入。个人仅可见本人权限、已送达的反馈与当下候选。审批不授予技能或代替同意 |
| v2 [可选研究配置](shift-study.md)、实验责任、步骤依赖与执行、请求代次、人员记忆与退避、管理指令、离岗区间、事件游标和确认 | `sim-cli::shift::v2::model::State` | 班次宿主单写。人员只收个人信箱和可见面板。管理者只收披露后的公开资料及许可的参数。物理层不引用实验身份 |
| 物理时间、作业、占用、完成与取消 | 既有 World 及其子系统 | 宿主只经受检命令提交请求，按真实完成记录结算。运行层不持有独立时钟 |
| 断点、事实和指令历史 | 班次宿主 | 私有运行文件。读档时重放已接收意图，核对前缀后使用快照续跑 |
| 复盘对照、观察模式和选中拍 | `shift_review::desktop::Compare` | 独立只读进程，无活动 World |

## S22–S23 物料与设备

| 状态 | 唯一写入方 | 读接口与生命周期 |
| --- | --- | --- |
| 容器中现有数量、份额 ID、根数量、转移、逐份暴露、消耗及读数 | `material::quantities::QuantityInventory` | 容器复用原 SampleState 的唯一位置。分样完工产生子份额，取样开始消耗一单位，仪器完工发布值。局部观察只投影可见容器和仪器 |
| 在途台面操作的执行身份和待发布值 | 具身作业持有 `BenchExecution` | 复用人员和工位预约，取消作业释放两者，已经消耗的单位保留在回执中 |
| 温控阶段、当前刻度与已连续保温拍数 | `ProcessRun` 持有 `ThermalCycle`，工位每个区间推进一次 | 设备定义提供目标、保温时长和安全刻度。装卸、排程、输出缓冲只依赖既有 `ProcessStage` |

## S21.2 现场控制
`world/worker_control.rs` 保存指定的休息位置以及以人员和 JobId 标识的安全停止请求，原有安全归还和气闸通过优先完成。默认休息选择由 ergo_exec 驱动。设备故障状态仍由 ServiceState 写入，WorkerPort 只投影可见设备的代次与操作位。CourierPolicy 从局部观察与分配的目标位生成普通受检指令。

## S21.1 完工边界（当前快照 V8）

| 持久状态 | 单一写入方 | 读取与释放 |
| --- | --- | --- |
| `Job.finish`、设备／批成员的 `products`、无人计时的 `products` | 准入时从操作参数构造，设备装载和班组交接只转移已准入的数据 | `world/finish_effect.rs` 在手工作业完工时取走效果。单设备及每个批成员在物理完工边界提交。订单确认不能写入试剂、洁净度或设备周期 |
| `WorkflowRuntime.work_receipts` | `world/workflow/work_receipts.rs` 独写；撤单和失效通过其清理方法处理 | 已释放作业按原执行身份等待订单确认，凭据记录物理完工时间。任务节点另记确认时间。明确要求 `time.watch_until_confirmation` 的人员继续占用并计费 |
| `UnattendedUnboundRun.ticks_remaining` 与完工效果 | 无人作业计时器 | 只在归零时提交。等待订单结束窗期间保留已完成记录，不再重复推进 |

`DeclaredYield.receipt` 是显示用标签。它不参与物理判断；历史试剂日志仍可按订单查看。V8 先校验版本，再解析、校验活动执行与待确认凭据。V7 由 `physical-core-v1.0.0` 读取。[阶段卡与复现入口](stages/S21.1-operation-effects.md)

## 一、四层单向依赖模型（严格向下依赖）

```mermaid
flowchart TD
    API["1. 公共 API 层：crates/sim-core/src/lib.rs（精选导出，禁止外部穿透子模块）"]
    ORCH["2. 编排层：crates/sim-core/src/world/**（内部严格分层：纯物理内核 -> 可选 WorkflowRuntime）"]
    DOM["3. 五维领域层：人 worker · 机 station · 料 material · 环 spatial/environment · 物理执行 job/reservation/record · 可选法 task"]
    BASE["4. 基础与原型层：catalog/ · ids.rs · time.rs · snapshot.rs（版本常量与错误） · scenario/**"]
    API --> ORCH --> DOM --> BASE
```

### 依赖方向
1. **禁止下层反向引用上层**：领域层与基础层任何文件（含 `snapshot.rs`）严禁出现 `crate::world`。
2. **禁止物理层反向引用工作流（`S20.5+` `R3` 守卫）**：`station/`、`material/`、`worker/`、`environment/`、`catalog/`、`job/{driver,lease,compiler,mind}.rs` 与 `world/{actions/**,coop/**,stations.rs,batch_tick.rs,airlocks.rs,facilities.rs,interlocks.rs,projection*.rs,env_exec.rs,ergo_exec.rs,recovery.rs,toil_exec.rs,physical_step.rs,jobs/physical_sample.rs,jobs/direct_batch.rs,invariants/{extensions,material,path,reservation,structure}.rs}` 严禁出现 `TaskId`、`SopId`、`TaskGraph`、`TaskBlockReason`、`DispatchPolicy`、`WorkflowRuntime`、`crate::task::` 等任何工作流符号。
3. **禁止外部穿透内部模块**：`sim-app`、`sim-cli`、`sim-wasm`、集成测试（`crates/sim-core/tests/`）与基准程序（`crates/sim-core/examples/`）只能通过 `sim_core::` 根导出路径导入类型，禁止出现 `sim_core::<子模块>::`。
4. **客户端与内核彻底隔离**：`crates/sim-app`、`crates/sim-cli`、`crates/sim-wasm` 只消费只读 `WorldView` / `WorkerObservation`，并通过 `World::apply_command`（`PhysicalAction`）与 `World::apply_intervention`（`WorldIntervention`）交互，不得直接持有或改写内部领域状态。

---

## 二、状态归属与唯一写入者

| 核心状态 | 归属模块（唯一写入者） | 唯一允许变更的接口 | 其余模块权限 |
| --- | --- | --- | --- |
| `UniqueIdsManager.{next_process_id, next_job_id, next_task_id, next_request_id}` | `crates/sim-core/src/ids.rs` | `alloc_process_id` / `alloc_job_id` / `alloc_task_id` / `alloc_request_id`（`RE_UNIQUE_IDS_WRITE`） | 仅读取 ID |
| 单件/批 `ProcessRun`、`BatchProcessRun`、`BatchMemberRun`、`MachineState` | `crates/sim-core/src/station/{process,batch}.rs` | `stage_load` / `start_run` / `tick_run` / `take_process` / `record_cycles_completed` / `complete_cip`（`RE_PROCESS_STATE_WRITE`、`RE_MACHINE_STATE_WRITE`） | 物理层零 `TaskId`；`world/workflow/` 通过事件游标维护外部关联账本 |
| 样件 `SampleLocation`、`claim`、`last_process`、温敏暴露与随身试剂 | `crates/sim-core/src/material/inventory.rs` | `Inventory` 原子转移、`handoff_to_process`、`tick_sample_exposure`（`RE_LOCATION_WRITE`、`RE_OWNER_TASK_WRITE`、`RE_THERMAL_EXPOSURE_WRITE`、`RE_CARRIED_REAGENT_WRITE`） | 动作预检、恢复与观察只读 |
| 多品类 `ReagentLedger`（`in_stock`、`reserved_in_stock`、`carried_unconsumed`、`total_consumed`、`total_received`、`total_produced`） | `crates/sim-core/src/material/ledger.rs` | `try_restock` / `try_produce` / `try_reserve` / `try_release_reservation` / `try_pickup_reserved` / `try_return_carried` / `try_consume_*`（`RE_REAGENT_LEDGER_WRITE`） | 仅调用 `reservable()` / `try_*` |
| `TrainingProfile`（`load_practice.xp`、`check_practice.xp`、`courses`、`credentials`） | `crates/sim-core/src/worker/training.rs` | `record_practice`、`complete_course`、`issue_after_assessment`（`RE_PRACTICE_XP_WRITE`、credentials/courses 写守卫）；凭证作用域使用纯语义 `OperationScopeId` | 准入与 UI 只读 |
| 设备 `ServiceState.{fault, worked, generation, job, spare_committed}` 与 `supply_interrupted` | `station/service.rs` 独写 `ServiceState`（`RE_SERVICE_JOB_WRITE`、`RE_SERVICE_GEN_WRITE`、`fault/worked/spare_committed` 守卫）；`world/intervention.rs` 独写 `supply_interrupted`（`RE_SUPPLY_INT_WRITE`） | 故障计数、开始维修、维修完工/取消各自走单一边界；管理员断供/复供仅经 `WorldIntervention::SetStationSupply` | 具身操作员通道不可直接断供；其余模块只读 |
| 主动房间保护与储备 `reserve_left` | `station` 持有储备，`world/facilities.rs` 每拍递减或补足（`reserve_left` 写守卫） | 房间能力与有效保护条件均从供给、储备与 `RoomProtectionDef` 派生 | 视图与局部观察只读 |
| `EnvironmentState`（`RoomState.cleanliness_permille`、`DoorState.{open_until_tick, queue}`）与互锁相位 | `crates/sim-core/src/environment/mod.rs`（`RE_CLEANLINESS_WRITE`、`RE_DOOR_QUEUE_WRITE`） | `build_environment`、`shed_active_rooms`、`sanitize_room`、`notify_door_activity`、`sync_door_queue`；`world/airlocks.rs` 与 `world/interlocks.rs` 仲裁队列与让行位 | 门相位动态派生，不冗余存快照 |
| 工人人体工学 `WorkerState.{shift, ergonomics, gown, gown_transition, fatigue_permille, recovering_fatigue, supervising}` | `crates/sim-core/src/worker.rs`（由 `world/ergo_exec.rs` 与 `world/coop/supervision.rs` 驱动） | `init_ergonomics`、`on_enter_room_gowning`、`tick_gowning_dwell`、`sync_gowning_with_pather`、`tick_fatigue`、`supervise`（`RE_WORKER_ERGO_WRITE`） | 调度/视图/局部观察只读 |
| 规则配置 `InstitutionProfile` 与 `SchedulePolicy` | `crates/sim-core/src/catalog/` 定义原型，随 `PhysicalScenarioDef` / `World` 装配 | `world/actions/admissibility.rs` 分三层评估：自然规律（恒定强制）/ 制度安全（`InstitutionProfile`）/ 排班策略（`SchedulePolicy`） | 客户端只读；未挂载工作流时可选关闭排班强制窗 |
| 可选工作流运行时 `World.workflow_runtime: Option<Box<WorkflowRuntime>>`（`TaskGraph`、`WorkflowAdapter`、`DispatchPolicy`、`sops`、`batch_orders`、`wait_queue`、`event_cursor`） | `crates/sim-core/src/world/assembly.rs` 装配；`task/graph.rs`（`RE_STATUS_WRITE` 等）与 `world/workflow/` 更新 | `advance_interval` 在设备完成、每名人员交接及拍末按 `event_cursor` 消费 `PhysicalEventLog` 并通过受检物理接口派工 | 物理内核无 `Option::expect` 访问路径，纯物理模式为 `None` |
| `WorldSnapshot`、`RecordedCommand`、`ReplayError` 与协议标签 | `crates/sim-core/src/snapshot.rs`（纯协议常数与 `SnapshotError`，零 `crate::world`）与 `crates/sim-core/src/world/persistence.rs` | `save_snapshot` / `load_snapshot`（`SNAPSHOT_SCHEMA_V8`）/ `replay` / `replay_physical` | 拒绝不兼容的旧版本快照 |
| 仿真日志 `EventLog` 与物理事件日志 `PhysicalEventLog` | `crates/sim-core/src/record.rs`（`RE_LOGS_PUSH`、`RE_PHYSICAL_EVENTS_DIRECT_MUT`、`RE_PHYSICAL_EVENTS_PUSH`） | `EventLog::record`、`PhysicalEventLog::push`（仅在 `world/` 内按物理边界追加） | `WorldView`、`WorkerObservation` 与工作流游标只读切片 |
| 局域感官投影 `WorkerObservation` 与物理投影 `PhysicalProjection` | `crates/sim-core/src/world/projection.rs` | 从空间、同房实体、远程关联终端与个人随身状态实时派生（不泄露跨封闭房间的独立设备与订单状态） | 测试与智能体控制器只读 |
| Job 生命周期语义 / 预约 / `JobLease` | `job/lease.rs` + `reservation/{mod,wait_queue}.rs` + `world/jobs/<kind>.rs` | `world/jobs/mod.rs` 通用清理 + 唯一 `match job.kind` 穷尽派发（`RE_JOB_KIND`）；`JobDriver` 不再持有工作流结束门字段 | 禁止外部按 `JobKind` 分支 |
| `NavigationGrid` 与 `SearchWorkspace` | `crates/sim-core/src/spatial/` | `NavigationGrid::from_blocked` 与 `find_path`（仅 `spatial/astar.rs` 与 `station/service.rs` 允许 `.generation` 写操作） | 只读 `can_reach` 查询 |
| 五维静态原型目录 | `crates/sim-core/src/catalog/`（零 UI 依赖） | 由 `World::new` / `World::new_physical_only` 从场景配置装配并校验 | 全仓只读 |
| 车间布局草稿与 2.5D 诊断功能美术 | `sim-app/src/app/maps/`、`sim-app/src/art/`、`sim-app/src/hud/` | 编辑动作仅写草稿；画布与 HUD 只消费只读 `WorldView` 并提交 `Command::SubmitAction` / `WorldIntervention` | 不直接修改 `sim-core` 内部字段 |

---

## 三、常见扩展落点清单（"新增功能放哪儿"）

| 要新增的能力 | 应当修改/新建的文件 | 严禁的做法 |
| --- | --- | --- |
| **1. 新增一种 `Job` 类型** | ① `job/mod.rs` 为 `JobKind` 增加变体；<br>② 新建 `world/jobs/<new_kind>.rs` 实现 `launch` / `on_end` / `cancel_policy`；<br>③ 在 `world/jobs/mod.rs` 唯一 `match` 中接入 | 在 `world/mod.rs`、`cancel.rs` 或 `toil_exec.rs` 内新增分支字符串判断 |
| **2. 新增一种物理物料或容器类型** | ① `material/mod.rs` 定义位置/状态结构；<br>② `material/inventory.rs` 新增原子转移与推导查询函数；<br>③ `world/invariants/material.rs` 补充物理唯一性检查 | 在 `WorkerState` 或 `StationState` 上额外复制缓存字段并手动双写 |
| **3. 新增具身操作或管理员环境扰动** | ① 操作员现场/终端动作加入 `world/actions/types.rs` (`PhysicalAction`) 与 `admissibility.rs` 三层准入；<br>② 无具身操纵者的外部扰动加入 `world/command.rs` (`WorldIntervention`) 与 `world/intervention.rs` | 通过操作员动作直接断供设施，或绕过准入直接改写状态 |
| **4. 新增一种设备自主运行或保护规则** | ① `station/` 定义纯物理设备状态（零 `TaskId`/`SopId`）；<br>② `world/{stations,batch_tick,facilities}.rs` 在 `advance_interval` 阶段推进并追加 `PhysicalEvent`；<br>③ 若工作流需要感知，由 `world/workflow/` 通过 `event_cursor` 订阅结算 | 让设备模块反向引用 `TaskGraph` / `WorkflowRuntime` 或同步调用工作流结算 |
| **5. 新增一处 UI 面板、Gizmo 或 HUD 控件** | `crates/sim-app/src/hud/` 下对应面板文件（如 `inspect_pane.rs` / `physical_controls.rs`），绘制图元在 `art/` 子模块独立成函数 | 回到主绘制函数里内联堆砌超长 UI 代码 |
| **6. 新增阶段验收预设或剧本** | `scenarios/*.json` + `scenario/presets_*.rs` | 在 `scenario/mod.rs` 无上限追加所有测试默认构造 |
| **7. 新增五维实体原型（`Def`）及其功能美术** | ① `crates/sim-core/src/catalog/` 定义纯语义原型枚举与物理参数；<br>② 实体定义/状态与 `WorldView` 带 `#[serde(default, skip_serializing_if)]` 投影；<br>③ `crates/sim-app/src/art/` 按原型枚举绘制 2.5D 矢量剪影 | 在 `sim-core` 中写入任何颜色/像素常量，或在 `sim-app` 里用 `station.id >= 2` 猜测外观 |

---

## 四、反模式警示（均来自实测历史教训）

1. **全仓多处直改同一个状态字段**：原 `world.rs` 中 22 处 `.status =` 与 10 处 `owner_task =` 散落各处，导致取消后遗留孤儿归属，只能靠事后全量不变量检查报警。
2. **多份冗余存储 + 手动同步**：`WorkerState.carried_sample`、`StationState.output_sample` 与 `SampleState.location` 同时存在时易造成不同步。
3. **物理实体携带上层业务字段 / `Deref` 隐式依赖**：`Mount::Deref` 或 `ProcessRun.task_ref` 会让纯物理逻辑隐式耦合工作流图，破坏无工作流独立运行契约。
4. **互锁气闸局部排队单人让行**：若仅将首个等待者退避让行位而不处理同侧多排队者交接，高并发风暴下会产生三角自锁（已在 `S20.7` 捕获并修复）。

---

## 五、自动化检查

- **静态架构脚本与自测**：`python3 scripts/check-architecture.py --enforce`（必须 **0 违规、0 白名单**）与 `python3 scripts/research/test-physical-architecture.py`。

## 客户端会话与输入（UX1）

| 状态 | 唯一写入者与边界 |
| --- | --- |
| 活动会话、候选、会话代次、菜单和布局路由 | PdLabApp 验证候选，确认后通过 replace_session 一次安装。Session 拥有 World、来源、运行名称、控制 recipe、时间倍率和上一帧时刻。待确认候选不执行 tick。 |
| 时间 | Core 的 paused 保留玩家意图；Session::advance 只在可见运行页推进。进入菜单、编辑、后台或新会话时清除计时基准，恢复首帧耗时为零。 |
| 输入、选择与相机 | InputRouter 记录指针手势的起点是否被界面消费，最高菜单持有输入。Session 只有一个可空选择，MapCamera 持有世界中心偏移、缩放、首次适配的格子尺寸和平移工具。绘制与点选共用投影。 |
| 开发显示 | 普通运行与开发工具共用会话、时钟与选择。Windows F12 帧采集仅在设置 LABCOSM_CAPTURE_DIR 后启用，读取渲染结果供 GUI 验收。 |

UX1 没有新增 Core 持久字段。外层会话存储在 UX3 接入。

## 地图选择与物理命令（UX2）

| 状态 | 所有者及写入时刻 |
| --- | --- |
| 当前对象或人员集合 | Session 的 selected 按稳定实体 ID 表达选择。地图命中、对象详情与绘制共用此值。相机由显式定位改变。 |
| 目标、上下文与操作员 | Session 的 Interaction 持有尚未完成的目标选择、手势起点、详情页明确指定的人员及当前上下文。右键冻结打开时的目标、执行者及可提交意图。选中另一对象清除旧详情操作员，新会话有独立交互状态。 |
| 准入与执行 | command_provider 生成带会话代次的具体 Draft。Session 提交前再检查 Core 的 check_action、check_selection 或人员当前作业。过程、占用和物料唯一位置仍由 Core 写入，完成从 WorldView 的状态与事件读取。 |

## 运行存档与持久化（UX3）

| 状态 | 所有者及唯一写入点 |
| --- | --- |
| 运行存档 v1 | 客户端 Session 在一次操作边界捕获原始布局、稳定场景键、世界与槽名、时间、tick、控制器及版本和完整 V8 世界。Core 继续持有进行中的作业、过程、物料与命令日志。 |
| 当前保存点 | Session 的 SavePoint 在持久提交成功后记录捕获时的 tick、命令序号和控制修订；三者都与现场一致时显示已保存。导出和取消不会清除 dirty。 |
| 槽列表和当前事务 | PdLabApp 的 Saves 持有唯一操作号、代次、选择的槽与是否在成功后离开。候选载入先完整校验，再调用 replace_session。桌面以同目录单次发布为提交点；网页的 slots 与 index 位于同一个 IndexedDB 事务。 |
| 重开时的客户端状态 | 载入恢复显式登记的手动或场景演示控制器。初始速度为 1×、暂停；相机、命令草稿、选择和真实时间基准由新的 Session 初始化。浏览器在有未保存进展时登记离页提醒。 |

## 现场管理与洁净度图层（UX4）

| 状态 | 所有者与边界 |
| --- | --- |
| 主要窗口、分页条件、排序及图层开关 | PdLabApp 的 Observation 在当前代次内保存；replace_session 一次清除。表格行引用 WorldView 稳定实体 ID，地图、行与 Inspector 都由 Session.selected 选择。定位是显式相机操作。 |
| 房间图层 | 渲染器直接读取 RoomView.current/min（cleanliness_permille / min_cleanliness_permille）。无房间或未测绘为未知；已测绘房间按本房间阈值比较。无新增世界字段或模拟写入。 |
| 工作入口 | WorldView.has_workflow 决定可见性。普通工作创建复用现有命令与明示的设备、样品、标准工艺；依赖图按需打开，无新队列。 |

### 现场告警、消息与历史（UX5）

设备故障、维修作业、供给与房间储备由 Core 维护。每个 Session 的 Notices 只写客户端观察结果、查看标记与有上限的消息/变化记录。会话安装按新的 generation 重新绑定已有世界和物理事件游标。导航前核对 generation、目标种类及 ID。物理历史读取当前世界已有事件，当前通知从绑定后的增量产生。时间和读数来自只读投影，查看、确认及定位都不提交命令。

### 布局文档与运行的保存边界

MapEditor 独占布局草稿、上次成功保存的布局及撤销历史。编辑器从草稿生成只读地图视图，检查落点和操作位的可达性。保存成功后更新布局基线；撤销回到基线后布局恢复已保存状态。原生布局写入与运行存档复用同目录临时文件的原子发布。浏览器的未保存布局独立持有离页提示订阅；成功保存或丢弃草稿时释放订阅，运行存档维护自身的离页提示。浏览器使用已有布局键，两个平台都先检查文档类型和版本。Shell 打开编辑器时挂起当前 Session 的推进；候选世界交由同一个会话替换事务安装。开发工具的页签与原始事件过滤文字属于 Session 的临时界面状态，直接读取 WorldView。


### 桌面与 WebGL2 的交互归属

两个入口构造同一 `PdLabApp`。普通现场、管理和开发窗口读取同一 `Session`。地图点选、列表定位、工序图和用户动作共用 `app::selection::SelectedTarget`。运行选择由 `Session::select` 更新；布局的设备选择只属于当前草稿。对象目标无效时画布跳过该标记。普通、开发与回归截图中的命令结果都交给会话的消息记录，视觉插值仅负责动画。

`MapCamera` 在两端使用相同投影。布局与现场共享画布，拖动平移遵循当前工具，保护来自控件的按下。编辑器固定工具、取消与撤销位置，仅详情与分区清单滚动。布局编辑、运行保存和用户确认各由其原有事务管理；导入时先辨别文档种类，再验证对应格式。

### AD2 运行现场

人员栏的展开与岗位筛选只由 Session.roster 持有，选择仍经 Session::select，双击才额外定位。MapCamera.diagnostics 只控制额外路径与诊断标注。地图、人物、设备和点选共用几何，人员偏移由 VisualStateTracker 计算一次。两者随新会话初始化，均不入存档。岗位、等待、手持、设备和储位取自 WorldView。夜班与其它普通工作流场景共用调度器，场景 JSON 不指定执行人员。桌面 --run-scene 仅从普通场景目录按 ID 创建会话，沿用 replace_session 和原有时钟。

### AD3 现场界面

人员栏常驻。Session.roster 只控制筛选，Session.portraits 在绘制时按人员标识缓存外观与正面几何，随角色或着装变化重建，随会话替换丢弃。它只读取 WorldView，不参与快照、时钟、定位与点选。画布和名册共用人物绘制逻辑。管理栏、检视、命令和时钟分别沿用原有状态写入者，界面缩放由 egui Context 持有。

### research-v1 研发会话

sim-cli 的 shift/v2/research::Lab 独占当前激活的配方、剩余预算和这次班次的 World、State。时间与交付由原有班次推进。run 按操作次序校验依赖、在途数和费用，整批接受后才推进到首次公布或截止。宿主循环独占密封结果、证据和逐帧记录，按 delivery 加入证据，finish 锁定结论。预演只复制当前物理世界、班组记忆与运营状态，无权接触密封结果，分支不可提交。认知、条件规划和训练属于外部策略。没有新增存档字段。
