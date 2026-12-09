# PD World 架构契约与边界规范（Architecture Contract）

> 2026-12-09。本页描述 S1–S20.4 和 UI3。纯物理入口只装配空间、人员、设备、库存与命令执行。工作流叠加层可装配图、订单和调度策略。原型边界见[状态页](status.md)，验证依据见[S17 评审](stages/S17-review.md)和[S17.9–S20.4 验收](stages/S20-implementation-review.md)。

> 本契约自 **S10.3** 起由 [`scripts/check-architecture.py`](../scripts/check-architecture.py)（`--enforce` 零白名单）与 `clippy::too_many_lines`（`≤ 100` 行/函数）自动强制执行。任何绕过本契约的单文件膨胀或跨领域直改状态均视为构建失败。
>
> **游戏化本体论约定**：自 **S13** 起，领域层与基础层按 **人·机·料·法·环（5M1E）** 正交组织并贯彻 `Def`–`State` 分离，设计哲学与演进路线见 [design-philosophy-5m1e.md](design-philosophy-5m1e.md)。

---

## 一、四层单向依赖模型（严格向下依赖）

```mermaid
flowchart TD
    API["1. 公共 API 层：crates/sim-core/src/lib.rs（精选导出，禁止外部穿透子模块）"]
    ORCH["2. 编排层：crates/sim-core/src/world/**（唯一允许跨五维协同）"]
    DOM["3. 五维领域层：人 worker · 机 station · 料 material · 法 task/job · 环 spatial/(environment) · reservation · record"]
    BASE["4. 基础与原型层：catalog/（五维静态原型）· ids.rs · time.rs · scenario/**"]
    API --> ORCH --> DOM --> BASE
```

### 硬性依赖铁律
1. **禁止下层反向引用上层**：领域层与基础层任何文件严禁出现 `crate::world`（对应 `RimWorld` 中 `ThingOwner` / `JobDriver` / `ReservationManager` 均不持有神级控制器做反向穿透）。
2. **禁止外部穿透内部模块**：`sim-app`、`sim-cli`、`sim-wasm`、集成测试（`crates/sim-core/tests/`）与基准程序（`crates/sim-core/examples/`）只能通过 `sim_core::` 根导出路径导入类型，禁止出现 `sim_core::<子模块>::`。
3. **客户端与内核彻底隔离**：`crates/sim-app`、`crates/sim-cli`、`crates/sim-wasm` 只消费只读 `WorldView` 与调用 `World::apply_command`，不得直接持有或改写内部领域状态。

---

## 二、状态归属表（单一写入者铁律 · Single Writer Rule）

| 核心状态 | 归属模块（唯一写入者） | 唯一允许变更的接口 | 其余模块权限 |
| --- | --- | --- | --- |
| 单件或批次的 `id`、`member_ordinals`、运行冻结的 `operation` | `UniqueIdsManager` 分配过程号，station 保存当前运行 | 装载成功才创建过程，按过程与样件取件。物理投影保留下一作业与过程号 | workflow 可记录与任务的映射 |
| 样件 `last_process` 与持有者 | `Inventory::handoff_to_process / handoff_to_batch` | 首次建立运行时盖上来源，交到输出缓存后仍可按原过程取回，再次装载更新来源 | 动作预检、恢复和观察只读 |
| `load_practice / check_practice`、`courses / credentials` 与签发来源 `issued_by_session` | worker 持有 TrainingProfile。实际有效区间由 `tick_admitted_work` 记分，`TrainingProfile::complete_course / issue_after_assessment` 独写记录，双人执行器和考核动作只在成功时调用 | 撤销未完成课程无结业，已发凭证按其有效期查询 | UI 与调度只读 |
| 设备 `service_state` 的运行计数、故障、代次、维修 job 和备件提交 | station/service 持有状态，`world/actions/service` 与维修作业协调区间与资源 | 运行、开始维修及完成/取消各走一个边界。备件数量只由库存账写入 | 所有客户端通过动作入口 |
| 主动房间保护、设备 `reserve_left`、来源与样件暴露 | station 持有储备，`world/facilities` 每拍递减或补足。Inventory 更新暴露及一次性降级 | 房间能力与有效条件均派生。随身容器和固定设施有各自定义 | 视图显示供给、余量、实际保护来源 |
| `interlock` 布局、队列、人员通行与开门方向 | 环境中的 door 保存队列，人员的 pather 保存剩余路径及在舱时间。互锁查询从占位、出口和供给派生门相位 | airlocks 仲裁、interlocks 决定谁等待或走让行位，寻路器执行真实移动 | 快照不单独存一份可能冲突的门相位 |
| 暂停作业的整工量与 `resume_credit_permille` | TaskGraph 保存已结算的整工量和部分单位，JobDriver 在工作区间推进 | 抢占或下班时交回余数，复工后第一个有效区间才接收。走路与重新读档不抵扣工时 | 人员 XP 与作业的工量分开记录 |
| 定时装载采用的 `admitted_operation` 与卸载动作的过程号 | 作业创建时由 JobDriver 保存已准入版本，由 Toil 保存取件来源 | 从存档恢复时交叉核对运行定义及样件来源，完成取件时再次核对过程号 | 后到的旧命令不能改变保留的身份 |
| 教学组的 `trainee` | 协同执行器在建立有效双人组后标识学员 | 仅这一组的训练区间可免独立操作证，硬能力与导师资格仍检查 | 学员参与其他操作须通过正常权限检查 |
| 储位 `room_supplied` | 从 StorageSlotDef 固化，运行期只读 | 依赖房间的储位跟随供给和储备，独立储位保留自身声明的条件 | 物料查询每个区间重新取有效来源 |
| 车间布局草稿与撤销历史 | `sim-app/src/app/maps/` 的 `MapEditor` | 校验候选场景时创建临时 World，复用其寻路查询，缓存初始 WorldView，本地存储仅保存 ScenarioDef | 编辑器与现场均由 `app/world_canvas.rs` 驱动 MapCamera 和 `art::draw_world`。编辑动作只写草稿，点击新开模拟才替换现场 |
| 房间家具及参观范围 | 场景的 RoomZoneDef.furnishings 由地图编辑器写入，World 构造环境时复制到 RoomState.furnishings | 场景校验归属、碰撞和操作位，导航网格阻挡家具与未映射空间，快照随房间保存 | RoomView.furnishings 为只读投影，原生和 Web 共用绘制与编辑入口 |
| 房间地面铺装与地面标线 | 场景 RoomZoneDef.floor_markings 声明，构建环境时写入 RoomState | 校验矩形归属房间，地面标记可与设备重合，不占导航格 | RoomView 只读投影，编辑器与模拟共用绘制 |
| NIBRT 参观图的设备和房间分类 | 场景沿用 StationDef 和 RoomZoneDef，实例如前由 World 构造 | 设备目录定义类别、占地建议与操作位数，房间类别定义分析区。模型外形和分析区地坪表现归 sim-app 的共用绘制层 | 五区使用标准场景 JSON，可编辑、导出、在原生和 Web 运行 |
| `TaskNode.status` / `co_workers` / `cancel_requested` / `accrued_cost` / `work_progress_ticks` / `ready_set` | `crates/sim-core/src/task/graph.rs`（`ReadyIndex` 派生索引维护在 `task/ready.rs`） | `TaskGraph` 的具名状态迁移（含 `mark_in_progress_coop` / `mark_holding_end_gate_coop`）、`suspend_for_preemption`、`refresh_ready_set` 与成本记账方法（写禁令 `RE_WORK_PROGRESS_WRITE`） | 只读查询 |
| `UniqueIdsManager.next_process_id` | `ids.rs` | `alloc_process_id`，与 Job / Task 序列独立 | 仅读取 ID |
| `StationState.autonomous_process`、`ProcessRun` 阶段与时钟 | `station/process.rs` | `stage_load`、`start_run`、`tick_run`、`take_process`。`RE_PROCESS_STATE_WRITE` 限制直接赋值 | `world/stations.rs` 推进，`world/actions.rs` 接纳，历史 `autonomous` 仅作投影 |
| `StationState.physical_mode`、`StorageSlotState.transfer_ticks` | 从对应 Def 在世界初始化时固化 | 档内保留单次操作的正整数时长 | 执行期间只读 |
| 工作流行程统计 · WorkflowAdapter.timings | world/workflow/ | 按 TaskId 累加实际行走和操作区间，排除恢复等待和终点等待。作业结束时生成 CompletionRecord | 业务统计不参与物理资源竞争 |
| JobLease.batch_members 和批成员的订单关联 | world/jobs/batch_load.rs 创建，station/process.rs 解除关联 | 接单时冻结每个成员的身份、单位和时长。工作流负责终点等待，批次物理到点后只发布一次完成事件 | 读档核对租约与成员，不再从待办图反查运行参数 |
| 相邻气闸与中断通行 | world/airlocks.rs 按区间推导，PawnPather 保存余程 | 连通门组限额为最窄门容量，出门优先，取消时保留余下驻留和到首个非气闸格的路径 | 等待者不计行走或空闲恢复 |
| `WorkflowAdapter.routes`、`Job.equipment_mode` | `world/workflow/{adapter,routes}.rs` 与 `world/jobs/` | 接纳时固化模式，`continue_action` 只换作业关联，不重开业务任务。路线由 JobId 索引，任务和设备关联由当前执行者推导 | `workflow_bindings`、`tasks_for_execution`、`physical_projection` 只读 |
| `World.physical_events` | `record.rs` | `PhysicalEventLog::push`，持久化物理边界 | 外部仅可读事件切片 |
| StationState.active_batch、equipment、supply_interrupted | station/batch.rs 持有腔体成员和计时，设备动作设置供给，world/batch_tick.rs 编排释放 | 同一周期只结算一次，只有实际空位才能接受输出，工作流只消费释放通知 | 物理投影去掉可选任务引用 |
| `StationState.machine_state`（批家族状态与 CIP 清洁状态） | `crates/sim-core/src/station/batch.rs` | `BatchController::record_cycles_completed` / `complete_cip`（写禁令 `RE_MACHINE_STATE_WRITE`） | 只读兼容性检查与成本投影 |
| 多品类 `ReagentLedger` / `SampleState.location` / `claim` / `task_ref` / 温敏暴露 (`ambient_exposure_ticks`, `thermally_compromised`) / 随身试剂 | `crates/sim-core/src/material/inventory.rs` + `ledger.rs` | `Inventory` 原子转移、`tick_sample_exposure`（写禁令 `RE_THERMAL_EXPOSURE_WRITE`）与 `ReagentLedger` `checked_*`（含产耗守恒）接口 | 只读查询 |
| 可复用标准工艺模板与批次订单（`SopDef` / `BatchOrderDef` / `BatchOrderRecord`） | `crates/sim-core/src/task/sop.rs` + `world/sop_thermal_exec.rs` | `validate_sop_catalog`、`lower_batch_order`、`assemble_initial_graph_and_orders`、`Command::SubmitBatchOrder` | `WorldView.sops` / `batch_orders` 只读投影 |
| StationState.required_skills、Job.environment_impact、ProcessRun.environment_impact | 工位初始化冻结能力要求，动作和设备接纳时冻结各自影响 | world/actions/admissibility.rs 只读判定。world/env_exec.rs 采样区间起点，交由环境域结算 | WorkerTickActivity 和剩余更衣时间均为投影 |
| 协作会话、执行组和到位状态 | world/coop/mod.rs 按首个 JobId 创建会话，reservation/mod.rs 独写设备名额 | 执行只认 CoopGroupId。StationReservationView 的任务号由活动作业投影 | 业务层不持有第二套预约 |
| WorkerState.supervising | worker.rs 的 supervise / release_supervision 按 ProcessId 登记负荷 | world/coop/supervision.rs 校验交接，运行完成释放 | 交接不改启动人和设备计时 |
| JobDriver.holding_for_recovery | world/recovery.rs 与步骤入口管理等待，JobId 保持不变 | HoldingForRecovery 是只读投影，库存域保留 CarriedBy | 旧目标设备已释放 |
| 可选工作流挂载（tasks / workflow / dispatch_policy） | world/assembly.rs 仅装配一次 | 三者共存或均缺席。恢复先验证挂载完整性和引用，业务入口在未挂载时拒绝。运行期仍由任务、适配器与派工模块分别更新 | has_workflow / mounted_policy / physical_projection |
| 人员能力、培训授权、累计装载经验 | worker/training.rs 和 worker.rs | 场景初始化静态能力、速率及资质。WorkerState 仅为实际手工装载拍记经验，JobDriver 单写 work_credit_permille | 只读经验与准入结果 |
| DoorState.queue / DoorDef.max_occupants | environment/ | 环境域排序与清理待通行队列，world/airlocks.rs 依据区间起点位置分配名额，队列按到达拍、WorkerId 排序 | World::airlocks |
| 工人手持样品集合（`CarryTray`）/ 设备输出位 | **不存储独立样品缓存字段** | 由 `Inventory::carried_samples_of` / `output_samples_of` 从 `SampleLocation` 唯一推导；容量与兼职注意力预算（`tray_capacity`、`supervising`）由 `WorkerState` 持有 | `WorldView` 只读投影 |
| 工位预约（含 `max_claimants` 多人槽位）/ 等待队列 / `JobLease` | `crates/sim-core/src/reservation/{mod,wait_queue}.rs` + `job/lease.rs` + `world/jobs/` | `ReservationManager`（`reserve` / `reserve_multi` / `release_claimant`）、`WaitQueue` 与唯一持有权威 `Job.lease: JobLease`（与工位预约、库存预留及 `SampleState.claim` 对账，`task_ref` 仅用于追溯） | 只读查询 |
| 仿真日志 / 完工取消记录 | `crates/sim-core/src/record.rs` | `EventLog::push`、`HistoryLog` 记录方法 | 只读切片 |
| Job 生命周期语义（启动 / 收尾 / 取消） | `crates/sim-core/src/world/jobs/<kind>.rs` | `world/jobs/mod.rs` 通用清理 + 全仓唯一 `match job.kind` 穷尽派发 | 禁止外部按 `JobKind` 分支 |
| `NavigationGrid` 与 `SearchWorkspace` | `crates/sim-core/src/spatial/` | `NavigationGrid::from_blocked` 与 `find_path` | 只读 `can_reach` 查询 |
| `World.dispatch_policy`（中央策略切换） | `crates/sim-core/src/job/policy.rs` + `crates/sim-core/src/world/mind_exec.rs` | `Command::SetDispatchPolicy`（`World::set_dispatch_policy`）与场景初始配置 | 候选排名与抢占判定只读查询 |
| `WorkerState.{shift, ergonomics, gown, gown_transition, fatigue_permille, recovering_fatigue}`（班次日历、更衣与疲劳恢复） | `crates/sim-core/src/worker.rs`（由 `world/mod.rs` 从 `WorkerDef` 装配并经 `ergo_exec.rs` 驱动） | `init_ergonomics`、`on_enter_room_gowning`、`tick_gowning_dwell`、`sync_gowning_with_pather`、`tick_fatigue`（写禁令 `RE_WORKER_ERGO_WRITE`） | 调度/指令/视图层只读 |
| 五维静态原型目录（`EquipmentArchetype` / `FootprintSize` / `WorkerRole` / `ContainerKind` / `StorageCondition` / `RoomZoneKind` / `DoorKind` / `CleanroomGown` / `FatigueStage`） | `crates/sim-core/src/catalog/`（静态不可变定义，零 UI 依赖） | 由 `World::new` 从 `ScenarioDef` 一次性装配至实体、`scenario/validate.rs` 与 `world/invariants/structure.rs` 校验几何/阈值与状态边界 | 全仓只读；`WorldView` 默认态需配 `skip_serializing_if` 以保障旧 Golden 摘要兼容 |
| `EnvironmentState`（`RoomState.cleanliness_permille` / `DoorState.open_until_tick`） | `crates/sim-core/src/environment/`（`build_environment`、`shed_active_rooms`、`sanitize_room`、`notify_door_activity`） | 写禁令 `RE_CLEANLINESS_WRITE` 仅允许 `environment/` 内部迁移；门开启与房间洁净度由 `world/env_exec.rs` 按 Tick 驱动 | `WorldView.rooms` / `WorldView.doors` 只读投影 |

---

## 三、常见扩展落点清单（"新增功能放哪儿"）

| 要新增的能力 | 应当修改/新建的文件 | 严禁的做法 |
| --- | --- | --- |
| **1. 新增一种 `Job` 类型** | ① `job/mod.rs` 为 `JobKind` 增加变体；<br>② 新建 `world/jobs/<new_kind>.rs` 实现 `launch` / `on_end` / `cancel_policy`；<br>③ 在 `world/jobs/mod.rs` 唯一 `match` 中接入（编译器强制补全） | 在 `world/mod.rs`、`cancel.rs` 或 `toil_exec.rs` 内新增分支字符串判断 |
| **2. 新增一种物理物料或容器类型** | ① `material/mod.rs` 定义位置/状态结构；<br>② `material/inventory.rs` 新增原子转移与推导查询函数；<br>③ `world/invariants/material.rs` 补充物理唯一性检查 | 在 `WorkerState` 或 `StationState` 上额外复制缓存字段并手动双写 |
| **3. 新增一条外部 `Command`** | ① `world/command.rs` 增加 `Command` 变体与 `RejectReason`；<br>② `world/enqueue.rs`（或新建独立小处理器）校验前置条件并调用领域层写入者 | 把业务校验与状态修改直接内联塞进 `apply_command` `match` 块 |
| **4. 新增一种设备自主运行规则** | ① `station.rs` 定义设备过程字段；<br>② `world/stations.rs` 推进设备 Tick；<br>③ 如涉及物理产出/卸载，通过 `Inventory` 与 `TaskGraph` 接口联动（当前实现；未来需拆除物理层对任务身份的强依赖） | 让设备模块直接改写 `WorkerState` 或越权篡改 `TaskStatus` |
| **5. 新增一处 UI 面板、Gizmo 或 HUD 控件** | `crates/sim-app/src/hud/` 下对应面板文件（如 `inspect_pane.rs` / `gizmo_bar.rs`），绘制图元在 `art/` 子模块（如 `overlay.rs` / `gizmo_icons.rs`）中独立成函数 | 回到 `render_rimworld_hud` 或 `draw_world` 里内联堆砌上百行 UI 代码 |
| **6. 新增阶段验收预设或剧本** | `scenarios/*.json` + `scenario/presets_*.rs`（若单文件接近 600 行，按阶段切片为独立 preset 文件） | 在 `scenario/mod.rs` 无上限追加所有测试默认构造 |
| **7. 新增五维实体原型（`Def`）及其功能美术** | ① `crates/sim-core/src/catalog/` 定义纯语义原型枚举与物理参数（如默认尺寸、容器形态）；<br>② 实体定义/状态（`StationDef`/`StationState` 等）与 `WorldView` 带 `#[serde(default, skip_serializing_if)]` 投影；<br>③ `crates/sim-app/src/art/` 按原型枚举在独立子模块中绘制 2.5D 矢量剪影 | 在 `sim-core` 中写入任何颜色/像素常量，或在 `sim-app` 里用 `station.id >= 2` 之类的硬编码编号猜测外观 |

---

### S17.8 设备与订单结算

| 持久状态 | 写入位置 | 可验证的约束 |
| --- | --- | --- |
| 单件阶段、批成员可取、物料位置与加工履历 | 单件由 station/process 推进，成员由 world/batch_tick 推进。Inventory 记录实物转移 | 输出容量和设备模式决定排出或留腔。履历在排出或从完成的腔内取出时追加一次 |
| WorkflowAdapter.pending、handoffs | world/workflow/settlement | 凭据引用同轮物理完成及可取事件。归位引用实际放置事件。任何等待业务结束窗的设备订单均无工人或工位预约 |
| 结束状态、软罚和产出 | TaskGraph 和工作流结算 | 交接与窗口都满足后结算一次。人员手工、协作终点保持沿用原策略 |

V5 保存执行来源、交付证据和已交接轮次。加载时检查来源和状态，V4 文件在解码正文前拒绝。外部命令格式保持不变。

## 四、反模式警示（均来自 S10.3 之前实测历史教训）

1. **全仓多处直改同一个状态字段**：原 `world.rs` 中 22 处 `.status =` 与 10 处 `owner_task =` 散落各处，导致取消后遗留孤儿归属，只能靠 460 行 `validate_invariants()` 事后报警。
2. **多份冗余存储 + 手动同步**：`WorkerState.carried_sample`、`StationState.output_sample` 与 `SampleState.location` 同时存在，必须靠人工记住同步与双向不变量校验。
3. **字符串常量跨 4 处条件分支**：14 处 `JOB_DEF_*` 散布在启动、Toil 执行、取消、以及 300 行 `cleanup_current_job`，新增一种 Job 时极易漏改一处。
4. **编排层吞并所有渲染/业务函数**：`render_rimworld_hud`（~840 行）与 `world.rs`（4,102 行）让每次局部改动都变成高风险高耦合操作。

---

## 五、体量与自动化守卫门禁

- **单文件行数上限**：`crates/**/*.rs` 任意文件 **`≤ 600` 行**（包括测试、示例与二进制入口）。
- **单函数行数上限**：所有 crate 启用 `#![warn(clippy::too_many_lines)]` 配合 `-D warnings`，**`≤ 100` 行**。
- **静态架构脚本**：`python scripts/check-architecture.py --enforce`（必须 **0 违规、0 白名单**）。
